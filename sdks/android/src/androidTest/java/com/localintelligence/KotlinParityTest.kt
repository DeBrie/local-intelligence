package com.localintelligence

import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.json.JSONTokener
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Assume.assumeTrue
import org.junit.Test
import uniffi.local_intelligence_sdk.SdkException
import java.io.File

/** The host prepares app-private model files and ordered requests before instrumentation. */
object ParityFixture {
    fun interface Client {
        @Throws(Exception::class)
        fun execute(request: String, op: String): String
    }

    @JvmStatic
    fun run(language: String, client: Client) {
        val token = InstrumentationRegistry.getArguments().getString("fixture")
        require(token == null || token.matches(Regex("hardware-[0-9a-f]{32}")))
        val dir = File(InstrumentationRegistry.getInstrumentation().targetContext.filesDir, token ?: "parity")
        val requests = File(dir, "$language.jsonl")
        assumeTrue("No $language parity fixture installed", requests.isFile)
        val output = File(dir, "$language.out")
        output.bufferedWriter(Charsets.UTF_8).use { writer ->
            requests.useLines(Charsets.UTF_8) { lines ->
                var count = 0
                for (line in lines) {
                    val op = JSONObject(line).getString("op")
                    writer.write(client.execute(line, op))
                    writer.newLine()
                    count++
                }
                assertTrue("Empty parity fixture", count > 0)
            }
        }
    }
}

class KotlinParityTest {
    @Test fun parity() {
        ParityFixture.run("kotlin") { request, op ->
            if (op != "chat") return@run LocalIntelligence.execute(request)

            val deltas = StringBuilder()
            val response = LocalIntelligence.stream(request) { delta ->
                deltas.append(delta)
                true
            }
            assertTrue(deltas.isNotEmpty())
            assertEquals(deltas.toString(), JSONTokener(response).nextValue())

            try {
                LocalIntelligence.stream(request) { false }
                fail("Expected chat cancellation")
            } catch (expected: SdkException.Request) {
                assertEquals("Generation cancelled", expected.detail)
            }
            response
        }
    }
}
