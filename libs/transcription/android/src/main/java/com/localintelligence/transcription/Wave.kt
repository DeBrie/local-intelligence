package com.localintelligence.transcription

import java.io.RandomAccessFile

/** Locate the PCM payload without passing RIFF headers or metadata to the recognizer. */
internal fun readWaveHeader(file: RandomAccessFile): Long {
    fun tag() = String(ByteArray(4).also { file.readFully(it) }, Charsets.US_ASCII)
    fun u32() = Integer.reverseBytes(file.readInt()).toLong() and 0xffffffffL
    fun u16() = java.lang.Short.reverseBytes(file.readShort()).toInt() and 0xffff
    require(tag() == "RIFF") { "Expected RIFF" }
    val end = u32() + 8
    require(end <= file.length() && tag() == "WAVE") { "Invalid WAV file" }
    var pcm = false
    while (file.filePointer + 8 <= end) {
        val type = tag()
        val size = u32()
        val next = file.filePointer + size
        require(next <= end) { "Truncated WAV chunk" }
        when (type) {
            "fmt " -> {
                require(size >= 16 && u16() == 1 && u16() == 1 && u32() == 16000L &&
                    u32() == 32000L && u16() == 2 && u16() == 16) { "Expected mono 16 kHz PCM16 audio" }
                pcm = true
            }
            "data" -> {
                require(pcm && size > 0 && size % 2 == 0L) { "Invalid PCM data" }
                return size
            }
        }
        file.seek(next + size % 2)
    }
    error("No WAV data chunk")
}
