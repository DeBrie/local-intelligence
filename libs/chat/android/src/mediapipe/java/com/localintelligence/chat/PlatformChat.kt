package com.localintelligence.chat

import android.content.Context
import com.google.mediapipe.tasks.genai.llminference.LlmInference
import com.google.mediapipe.tasks.genai.llminference.LlmInferenceSession

internal fun Generation.respond(context: Context, path: String, prompt: String, emit: (String) -> Unit): String {
    require(!path.endsWith(".litertlm", ignoreCase = true)) {
        "Rebuild with localIntelligenceChatEngine=litertlm for .litertlm files"
    }
    val options = LlmInference.LlmInferenceOptions.builder().setModelPath(path).build()
    return LlmInference.createFromOptions(context, options).use { engine ->
        val config = LlmInferenceSession.LlmInferenceSessionOptions.builder().build()
        LlmInferenceSession.createFromOptions(engine, config).use { current ->
            current.addQueryChunk(prompt)
            try {
                start({ current.cancelGenerateResponseAsync() }) {
                    current.generateResponseAsync { fragment, _ -> emit(fragment) }
                }.get()
            } finally {
                detach()
            }
        }
    }
}
