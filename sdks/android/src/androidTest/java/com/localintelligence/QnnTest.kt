package com.localintelligence

import android.os.Build
import android.os.Process
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.security.MessageDigest
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Preserve provider or probe failures in the report. The host checks placement
 * and CPU agreement independently of the graph benchmark's recommendation. */
class QnnTest {
    private fun sha256(file: File): String {
        val hash = MessageDigest.getInstance("SHA-256")
        file.inputStream().buffered().use { input ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                hash.update(buffer, 0, n)
            }
        }
        return hash.digest().joinToString("") { "%02x".format(it.toInt() and 255) }
    }

    @Test fun placement() {
        val token = InstrumentationRegistry.getArguments().getString("fixture")
        assumeTrue(token?.matches(Regex("hardware-[0-9a-f]{32}")) == true)
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val dir = File(context.filesDir, token!!)
        val graph = File(dir, "graph.onnx")
        val config = JSONObject(File(dir, "run.json").readText())
        val workload = config.getString("workload")
        require(config.getString("policy") == "qnn" && workload in listOf("vision.classify", "embed"))
        val report = JSONObject()
            .put("config", config)
            .put("graphSha256", sha256(graph))
            .put("abi", Build.SUPPORTED_ABIS.first())
            .put("is64Bit", Process.is64Bit())
            .put("androidApi", Build.VERSION.SDK_INT)
            .put("hardware", Build.HARDWARE)
        if (Build.VERSION.SDK_INT >= 31) {
            report.put("soc", Build.SOC_MODEL).put("socManufacturer", Build.SOC_MANUFACTURER)
        }
        try {
            report.put("stage", "graph")
            if (report.getString("graphSha256") != config.getString("graphSha256")) return
            report.put("stage", "providers")
            val providers = LocalIntelligence.execute(JSONObject().put("op", "acceleration.providers")) as JSONArray
            report.put("providers", providers)
            if ((0 until providers.length()).none { providers.getString(it) == "qnn" }) return
            report.put("stage", "probe")
            val probe = LocalIntelligence.execute(JSONObject()
                .put("op", "acceleration.probe").put("acceleration", "qnn")
                .put("modelPath", graph.path)) as JSONObject
            report.put("probe", probe)
            if (probe.getString("provider") != "qnn") return
            report.put("stage", "benchmark")
            val benchmark = LocalIntelligence.execute(JSONObject()
                .put("op", "acceleration.benchmark")
                .put("modelPath", graph.path).put("workload", workload)
                .put("scratchPath", context.cacheDir.path)) as JSONObject
            report.put("benchmark", benchmark).put("stage", "complete")
        } catch (e: Exception) {
            report.put("failure", e.javaClass.simpleName)
        } catch (e: LinkageError) {
            report.put("failure", e.javaClass.simpleName)
        } finally {
            File(dir, "report.json").writeText(report.toString())
        }
    }
}
