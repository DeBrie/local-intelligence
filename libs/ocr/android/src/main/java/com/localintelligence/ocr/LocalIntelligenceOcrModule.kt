package com.localintelligence.ocr

import android.net.Uri
import com.facebook.react.bridge.*
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.text.TextRecognition
import com.google.mlkit.vision.text.latin.TextRecognizerOptions
import java.io.File

class LocalIntelligenceOcrModule(context: ReactApplicationContext) : ReactContextBaseJavaModule(context) {
    override fun getName() = "LocalIntelligenceOcr"

    @ReactMethod
    fun extractText(path: String, promise: Promise) {
        try {
            val image = InputImage.fromFilePath(reactApplicationContext, Uri.fromFile(File(path)))
            val recognizer = TextRecognition.getClient(TextRecognizerOptions.DEFAULT_OPTIONS)
            recognizer.process(image).addOnCompleteListener { task ->
                recognizer.close()
                if (!task.isSuccessful) {
                    promise.reject("OCR_FAILED", task.exception)
                    return@addOnCompleteListener
                }
                val lines = Arguments.createArray()
                val width = image.width.toDouble()
                val height = image.height.toDouble()
                for (block in task.result.textBlocks) for (line in block.lines) {
                    val rect = line.boundingBox ?: continue
                    lines.pushMap(Arguments.createMap().apply {
                        putString("text", line.text)
                        putMap("bounds", Arguments.createMap().apply {
                            putDouble("x", rect.left / width)
                            putDouble("y", rect.top / height)
                            putDouble("width", rect.width() / width)
                            putDouble("height", rect.height() / height)
                        })
                    })
                }
                promise.resolve(Arguments.createMap().apply {
                    putString("text", task.result.text)
                    putArray("lines", lines)
                })
            }
        } catch (e: Exception) {
            promise.reject("OCR_FAILED", e)
        }
    }
}
