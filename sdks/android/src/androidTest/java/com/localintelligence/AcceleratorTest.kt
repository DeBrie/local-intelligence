package com.localintelligence

import android.graphics.BitmapFactory
import android.graphics.Rect
import android.graphics.pdf.PdfDocument
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeTrue
import org.junit.Test
import java.io.File

/** Explicit opt-in. The host stages isolated, synthetic fixtures in the test package. */
class AcceleratorTest {
    @Test fun hardware() {
        val token = InstrumentationRegistry.getArguments().getString("fixture")
        assumeTrue(token?.matches(Regex("hardware-[0-9a-f]{32}")) == true)
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val dir = File(context.filesDir, token!!)
        val report = JSONObject()
        fun call(op: String, vararg fields: Pair<String, Any>): Any {
            val request = JSONObject().put("op", op)
            for ((key, value) in fields) request.put(key, value)
            return LocalIntelligence.execute(request)
        }
        val device = LocalIntelligence.device()
        report.put("device", device)
        report.put("providers", call("acceleration.providers"))
        val encoder = File(dir, "minilm")
        val graphs = mapOf(
            "embed" to File(encoder, "model_quantized.onnx"),
            "vision.classify" to File(dir, "mobilenet.onnx")
        )
        for ((op, graph) in graphs) {
            val stats = call("acceleration.benchmark", "modelPath" to graph.path,
                "scratchPath" to context.cacheDir.path, "workload" to op) as JSONObject
            val cpu = stats.getJSONArray("results").getJSONObject(0)
            assertEquals("cpu", cpu.getString("provider"))
            assertTrue(cpu.getDouble("medianMs") > 0.0)
            assertEquals("ok", cpu.getString("status"))
            report.put(op, stats)
        }
        for (policy in listOf("cpu", "auto", report.getJSONObject("vision.classify").getString("recommended"))) {
            val labels = call("vision.classify", "modelPath" to dir.path, "imagePath" to File(dir,"dog.jpg").path,
                "acceleration" to policy) as JSONArray
            assertEquals("Samoyed", labels.getJSONObject(0).getString("label"))
        }
        // Use the platform writer to exercise a real image-only PDF on this ABI.
        val scan = File(dir, "scan.pdf")
        val bitmap = BitmapFactory.decodeFile(File(dir, "sample.png").path)
        val pdf = PdfDocument()
        try {
            val page = pdf.startPage(PdfDocument.PageInfo.Builder(320, 250, 1).create())
            page.canvas.drawBitmap(bitmap, null, Rect(0, 0, 320, 250), null)
            pdf.finishPage(page)
            scan.outputStream().use { pdf.writeTo(it) }
        } finally {
            pdf.close()
            bitmap.recycle()
        }
        val scanned = call("document.extract", "filePath" to scan.path, "modelRoot" to dir.path,
            "redactPII" to false) as JSONObject
        assertTrue(scanned.getJSONArray("pages").getString(0).contains("quick", ignoreCase = true))
        report.put("scannedPdf", true)
        val text = File(dir, "manual.txt")
        text.writeText("Contact Alex at alex@example.com. Account zeta+616.\u000cBicycles travel free on weekend trains.")
        val extracted = call("document.extract", "filePath" to text.path, "modelRoot" to dir.path,
            "redactPII" to true, "redactTerms" to JSONArray().put("zeta+616")) as JSONObject
        val pages = extracted.getJSONArray("pages")
        assertEquals(2, pages.length())
        for (secret in listOf("Alex", "example.com", "zeta")) {
            assertFalse(pages.getString(0).contains(secret, ignoreCase = true))
        }
        val db = File(dir, "manual.sqlite").path
        val hybrid = JSONObject().put("modelPath", encoder.path)
        call("document.ingest", "databasePath" to db, "id" to "guide",
            "reviewedPages" to pages, "hybrid" to hybrid)
        val reranker = File(dir, "reranker")
        if (reranker.isDirectory) hybrid.put("rerankerPath", reranker.path)
        val sources = call("rag.retrieve", "databasePath" to db, "hybrid" to hybrid,
            "question" to "Can I bring my bike at no charge on Saturdays?") as JSONArray
        val passage = sources.getJSONObject(0)
        assertEquals(2, passage.getJSONObject("metadata").getInt("page"))
        if (reranker.isDirectory) assertTrue(passage.getDouble("rerankScore").isFinite())
        report.put("neuralReranker", reranker.isDirectory)
        val gguf = File(dir, "model.gguf")
        if (gguf.isFile) {
            assertTrue(device.getBoolean("gguf"))
            val placement = call("gguf.probe", "modelPath" to gguf.path, "ggufAcceleration" to "auto") as JSONObject
            val selected = placement.getString("provider")
            assertTrue(selected in listOf("cpu","vulkan"))
            if (selected == "vulkan") {
                assertTrue(device.getBoolean("ggufVulkan"))
                assertTrue(placement.getInt("offloadedLayers") > 0)
            } else assertEquals(0, placement.getInt("offloadedLayers"))
            report.put("gguf", placement)
            val schema = JSONObject("""{"type":"object","properties":{"city":{"type":"string","enum":["Paris","Rome"]}}}""")
            val reply = call("chat.structured", "modelPath" to gguf.path, "ggufAcceleration" to "auto",
                "maxTokens" to 32, "prompt" to "What is the capital of France?", "schema" to schema) as JSONObject
            assertTrue(reply.getString("city") in listOf("Paris","Rome"))
            report.put("structured", reply)
        }
        assertEquals(true, call("unload"))
        File(dir,"report.json").writeText(report.toString())
    }
}
