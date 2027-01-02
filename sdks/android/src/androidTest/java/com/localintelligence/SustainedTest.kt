package com.localintelligence

import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import uniffi.local_intelligence_sdk.SdkException
import java.io.File

/** Explicit opt-in via android-hardware.py. All temperatures refer to the battery. */
class SustainedTest {
    private val context by lazy { InstrumentationRegistry.getInstrumentation().targetContext }
    private val power by lazy { context.getSystemService(PowerManager::class.java) }
    private val battery by lazy { context.getSystemService(BatteryManager::class.java) }
    private fun now() = SystemClock.elapsedRealtimeNanos()
    private fun ms(start: Long) = (now() - start) / 1e6
    private fun thermal(): Int? = if (Build.VERSION.SDK_INT >= 29) power.currentThermalStatus else null
    private fun tooHot() = (thermal() ?: 0) >= 3 // THERMAL_STATUS_SEVERE

    // Linux VmHWM is process-lifetime peak RSS in KiB. Some Android builds
    // restrict access to /proc, so an unavailable measurement stays null.
    private fun peakResidentBytes(): Long? = try {
        File("/proc/self/status").useLines { lines ->
            lines.firstOrNull { it.startsWith("VmHWM:") }?.substringAfter(':')
                ?.trim()?.removeSuffix("kB")?.trim()?.toLongOrNull()
                ?.takeIf { it > 0 }?.times(1024)
        }
    } catch (_: java.io.IOException) {
        null
    } catch (_: SecurityException) {
        null
    }

    private fun sample(start: Long): JSONObject {
        val status = context.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        fun field(key: String) = status?.getIntExtra(key, Int.MIN_VALUE)?.takeUnless { it == Int.MIN_VALUE }
        fun property(key: Int) = battery.getLongProperty(key).takeUnless { it == Long.MIN_VALUE }
        return JSONObject().apply {
            put("elapsedMs", ms(start))
            put("thermalStatus", thermal())
            put("batteryC", field(BatteryManager.EXTRA_TEMPERATURE)?.div(10.0))
            put("voltageMv", field(BatteryManager.EXTRA_VOLTAGE))
            put("plugged", field(BatteryManager.EXTRA_PLUGGED))
            put("batteryStatus", field(BatteryManager.EXTRA_STATUS))
            put("capacityPct", property(BatteryManager.BATTERY_PROPERTY_CAPACITY))
            put("chargeUah", property(BatteryManager.BATTERY_PROPERTY_CHARGE_COUNTER))
            put("energyNwh", property(BatteryManager.BATTERY_PROPERTY_ENERGY_COUNTER))
            put("currentUa", property(BatteryManager.BATTERY_PROPERTY_CURRENT_NOW))
            put("interactive", power.isInteractive)
            put("powerSave", power.isPowerSaveMode)
        }
    }

    private fun stopReason(snapshot: JSONObject): String? = when {
        snapshot.optInt("thermalStatus", -1) >= 3 -> "thermal"
        snapshot.optLong("capacityPct", 100) in 0L..10L -> "low-battery"
        else -> null
    }

    @Test fun sustained() {
        val args = InstrumentationRegistry.getArguments()
        val token = args.getString("fixture")
        assumeTrue(token?.matches(Regex("hardware-[0-9a-f]{32}")) == true)
        val dir = File(context.filesDir, token!!)
        val config = JSONObject(File(dir, "run.json").readText())
        val policy = config.getString("policy")
        val duration = config.getInt("durationSeconds")
        val baseline = config.getInt("baselineSeconds")
        require(duration in 5..900 && baseline in 0..300)
        val chat = config.getString("workload") == "gguf"
        require(policy in if (chat) listOf("cpu","vulkan","auto") else listOf("cpu","nnapi","auto"))
        val path = File(dir, if (chat) "model.gguf" else "minilm")
        val request = JSONObject().put("modelPath", path.path)
        if (chat) {
            request.put("op","gguf.benchmark").put("ggufAcceleration",policy).put("maxTokens",64)
                .put("prompt","List all the integers from 1 through 100 in order, one per line.")
        } else {
            request.put("op","embed").put("acceleration",policy)
                .put("text","How do I find the departure time of the last train?")
        }
        val report = JSONObject().put("config",config).put("device",LocalIntelligence.device())
            .put("androidApi",Build.VERSION.SDK_INT).put("deviceModel",Build.MODEL)
        val identity = listOf(Build.HARDWARE, Build.FINGERPRINT, Build.MODEL, Build.PRODUCT,
            Build.DEVICE, Build.MANUFACTURER).joinToString(" ").lowercase()
        val emulator = config.getBoolean("emulator") ||
            listOf("ranchu", "goldfish", "generic", "sdk_gphone", "emulator", "genymotion",
                "cuttlefish", "vbox", "qemu").any { it in identity }
        report.put("emulator", emulator)
            .put("environment", if (emulator) "Android-emulator" else "Android-device")
            .put("abi", Build.SUPPORTED_ABIS.first()).put("is64Bit", Process.is64Bit())
            .put("hardware", Build.HARDWARE).put("os", Build.VERSION.RELEASE)
        if (chat) {
            val digest = sha256(path)
            assertEquals(config.getString("weightSha256"), digest)
            report.put("modelSha256", digest).put("prompt", request.getString("prompt"))
                .put("maxTokens", request.getInt("maxTokens"))
        }
        var stop: String? = null
        fun save() {
            report.put("stopReason",stop ?: "complete")
                .put("peakResidentBytes", peakResidentBytes() ?: JSONObject.NULL)
            File(dir,"report.json").writeText(report.toString())
        }
        fun phase(name: String, seconds: Int, run: (() -> JSONObject)?) {
            val start = now()
            val samples = JSONArray()
            val records = JSONArray()
            val result = JSONObject().put("samples",samples).put("requests",records)
            report.put(name,result)
            fun capture() {
                val point = sample(start)
                samples.put(point)
                stop = stop ?: stopReason(point)
            }
            capture()
            var next = 1000.0
            while (stop == null && ms(start) < seconds * 1000.0) {
                if (run == null) SystemClock.sleep(250) else {
                    val record = run()
                    if (stop == null) records.put(record.put("endMs",ms(start)))
                    if (records.length() >= 50000) stop = "request-limit"
                }
                if (ms(start) >= next) {
                    capture()
                    next = ms(start) + 1000.0
                }
            }
            capture()
            result.put("elapsedMs",ms(start))
            save()
        }
        if (baseline > 0) phase("baseline",baseline,null)
        stop = stop ?: stopReason(sample(now()))
        if (stop != null) { save(); return }
        val probe = JSONObject(request.toString())
        if (chat) probe.put("op","gguf.probe")
        else probe.put("op","acceleration.probe").put("modelPath",File(path,"model_quantized.onnx").path)
        val load = now()
        val placement = LocalIntelligence.execute(probe) as JSONObject
        val probeMs = ms(load)
        report.put("probeMs", probeMs).put("placement", placement)
        // GGUF keeps this cached session. An ONNX probe may use another session.
        if (chat) report.put("loadMs", probeMs)
        if (policy != "auto") assertEquals(policy, placement.getString("provider"))
        if (chat && placement.getString("provider") == "vulkan") assertTrue(placement.getInt("offloadedLayers") > 0)
        val encoded = request.toString()
        fun infer(): JSONObject {
            val started = now()
            val record = JSONObject()
            if (chat) {
                var first = -1.0
                var visible = -1.0
                var checkAt = started
                val output = StringBuilder()
                val raw = try {
                    LocalIntelligence.stream(encoded) { part ->
                        if (visible < 0) {
                            val elapsed = ms(started)
                            if (first < 0 && part.isNotEmpty()) first = elapsed
                            if (part.isNotBlank()) visible = elapsed
                        }
                        output.append(part)
                        if (now() >= checkAt) {
                            if (tooHot()) stop = "thermal"
                            checkAt = now() + 250_000_000L
                        }
                        stop == null
                    }
                } catch (e: SdkException.Request) {
                    if (stop == "thermal" && e.detail.contains("cancelled")) return record
                    throw e
                }
                record.put("latencyMs",ms(started)).put("firstDeltaMs",first)
                assertTrue(visible >= 0 && first >= 0)
                val result = JSONObject(raw)
                assertEquals(output.toString(), result.getString("text"))
                // Sampled tokens may span several UTF-8 fragments or contain spaces.
                val tokens = result.getInt("generatedTokens")
                val firstToken = result.getDouble("firstTokenMs")
                val decode = result.getDouble("decodeMs")
                assertTrue(tokens in 1..request.getInt("maxTokens"))
                assertTrue(firstToken > 0 && firstToken <= visible)
                assertTrue(if (tokens == 1) decode == 0.0 else decode > 0)
                assertTrue(firstToken + decode <= record.getDouble("latencyMs"))
                record.put("generatedTokens", tokens)
                    .put("firstTokenMs", firstToken)
                    .put("decodeMs", decode)
                    .put("firstVisibleDeltaMs", visible)
                    .put("outputBytes", output.toString().toByteArray().size)
            } else {
                val raw = LocalIntelligence.execute(encoded)
                record.put("latencyMs",ms(started))
                val vector = JSONArray(raw)
                assertEquals(384,vector.length())
                val norm = (0 until 384).sumOf { val v = vector.getDouble(it); v*v }
                assertEquals(1.0,norm,0.001)
            }
            return record
        }
        try {
            stop = stopReason(sample(now()))
            if (stop == null) report.put("warmup",infer())
            if (stop == null) phase("load",duration,::infer)
            save()
        } finally {
            LocalIntelligence.execute(JSONObject().put("op","unload"))
        }
    }
}
