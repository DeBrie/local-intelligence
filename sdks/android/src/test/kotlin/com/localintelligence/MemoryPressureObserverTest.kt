package com.localintelligence

import android.content.ComponentCallbacks2
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit.SECONDS
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import org.junit.Assert.*
import org.junit.Test

@Suppress("DEPRECATION")
class MemoryPressureObserverTest {
    @Test fun respectsRunningAndBackgroundThresholds() {
        for (hidden in listOf(false, true)) {
            val calls = AtomicInteger()
            val worker = Executors.newSingleThreadExecutor()
            val observer = MemoryPressureObserver(hidden, {}, worker) { calls.incrementAndGet() }
            observer.use {
                val levels = listOf(
                    ComponentCallbacks2.TRIM_MEMORY_RUNNING_MODERATE to false,
                    ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW to true,
                    ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL to true,
                    ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN to hidden,
                    ComponentCallbacks2.TRIM_MEMORY_BACKGROUND to true,
                    ComponentCallbacks2.TRIM_MEMORY_COMPLETE to true,
                )
                for ((level, expected) in levels) {
                    observer.onTrimMemory(level)
                    worker.submit {}.get(5, SECONDS)
                    assertEquals(if (expected) 1 else 0, calls.getAndSet(0))
                }
            }
            assertTrue(worker.isShutdown)
        }
    }

    @Test fun productionWorkerRunsAwayFromCallbackAndCloseLetsActiveReleaseFinish() {
        val thread = AtomicReference<Thread>()
        val started = CountDownLatch(1)
        val finish = CountDownLatch(1)
        val completed = CountDownLatch(1)
        val observer = MemoryPressureObserver(false, {}) {
            thread.set(Thread.currentThread())
            started.countDown()
            if (finish.await(5, SECONDS)) completed.countDown()
        }
        try {
            observer.onLowMemory()
            assertTrue(started.await(5, SECONDS))
            assertNotSame(Thread.currentThread(), thread.get())
            observer.close()
            finish.countDown()
            assertTrue(completed.await(5, SECONDS))
        } finally {
            finish.countDown()
            observer.close()
        }
    }

    @Test fun coalescesDuringUnloadAndRecoversAfterFailure() {
        val calls = AtomicInteger()
        val started = CountDownLatch(1)
        val finish = CountDownLatch(1)
        val worker = Executors.newSingleThreadExecutor()
        val observer = MemoryPressureObserver(false, {}, worker) {
            if (calls.incrementAndGet() == 1) {
                started.countDown()
                finish.await(5, SECONDS)
                throw IllegalStateException("busy")
            }
        }
        observer.use {
            observer.onLowMemory()
            try {
                assertTrue(started.await(5, SECONDS))
                repeat(100) { observer.onTrimMemory(ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) }
            } finally {
                finish.countDown()
            }
            worker.submit {}.get(5, SECONDS)
            assertEquals(1, calls.get())
            observer.onLowMemory()
            worker.submit {}.get(5, SECONDS)
            assertEquals(2, calls.get())
        }
    }

    @Test fun closeUnregistersOnceAndSkipsQueuedAndFutureCallbacks() {
        val calls = AtomicInteger()
        val finish = CountDownLatch(1)
        val removed = mutableListOf<ComponentCallbacks2>()
        val worker = Executors.newSingleThreadExecutor()
        worker.execute { finish.await(5, SECONDS) }
        val observer = MemoryPressureObserver(false, { removed.add(it) }, worker) { calls.incrementAndGet() }
        try {
            repeat(100) { observer.onLowMemory() }
            observer.close()
            observer.close()
            observer.onLowMemory()
            assertEquals(listOf(observer), removed)
        } finally {
            finish.countDown()
            observer.close()
        }
        assertTrue(worker.awaitTermination(5, SECONDS))
        assertEquals(0, calls.get())
    }
}
