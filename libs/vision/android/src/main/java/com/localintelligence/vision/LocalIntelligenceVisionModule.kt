package com.localintelligence.vision

import android.net.Uri
import com.facebook.react.bridge.*
import com.google.mlkit.vision.common.InputImage
import com.google.mlkit.vision.label.ImageLabeling
import com.google.mlkit.vision.label.defaults.ImageLabelerOptions
import com.google.mlkit.vision.objects.ObjectDetection
import com.google.mlkit.vision.objects.defaults.ObjectDetectorOptions
import java.io.File

class LocalIntelligenceVisionModule(context: ReactApplicationContext) : ReactContextBaseJavaModule(context) {
    override fun getName() = "LocalIntelligenceVision"

    private fun image(path: String) = InputImage.fromFilePath(reactApplicationContext, Uri.fromFile(File(path)))

    private fun label(text: String, confidence: Float) = Arguments.createMap().apply {
        putString("label", text)
        putDouble("confidence", confidence.toDouble())
    }

    @ReactMethod
    fun classifyImage(path: String, promise: Promise) {
        try {
            val input = image(path)
            val client = ImageLabeling.getClient(ImageLabelerOptions.DEFAULT_OPTIONS)
            client.process(input).addOnCompleteListener { task ->
                client.close()
                if (!task.isSuccessful) {
                    promise.reject("CLASSIFICATION_FAILED", task.exception)
                    return@addOnCompleteListener
                }
                val result = Arguments.createArray()
                task.result.forEach { result.pushMap(label(it.text, it.confidence)) }
                promise.resolve(result)
            }
        } catch (e: Exception) {
            promise.reject("CLASSIFICATION_FAILED", e)
        }
    }

    @ReactMethod
    fun detectObjects(path: String, modelPath: String, promise: Promise) {
        try {
            val input = image(path)
            val options = ObjectDetectorOptions.Builder()
                .setDetectorMode(ObjectDetectorOptions.SINGLE_IMAGE_MODE)
                .enableMultipleObjects().enableClassification().build()
            val client = ObjectDetection.getClient(options)
            client.process(input).addOnCompleteListener { task ->
                client.close()
                if (!task.isSuccessful) {
                    promise.reject("DETECTION_FAILED", task.exception)
                    return@addOnCompleteListener
                }
                val result = Arguments.createArray()
                val width = input.width.toDouble()
                val height = input.height.toDouble()
                for (obj in task.result) {
                    val rect = obj.boundingBox
                    val labels = Arguments.createArray()
                    obj.labels.forEach { labels.pushMap(label(it.text, it.confidence)) }
                    result.pushMap(Arguments.createMap().apply {
                        putArray("labels", labels)
                        putMap("bounds", Arguments.createMap().apply {
                            putDouble("x", rect.left / width)
                            putDouble("y", rect.top / height)
                            putDouble("width", rect.width() / width)
                            putDouble("height", rect.height() / height)
                        })
                    })
                }
                promise.resolve(result)
            }
        } catch (e: Exception) {
            promise.reject("DETECTION_FAILED", e)
        }
    }
}
