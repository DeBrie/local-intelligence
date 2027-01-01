package com.localintelligence

import android.content.ComponentCallbacks2
import android.content.res.Configuration
import java.util.concurrent.ExecutorService
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

// Older Android versions also signal running pressure and onLowMemory.
@Suppress("DEPRECATION", "OVERRIDE_DEPRECATION")
internal class MemoryPressureObserver(
    private val unloadWhenHidden: Boolean,
    private val unregister: (ComponentCallbacks2) -> Unit,
    private val worker: ExecutorService = ThreadPoolExecutor(
        0, 1, 15, TimeUnit.SECONDS, LinkedBlockingQueue<Runnable>(1)
    ) { task -> Thread(task, "LocalIntelligenceUnload") },
    private val unload: () -> Unit = { LocalIntelligence.execute("""{"op":"unload"}""") },
) : ComponentCallbacks2, AutoCloseable {
    private val closed = AtomicBoolean()
    private val pending = AtomicBoolean()

    override fun onConfigurationChanged(newConfig: Configuration) = Unit

    override fun onLowMemory() = requestUnload()

    override fun onTrimMemory(level: Int) {
        // Running and background trim levels have separate severity scales.
        val threshold = if (level < ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) {
            ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW
        } else if (unloadWhenHidden) {
            ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN
        } else {
            ComponentCallbacks2.TRIM_MEMORY_BACKGROUND
        }
        if (level >= threshold) requestUnload()
    }

    private fun requestUnload() {
        if (closed.get() || !pending.compareAndSet(false, true)) return
        try {
            worker.execute {
                try {
                    // Native unload skips busy sessions. A later signal can retry.
                    if (!closed.get()) unload()
                } catch (_: Exception) {
                    // Best effort, including a concurrent model deletion.
                } catch (_: LinkageError) {
                    // The optional native engine may be unavailable on this device.
                } finally {
                    pending.set(false)
                }
            }
        } catch (_: RejectedExecutionException) {
            // close() may race with delivery of the last trim callback.
            pending.set(false)
        }
    }

    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        try {
            unregister(this)
        } finally {
            worker.shutdown()
        }
    }
}
