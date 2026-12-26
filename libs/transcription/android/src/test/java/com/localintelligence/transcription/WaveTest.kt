package com.localintelligence.transcription

import java.io.File
import java.io.RandomAccessFile
import java.nio.ByteBuffer
import java.nio.ByteOrder
import org.junit.Assert.*
import org.junit.Test

class WaveTest {
    private fun wave(rate: Int = 16000, bytes: Int = 2): ByteArray =
        ByteBuffer.allocate(56).order(ByteOrder.LITTLE_ENDIAN).apply {
            put("RIFF".toByteArray()).putInt(48).put("WAVE".toByteArray())
            put("JUNK".toByteArray()).putInt(1).put(1).put(0)
            put("fmt ".toByteArray()).putInt(16).putShort(1).putShort(1)
            putInt(rate).putInt(2 * rate).putShort(2).putShort(16)
            put("data".toByteArray()).putInt(bytes).putShort(1234)
        }.array()

    private fun withWave(bytes: ByteArray, block: (RandomAccessFile) -> Unit) {
        val file = File.createTempFile("recording", ".wav")
        try {
            file.writeBytes(bytes)
            RandomAccessFile(file, "r").use(block)
        } finally {
            file.delete()
        }
    }

    @Test fun skipsPaddedMetadata() = withWave(wave()) {
        assertEquals(2L, readWaveHeader(it))
        assertEquals(1234, java.lang.Short.reverseBytes(it.readShort()).toInt())
    }

    @Test fun rejectsUnsupportedRatesAndTruncatedData() {
        for (bytes in listOf(wave(rate = 8000), wave(bytes = 128))) {
            withWave(bytes) { assertThrows(IllegalArgumentException::class.java) { readWaveHeader(it) } }
        }
    }
}
