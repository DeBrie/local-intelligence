package com.localintelligence

import android.content.Context
import org.json.JSONObject
import org.json.JSONTokener
import uniffi.local_intelligence_sdk.DeltaListener
import uniffi.local_intelligence_sdk.SdkException
import uniffi.local_intelligence_sdk.stream as streamNative
import uniffi.local_intelligence_sdk.execute as executeNative

/** Synchronous local operations. Call from a worker thread. */
object LocalIntelligence {
    @JvmStatic
    @Throws(SdkException::class)
    fun execute(request: String): String = executeNative(request)

    /**
     * Register once per app to release idle models asynchronously on memory pressure.
     * Set unloadWhenHidden to also release them as soon as the UI becomes hidden.
     * Close the handle to unregister and discard queued work. An active release may finish.
     */
    @JvmStatic
    @JvmOverloads
    fun observeMemoryPressure(context: Context, unloadWhenHidden: Boolean = false): AutoCloseable {
        val app = requireNotNull(context.applicationContext) { "Expected an application context" }
        val observer = MemoryPressureObserver(unloadWhenHidden, app::unregisterComponentCallbacks)
        app.registerComponentCallbacks(observer)
        return observer
    }

    /** List packages, or manage one by operation or ID in an app-owned directory. */
    @JvmStatic
    @JvmOverloads
    @Throws(SdkException::class, org.json.JSONException::class)
    fun models(action: String, modelId: String = "", modelRoot: String = ""): Any =
        execute(JSONObject().put("op", "model.$action").put("modelId", modelId).put("modelRoot", modelRoot))

    fun interface Listener {
        fun onDelta(delta: String): Boolean
    }

    /** Return false to stop generation. Never unwind a Java exception across UniFFI. */
    @JvmStatic
    @Throws(SdkException::class)
    fun stream(request: String, listener: Listener): String {
        var failure: Throwable? = null
        try {
            return streamNative(request, object : DeltaListener {
                override fun onDelta(delta: String): Boolean = try {
                    listener.onDelta(delta)
                } catch (error: Throwable) {
                    failure = error
                    false
                }
            })
        } catch (error: SdkException) {
            throw failure ?: error
        }
    }

    /** Returns JSONObject, JSONArray, a scalar or JSONObject.NULL. */
    @JvmStatic
    @Throws(SdkException::class, org.json.JSONException::class)
    fun execute(request: JSONObject): Any = JSONTokener(execute(request.toString())).nextValue()

    @JvmStatic
    @Throws(SdkException::class, org.json.JSONException::class)
    fun device(): JSONObject = execute(JSONObject().put("op", "device")) as JSONObject

    @JvmStatic
    @JvmOverloads
    @Throws(SdkException::class, org.json.JSONException::class)
    fun tokenize(vocabPath: String, text: String, maxLength: Int = 512): JSONObject =
        execute(
            JSONObject().put("op", "tokenize").put("vocabPath", vocabPath)
                .put("text", text).put("maxLength", maxLength)
        ) as JSONObject
}
