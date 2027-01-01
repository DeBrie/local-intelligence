package dev.localintelligence.smoke;

import android.content.Context;
import androidx.test.platform.app.InstrumentationRegistry;
import com.localintelligence.LocalIntelligence;
import java.io.File;
import java.io.FileOutputStream;
import java.io.InputStream;
import org.json.JSONObject;
import org.json.JSONTokener;
import org.junit.Test;
import uniffi.local_intelligence_sdk.SdkException;
import static org.junit.Assert.*;

public class PackageTest {
    @Test public void offlineGguf() throws Exception {
        JSONObject device = LocalIntelligence.device();
        assertTrue(device.getBoolean("gguf"));
        assertTrue(device.getBoolean("ggufVulkan"));
        Context context = InstrumentationRegistry.getInstrumentation().getContext();
        File model = File.createTempFile("smoke", ".gguf", context.getCacheDir());
        try {
            try (InputStream input = context.getAssets().open("smoke.gguf");
                 FileOutputStream output = new FileOutputStream(model)) {
                byte[] buffer = new byte[65536];
                int n;
                while ((n = input.read(buffer)) != -1) output.write(buffer, 0, n);
            }
            JSONObject request = new JSONObject().put("op", "gguf.probe")
                .put("modelPath", model.getPath()).put("ggufAcceleration", "cpu");
            JSONObject placement = (JSONObject) LocalIntelligence.execute(request);
            assertEquals("cpu", placement.getString("provider"));
            assertEquals(0, placement.getInt("offloadedLayers"));
            String chat = request.put("op", "chat").put("maxTokens", 12)
                .put("prompt", "What is the capital of France?").toString();
            StringBuilder deltas = new StringBuilder();
            String response = LocalIntelligence.stream(chat, text -> {
                deltas.append(text);
                return true;
            });
            assertFalse(deltas.toString().trim().isEmpty());
            assertEquals(deltas.toString(), new JSONTokener(response).nextValue());
            try {
                LocalIntelligence.stream(chat, text -> false);
                fail("Expected cancellation");
            } catch (SdkException.Request expected) {
                assertEquals("Generation cancelled", expected.getDetail());
            }
            assertEquals("true", LocalIntelligence.execute("{\"op\":\"unload\"}"));
            assertEquals(response, LocalIntelligence.execute(chat));
        } finally {
            LocalIntelligence.execute("{\"op\":\"unload\"}");
            model.delete();
        }
    }
}
