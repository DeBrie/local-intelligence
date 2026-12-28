package com.localintelligence

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.AudioTrack
import android.media.MediaRecorder
import android.media.audiofx.AcousticEchoCanceler
import org.json.JSONObject
import uniffi.local_intelligence_sdk.VoiceSession
import kotlin.concurrent.thread

/** Single-use microphone and speaker bridge. Call start after granting RECORD_AUDIO.
 * The host controls audio focus and routing. Call close when leaving the foreground.
 */
class HandsFreeVoice(
    modelRoot: String,
    voice: String = "af_heart",
    maxTokens: Int = 48,
) : AutoCloseable {
    private val session = VoiceSession(modelRoot, voice, maxTokens.toUInt())
    private var speaker: AudioTrack? = null
    private var mic: AudioRecord? = null
    private var echo: AcousticEchoCanceler? = null
    private var worker: Thread? = null
    private var paused = false
    private var remaining = byteArrayOf()
    @Volatile private var closed = false
    @Volatile var failure: Throwable? = null
        private set

    @Synchronized
    fun start(context: Context) {
        check(!closed && worker == null) { "Use a fresh voice session" }
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            throw SecurityException("Microphone permission required")
        }
        try {
            val recorder = AudioRecord.Builder()
                .setAudioSource(MediaRecorder.AudioSource.VOICE_COMMUNICATION)
                .setAudioFormat(format(16000, AudioFormat.CHANNEL_IN_MONO))
                .build()
            mic = recorder
            if (AcousticEchoCanceler.isAvailable()) {
                echo = AcousticEchoCanceler.create(recorder.audioSessionId)
                echo?.enabled = true
            }
            val track = AudioTrack.Builder()
                .setAudioAttributes(AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build())
                .setAudioFormat(format(24000, AudioFormat.CHANNEL_OUT_MONO))
                .setTransferMode(AudioTrack.MODE_STREAM)
                .build()
            speaker = track
            recorder.startRecording()
            check(recorder.recordingState == AudioRecord.RECORDSTATE_RECORDING)
            if (!paused) track.play()
            worker = thread(name = "LocalVoiceAudio") {
                try {
                    val frame = ByteArray(640)
                    while (!closed) {
                        val n = recorder.read(frame, 0, frame.size, AudioRecord.READ_BLOCKING)
                        if (closed) break
                        check(n > 0) { "Audio capture failed ($n)" }
                        pump(frame.copyOf(n), track)
                    }
                } catch (e: Exception) {
                    if (!closed) failure = e
                } finally {
                    close()
                }
            }
        } catch (e: Exception) {
            close()
            throw e
        }
    }

    private fun format(rate: Int, channels: Int) = AudioFormat.Builder()
        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
        .setChannelMask(channels).setSampleRate(rate).build()

    @Synchronized
    private fun pump(frame: ByteArray, track: AudioTrack) {
        if (closed) return
        if (session.feed(frame)) flush()
        if (paused) return
        if (remaining.isEmpty()) remaining = session.readAudio(960u)
        if (remaining.isNotEmpty()) {
            val n = track.write(remaining, 0, remaining.size, AudioTrack.WRITE_NON_BLOCKING)
            check(n >= 0) { "Audio playback failed ($n)" }
            remaining = remaining.copyOfRange(n, remaining.size)
        }
    }

    private fun flush() {
        remaining = byteArrayOf()
        speaker?.apply {
            pause()
            flush()
            if (!paused) play()
        }
    }

    @Synchronized fun pause() {
        check(!closed)
        paused = true
        session.pause()
        speaker?.pause()
    }

    @Synchronized fun resume() {
        check(!closed)
        paused = false
        session.resume()
        speaker?.play()
    }

    @Synchronized fun interrupt() {
        check(!closed)
        session.interrupt()
        flush()
    }

    @Synchronized fun events(): String = if (closed) "[]" else session.events()

    /** One explicit vision request on a worker thread. The app selects the image,
     * projector and model. No frame or model path is added to conversation history.
     */
    fun askImage(prompt: String, imagePath: String, modelPath: String, projectorPath: String): String {
        require(prompt.isNotBlank())
        interrupt()
        return LocalIntelligence.execute(JSONObject()
            .put("op", "vision.chat")
            .put("prompt", prompt)
            .put("imagePath", imagePath)
            .put("modelPath", modelPath)
            .put("projectorPath", projectorPath)) as String
    }

    @Synchronized override fun close() {
        if (closed) return
        closed = true
        session.shutdown()
        session.close()
        mic?.let { recorder ->
            if (recorder.recordingState == AudioRecord.RECORDSTATE_RECORDING) recorder.stop()
            recorder.release()
        }
        echo?.release()
        speaker?.release()
    }
}
