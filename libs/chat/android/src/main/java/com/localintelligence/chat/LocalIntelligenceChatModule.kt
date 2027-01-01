package com.localintelligence.chat

import com.facebook.react.bridge.*
import com.facebook.react.modules.core.DeviceEventManagerModule
import java.io.File
import java.util.concurrent.Executors

class LocalIntelligenceChatModule(context: ReactApplicationContext) : ReactContextBaseJavaModule(context) {
    override fun getName() = "LocalIntelligenceChat"

    private val worker = Executors.newSingleThreadExecutor()
    private var activeId: String? = null
    private var active: Generation? = null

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
        val request = Generation()
        active = request
        worker.execute {
            val result = runCatching {
                val file = File(modelPath)
                require(file.isAbsolute && file.isFile) { "Missing local chat model" }
                request.respond(reactApplicationContext, modelPath, prompt) { fragment ->
                    if (stream && !request.cancelled && fragment.isNotEmpty()) {
                        val event = Arguments.createMap().apply {
                            putString("id", id)
                            putString("delta", fragment)
                        }
                        reactApplicationContext.getJSModule(DeviceEventManagerModule.RCTDeviceEventEmitter::class.java)
                            .emit("LocalIntelligenceChatDelta", event)
                    }
                }
            }
            val stopped = synchronized(this) {
                activeId = null
                active = null
                request.cancelled
            }
            if (stopped) promise.reject("CANCELLED", "Generation cancelled")
            else result.fold({ promise.resolve(it) }, { promise.reject("GENERATION_FAILED", it) })
        }
    }

    @ReactMethod
    @Synchronized
    fun cancel(id: String) {
        if (activeId == id) active?.cancel()
    }

    @Synchronized
    override fun invalidate() {
        activeId?.let { cancel(it) }
        worker.shutdown()
        super.invalidate()
    }
}
