package com.localintelligence.transcription

import com.facebook.react.bridge.*
import org.json.JSONObject
import org.vosk.Model
import org.vosk.Recognizer
import java.io.File
import java.io.RandomAccessFile
import java.util.concurrent.Executors

class LocalIntelligenceTranscriptionModule(context: ReactApplicationContext) : ReactContextBaseJavaModule(context) {
    override fun getName() = "LocalIntelligenceTranscription"

    private val worker = Executors.newSingleThreadExecutor()

    @ReactMethod
    fun transcribe(path: String, language: String, modelPath: String, promise: Promise) {
        worker.execute {
            try {
                val audio = File(path)
                require(audio.isFile) { "Audio file not found" }
                require(File(modelPath).isDirectory) { "Vosk model directory not found" }
                RandomAccessFile(audio, "r").use { file ->
                    val bytes = readWaveHeader(file)
                    Model(modelPath).use { model ->
                        Recognizer(model, 16000f).use { recognizer ->
                            recognizer.setWords(true)
                            promise.resolve(recognize(file, bytes, recognizer))
                        }
                    }
                }
            } catch (e: Exception) {
                promise.reject("TRANSCRIPTION_FAILED", e)
            } catch (e: LinkageError) {
                promise.reject("UNSUPPORTED_PLATFORM", e)
            }
        }
    }

    private fun recognize(file: RandomAccessFile, bytes: Long, recognizer: Recognizer): WritableMap {
        val sentences = mutableListOf<String>()
        val segments = Arguments.createArray()
        fun append(json: String) {
            val result = JSONObject(json)
            result.optString("text").takeIf { it.isNotBlank() }?.let(sentences::add)
            val words = result.optJSONArray("result") ?: return
            for (i in 0 until words.length()) {
                val word = words.getJSONObject(i)
                segments.pushMap(Arguments.createMap().apply {
                    putString("text", word.getString("word"))
                    putDouble("start", word.getDouble("start"))
                    putDouble("end", word.getDouble("end"))
                })
            }
        }
        val buffer = ByteArray(8192)
        var remaining = bytes
        while (remaining > 0) {
            check(!Thread.currentThread().isInterrupted) { "Transcription stopped" }
            val count = minOf(buffer.size.toLong(), remaining).toInt()
            file.readFully(buffer, 0, count)
            if (recognizer.acceptWaveForm(buffer, count)) append(recognizer.result)
            remaining -= count
        }
        append(recognizer.finalResult)
        return Arguments.createMap().apply {
            putString("text", sentences.joinToString(" "))
            putArray("segments", segments)
        }
    }

    override fun invalidate() {
        worker.shutdownNow()
        super.invalidate()
    }
}
