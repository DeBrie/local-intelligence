package com.localintelligence.chat

import org.junit.Assert.*
import org.junit.Test

class GenerationTest {
    @Test fun cancelDuringLoadPreventsStart() {
        val generation = Generation()
        generation.cancel()
        var started = false
        assertThrows(IllegalStateException::class.java) {
            generation.start({ fail("No session to cancel") }) { started = true }
        }
        assertFalse(started)
    }

    @Test fun cancellationIsIdempotentAndPerRequest() {
        val first = Generation()
        var calls = 0
        assertEquals("started", first.start({ calls++ }) { "started" })
        first.cancel()
        first.cancel()
        assertTrue(first.cancelled)
        assertEquals(1, calls)
        assertFalse(Generation().cancelled)
    }

    @Test fun lateCancellationCannotCallClosedNativeSession() {
        val finished = Generation()
        finished.start({ fail("Native session was already closed") }) {}
        finished.detach()
        finished.cancel()
        assertTrue(finished.cancelled)
    }
}
