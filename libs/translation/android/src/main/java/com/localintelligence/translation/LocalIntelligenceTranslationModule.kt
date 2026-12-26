package com.localintelligence.translation

import com.facebook.react.bridge.*
import com.google.mlkit.nl.translate.TranslateLanguage
import com.google.mlkit.nl.translate.Translation
import com.google.mlkit.nl.translate.TranslatorOptions

class LocalIntelligenceTranslationModule(context: ReactApplicationContext) : ReactContextBaseJavaModule(context) {
    override fun getName() = "LocalIntelligenceTranslation"

    @ReactMethod
    fun prepare(source: String, target: String, promise: Promise) = run(null, source, target, promise)

    @ReactMethod
    fun translate(text: String, source: String, target: String, promise: Promise) = run(text, source, target, promise)

    private fun run(text: String?, source: String, target: String, promise: Promise) {
        val from = TranslateLanguage.fromLanguageTag(source)
        val to = TranslateLanguage.fromLanguageTag(target)
        if (from == null || to == null || from == to) {
            promise.reject("UNSUPPORTED_LANGUAGE", "Unsupported language pair")
            return
        }
        try {
            val translator = Translation.getClient(TranslatorOptions.Builder()
                .setSourceLanguage(from).setTargetLanguage(to).build())
            val task = if (text == null) translator.downloadModelIfNeeded() else translator.translate(text)
            task.addOnCompleteListener { result ->
                translator.close()
                if (result.isSuccessful) promise.resolve(result.result)
                else promise.reject(if (text == null) "MODEL_DOWNLOAD_FAILED" else "TRANSLATION_FAILED", result.exception)
            }
        } catch (e: Exception) {
            promise.reject("TRANSLATION_FAILED", e)
        }
    }
}
