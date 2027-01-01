package com.localintelligence.chat

/** One request. Never cancel a native session after its owner starts closing it. */
internal class Generation {
    @Volatile var cancelled = false
        private set
    private var stop: (() -> Unit)? = null

    @Synchronized
    fun <T> start(cancel: () -> Unit, begin: () -> T): T {
        check(!cancelled) { "Generation cancelled" }
        stop = cancel
        return begin()
    }

    @Synchronized
    fun detach() { stop = null }

    @Synchronized
    fun cancel() {
        if (cancelled) return
        cancelled = true
        stop?.invoke()
    }
}
