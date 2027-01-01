package com.localintelligence.chat

import android.os.Build
import android.os.Process
import android.os.SystemClock
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import java.security.MessageDigest
import org.json.JSONObject
import org.junit.Assume.assumeTrue
import org.junit.Test

/** Only android_litert.py stages a model and requests this test. */
class LiteRtTest {
    private fun sha256(file: File): String {
        val hash = MessageDigest.getInstance("SHA-256")
        file.inputStream().use { input ->
            val buffer = ByteArray(64 * 1024)
            while (true) {
                val n = input.read(buffer)
                if (n < 0) break
                hash.update(buffer, 0, n)
            }
        }
        return hash.digest().joinToString("") { "%02x".format(it.toInt() and 255) }
    }

    @Test fun lifecycle() {
        val token = InstrumentationRegistry.getArguments().getString("fixture")
        assumeTrue(token?.matches(Regex("hardware-[0-9a-f]{32}")) == true)
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val dir = File(context.filesDir, token!!)
        val config = JSONObject(File(dir, "run.json").readText())
        val model = File(dir, "model.litertlm")
        val identity = listOf(Build.HARDWARE, Build.FINGERPRINT, Build.MODEL, Build.PRODUCT,
            Build.DEVICE, Build.MANUFACTURER).joinToString(" ").lowercase()
        val emulator = config.getBoolean("emulator") ||
            listOf("ranchu", "goldfish", "generic", "sdk_gphone", "emulator", "genymotion",
                "cuttlefish", "vbox", "qemu").any { it in identity }
        val report = JSONObject()
            .put("config", config)
            .put("abi", Build.SUPPORTED_ABIS.first())
            .put("is64Bit", Process.is64Bit())
            .put("hardware", Build.HARDWARE)
            .put("deviceModel", Build.MODEL)
            .put("androidApi", Build.VERSION.SDK_INT)
            .put("emulator", emulator)
            .put("backend", "cpu")
            .put("runtime", "litertlm-android:0.21.0")
            .put("stage", "device")
        // The host rejects incomplete stages. Preserve diagnostics on failure.
        try {
            if (emulator || !Process.is64Bit() || Build.SUPPORTED_ABIS.first() != "arm64-v8a" ||
                listOf(Build.HARDWARE, Build.MODEL).any { it.isBlank() || it.equals("unknown", true) }) return
            report.put("stage", "verify")
            val digest = sha256(model)
            report.put("modelSha256", digest)
            if (model.length() == 0L || digest != config.getString("modelSha256")) return
            val prompt = config.getString("prompt")
            require(prompt == "What is the capital of France? Reply with only the city name.")
            require(config.getString("expected") == "Paris")
            fun answer(stage: String) {
                report.put("stage", stage)
                val fragments = StringBuilder()
                val start = SystemClock.elapsedRealtimeNanos()
                val text = Generation().respond(context, model.path, prompt) { fragments.append(it) }
                val elapsed = (SystemClock.elapsedRealtimeNanos() - start) / 1e6
                report.put(stage, JSONObject().put("elapsedMs", elapsed).put("text", text))
                check(fragments.toString() == text && Regex("Paris[.!]?", RegexOption.IGNORE_CASE).matches(text.trim()))
            }
            answer("initial")
            report.put("stage", "cancel")
            val generation = Generation()
            var first: String? = null
            val partial = generation.respond(context, model.path, prompt) { part ->
                if (part.isNotEmpty()) {
                    check(first == null)
                    first = part
                    generation.cancel()
                }
            }
            check(generation.cancelled && first != null && partial == first)
            report.put("cancelled", true)
            answer("reloaded")
            report.put("stage", "complete")
        } catch (e: Exception) {
            report.put("failure", e.javaClass.simpleName)
        } catch (e: LinkageError) {
            report.put("failure", e.javaClass.simpleName)
        } finally {
            File(dir, "report.json").writeText(report.toString())
        }
    }
}
