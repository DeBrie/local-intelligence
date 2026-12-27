package com.localintelligence

import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

class KotlinTest {
    @Test fun utf16Offsets() {
        val dir = InstrumentationRegistry.getInstrumentation().targetContext.cacheDir
        val status = LocalIntelligence.models("status", "chat", File(dir, "absent").path) as org.json.JSONObject
        assertEquals("missing", status.getString("state"))
        val vocab = File.createTempFile("vocab", ".txt", dir)
        try {
            vocab.writeText("[PAD]\n[UNK]\n[CLS]\n[SEP]\nplay\n##ing")
            val result = LocalIntelligence.tokenize(vocab.path, "🌱 Playing", 6)
            val starts = result.getJSONArray("tokenToCharStart")
            assertEquals(3, starts.getInt(2))
            assertEquals(3, starts.getInt(3))
        } finally {
            vocab.delete()
        }
    }
}
