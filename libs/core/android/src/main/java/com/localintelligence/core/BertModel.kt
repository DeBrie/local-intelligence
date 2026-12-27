package com.localintelligence.core

import android.content.ComponentCallbacks2
import android.content.Context
import android.content.res.Configuration
import android.os.SystemClock
import java.io.File
import java.util.concurrent.atomic.AtomicReference
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import org.json.JSONObject
import uniffi.local_intelligence_mobile.BertSession
import uniffi.local_intelligence_mobile.MobileException

/** Own one Rust session for the lifetime of a React Native feature module. */
class BertModel(
    private val context: Context,
    private val modelId: String,
    private val scope: CoroutineScope
) : ComponentCallbacks2, AutoCloseable {
    private data class State(
        val ready: Boolean = false,
        val loading: Boolean = false,
        val error: String? = null,
        val intraOpNumThreads: Int? = null
    )

    private val state = AtomicReference(State())
    private var session: BertSession? = null
    private var intraOpNumThreads: UInt? = null
    @Volatile private var lastAccess = SystemClock.elapsedRealtime()

    init {
        context.registerComponentCallbacks(this)
    }

    val isReady: Boolean get() = state.get().ready

    @Synchronized
    fun configureThreads(config: JSONObject) {
        val count = if (config.has("intraOpNumThreads")) {
            // JSONObject.getInt also coerces numeric strings and truncates fractions.
            val value = (config.get("intraOpNumThreads") as? Number)?.toDouble()
            require(value != null && value in 1.0..256.0 && value % 1.0 == 0.0) {
                "intraOpNumThreads must be an integer from 1 to 256"
            }
            value.toUInt()
        } else null

        if (count != intraOpNumThreads) {
            // ORT applies this setting at creation. Discard any session with the old policy.
            unload()
            intraOpNumThreads = count
        }
    }

    fun status(loadingStatus: String = "not_ready"): String {
        val current = state.get()
        return JSONObject().apply {
            put("status", when {
                current.ready -> "ready"
                current.loading -> loadingStatus
                else -> "not_ready"
            })
            put("modelId", modelId)
            put("isModelReady", current.ready)
            put("isModelLoading", current.loading)
            put("intraOpNumThreads", current.intraOpNumThreads)
            put("error", current.error)
        }.toString()
    }

    fun load(path: String, onReady: () -> Unit = {}) {
        val request = State(loading = true)
        state.set(request)
        scope.launch {
            synchronized(this@BertModel) {
                // A reload or memory warning may have superseded a queued load.
                if (state.get() !== request) return@launch
                session?.close()
                session = null
                val loaded = try {
                    // The feature AAR supplies this library, only needed for inference.
                    System.loadLibrary("onnxruntime")
                    val graph = File(path)
                    val vocab = File(graph.parent, if (graph.name == "model.onnx") "vocab.txt" else "$modelId.vocab.txt")
                    BertSession.loadWithThreads(path, vocab.absolutePath, intraOpNumThreads)
                } catch (e: LinkageError) {
                    state.compareAndSet(request, State(error = e.message ?: "Native library unavailable"))
                    return@launch
                } catch (e: Exception) {
                    val message = (e as? MobileException.Failure)?.detail ?: e.message
                    state.compareAndSet(request, State(error = message ?: "Could not load $modelId"))
                    return@launch
                }
                val ready = State(ready = true, intraOpNumThreads = loaded.intraOpNumThreads()?.toInt())
                if (!state.compareAndSet(request, ready)) {
                    loaded.close()
                    return@launch
                }
                session = loaded
                lastAccess = SystemClock.elapsedRealtime()
            }
            if (isActive && isReady) onReady()
        }
    }

    @Synchronized
    fun <T> run(block: (BertSession) -> T): T {
        check(isReady) { "Model not loaded. Call downloadModel() and wait for it to complete before analyzing." }
        lastAccess = SystemClock.elapsedRealtime()
        return block(checkNotNull(session))
    }

    @Synchronized
    fun unload(): Boolean {
        val previous = state.getAndSet(State())
        session?.close()
        session = null
        return previous.ready || previous.loading
    }

    override fun onConfigurationChanged(newConfig: Configuration) {}
    override fun onLowMemory() { unload() }

    override fun onTrimMemory(level: Int) {
        val idle = SystemClock.elapsedRealtime() - lastAccess
        if (level >= ComponentCallbacks2.TRIM_MEMORY_COMPLETE ||
            level >= ComponentCallbacks2.TRIM_MEMORY_MODERATE && idle > 30_000 ||
            level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND && idle > 60_000
        ) unload()
    }

    override fun close() {
        context.unregisterComponentCallbacks(this)
        unload()
    }
}
