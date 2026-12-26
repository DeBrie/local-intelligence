package com.localintelligence.chat

import com.facebook.react.bridge.*
import com.facebook.react.modules.core.DeviceEventManagerModule
import com.google.mediapipe.tasks.genai.llminference.LlmInference
import com.google.mediapipe.tasks.genai.llminference.LlmInferenceSession
import java.io.File
import java.util.concurrent.Executors

class LocalIntelligenceChatModule(context: ReactApplicationContext) : ReactContextBaseJavaModule(context) {
    override fun getName() = "LocalIntelligenceChat"

    private val worker = Executors.newSingleThreadExecutor()
    private var activeId: String? = null
    private var session: LlmInferenceSession? = null
    @Volatile private var cancelled = false

    @ReactMethod fun addListener(name: String) {}
    @ReactMethod fun removeListeners(count: Double) {}

    @ReactMethod
    @Synchronized
    fun generate(id: String, prompt: String, modelPath: String, stream: Boolean, promise: Promise) {
        if (activeId != null) {
            promise.reject("BUSY", "Generation is already active")
            return
        }
        activeId = id
        cancelled = false
        worker.execute {
            val result = runCatching { generateResponse(id, prompt, modelPath, stream) }
            val stopped = synchronized(this) {
                activeId = null
                cancelled
            }
            if (stopped) promise.reject("CANCELLED", "Generation cancelled")
            else result.fold({ promise.resolve(it) }, { promise.reject("GENERATION_FAILED", it) })
        }
    }

    private fun generateResponse(id: String, prompt: String, path: String, stream: Boolean): String {
        require(File(path).isFile) { "Missing MediaPipe model" }
        val options = LlmInference.LlmInferenceOptions.builder().setModelPath(path).build()
        return LlmInference.createFromOptions(reactApplicationContext, options).use { engine ->
            val config = LlmInferenceSession.LlmInferenceSessionOptions.builder().build()
            LlmInferenceSession.createFromOptions(engine, config).use { current ->
                current.addQueryChunk(prompt)
                try {
                    val response = synchronized(this) {
                        check(!cancelled)
                        session = current
                        current.generateResponseAsync { fragment, _ ->
                            if (stream && !cancelled && fragment.isNotEmpty()) {
                                val event = Arguments.createMap().apply {
                                    putString("id", id)
                                    putString("delta", fragment)
                                }
                                reactApplicationContext.getJSModule(DeviceEventManagerModule.RCTDeviceEventEmitter::class.java)
                                    .emit("LocalIntelligenceChatDelta", event)
                            }
                        }
                    }
                    response.get()
                } finally {
                    synchronized(this) { session = null }
                }
            }
        }
    }

    @ReactMethod
    @Synchronized
    fun cancel(id: String) {
        if (activeId != id || cancelled) return
        cancelled = true
        session?.cancelGenerateResponseAsync()
    }

    @Synchronized
    override fun invalidate() {
        activeId?.let { cancel(it) }
        worker.shutdown()
        super.invalidate()
    }
}
