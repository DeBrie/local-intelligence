package com.localintelligence;

import org.json.JSONTokener;
import org.junit.Test;
import static org.junit.Assert.*;
import uniffi.local_intelligence_sdk.SdkException;

public class JavaParityTest {
    @Test public void parity() {
        ParityFixture.run("java", (request, op) -> {
            if (!op.equals("chat")) return LocalIntelligence.execute(request);

            StringBuilder deltas = new StringBuilder();
            String response = LocalIntelligence.stream(request, delta -> {
                deltas.append(delta);
                return true;
            });
            assertTrue(deltas.length() > 0);
            assertEquals(deltas.toString(), new JSONTokener(response).nextValue());

            try {
                LocalIntelligence.stream(request, delta -> false);
                fail("Expected chat cancellation");
            } catch (SdkException.Request expected) {
                assertEquals("Generation cancelled", expected.getDetail());
            }
            return response;
        });
    }
}
