package com.localintelligence.speech

import android.os.Handler
import android.os.Looper
import android.speech.tts.TextToSpeech
import android.speech.tts.UtteranceProgressListener
import com.facebook.react.bridge.*
import java.util.Locale

class LocalIntelligenceSpeechModule(context: ReactApplicationContext) : ReactContextBaseJavaModule(context) {
    override fun getName() = "LocalIntelligenceSpeech"

    private val main = Handler(Looper.getMainLooper())
    private var engine: TextToSpeech? = null
    private var pending: Promise? = null

    @ReactMethod
    fun speak(text: String, language: String, promise: Promise) {
        main.post {
            if (pending != null) {
                promise.reject("BUSY", "Speech is already active")
                return@post
            }
            pending = promise
            try {
                engine = TextToSpeech(reactApplicationContext) { status ->
                    main.post { play(status, text, language, promise) }
                }
            } catch (e: Exception) {
                finish(promise, "SPEECH_FAILED", e.message ?: "Voice initialization failed")
            }
        }
    }

    private fun play(status: Int, text: String, language: String, promise: Promise) {
        if (pending !== promise) return
        val tts = engine
        if (tts == null || status != TextToSpeech.SUCCESS) {
            finish(promise, "SPEECH_FAILED", "Voice initialization failed")
            return
        }
        try {
            val locale = Locale.forLanguageTag(language)
            val voice = tts.voices?.filter {
                !it.isNetworkConnectionRequired && it.locale.language == locale.language &&
                    TextToSpeech.Engine.KEY_FEATURE_NOT_INSTALLED !in it.features
            }?.maxByOrNull { if (it.locale == locale) 1 else 0 }
            if (voice == null || tts.setVoice(voice) != TextToSpeech.SUCCESS) {
                finish(promise, "VOICE_UNAVAILABLE", "No installed offline voice for this language")
                return
            }
            tts.setOnUtteranceProgressListener(object : UtteranceProgressListener() {
                override fun onStart(id: String) {}
                override fun onDone(id: String) { main.post { finish(promise) } }
                @Deprecated("Required by UtteranceProgressListener")
                override fun onError(id: String) {
                    main.post { finish(promise, "SPEECH_FAILED", "Voice playback failed") }
                }
                override fun onStop(id: String, interrupted: Boolean) {
                    main.post { finish(promise, "CANCELLED", "Speech interrupted") }
                }
            })
            if (tts.speak(text, TextToSpeech.QUEUE_FLUSH, null, "speech") == TextToSpeech.ERROR) {
                finish(promise, "SPEECH_FAILED", "Voice playback failed")
            }
        } catch (e: Exception) {
            finish(promise, "SPEECH_FAILED", e.message ?: "Voice playback failed")
        }
    }

    private fun finish(promise: Promise, code: String? = null, message: String = "") {
        if (pending !== promise) return
        pending = null
        engine?.stop()
        engine?.shutdown()
        engine = null
        if (code == null) promise.resolve(null) else promise.reject(code, message)
    }

    @ReactMethod
    fun stop(promise: Promise) {
        main.post {
            val current = pending
            current?.let { finish(it, "CANCELLED", "Speech cancelled") }
            promise.resolve(current != null)
        }
    }

    override fun invalidate() {
        main.post { pending?.let { finish(it, "CANCELLED", "Speech cancelled") } }
        super.invalidate()
    }
}
