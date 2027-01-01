package com.localintelligence.chat

import android.content.Context
import android.os.Process
import com.google.ai.edge.litertlm.Backend
import com.google.ai.edge.litertlm.Content
import com.google.ai.edge.litertlm.Engine
import com.google.ai.edge.litertlm.EngineConfig
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking

internal fun Generation.respond(context: Context, path: String, prompt: String, emit: (String) -> Unit): String {
    require(Process.is64Bit()) { "LiteRT-LM requires a 64-bit Android process" }
    require(path.endsWith(".litertlm", ignoreCase = true)) { "Expected a local .litertlm model" }
    val config = EngineConfig(modelPath = path, backend = Backend.CPU(), cacheDir = context.cacheDir.path)
    return Engine(config).use { engine ->
        engine.initialize()
        engine.createConversation().use { conversation ->
            val response = StringBuilder()
            // The React Native module already owns a dedicated worker thread.
            runBlocking {
                val job = launch(start = CoroutineStart.LAZY) {
                    conversation.sendMessageStream(prompt).collect { message ->
                        for (part in message.contents.contents) {
                            if (part is Content.Text && !cancelled) {
                                response.append(part.text)
                                emit(part.text)
                            }
                        }
                    }
                }
                try {
                    start({
                        job.cancel()
                        conversation.cancelProcess()
                    }) { job.start() }
                    job.join()
                } finally {
                    detach()
                }
            }
            response.toString()
        }
    }
}
