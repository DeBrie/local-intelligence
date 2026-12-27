package com.localintelligence;

import org.junit.Test;
import static org.junit.Assert.*;
import uniffi.local_intelligence_sdk.SdkException;

public class JavaTest {
    @Test public void deviceAndErrors() throws Exception {
        assertTrue(LocalIntelligence.device().getInt("cpuThreads") > 0);
        assertTrue(((org.json.JSONArray) LocalIntelligence.models("list")).length() > 0);
        try {
            LocalIntelligence.execute("invalid");
            fail("Expected an SDK exception");
        } catch (SdkException.Request expected) {
            assertFalse(expected.getDetail().isEmpty());
        }
    }
}
