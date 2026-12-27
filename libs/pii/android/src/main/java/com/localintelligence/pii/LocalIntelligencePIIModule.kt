package com.localintelligence.pii

import com.facebook.react.bridge.*
import com.facebook.react.modules.core.DeviceEventManagerModule
import com.localintelligence.core.BertModel
import kotlinx.coroutines.*
import org.json.JSONArray
import org.json.JSONObject
import java.util.regex.Pattern
import uniffi.local_intelligence_mobile.MobileException

class LocalIntelligencePIIModule(reactContext: ReactApplicationContext) :
    ReactContextBaseJavaModule(reactContext) {

    companion object {
        const val NAME = "LocalIntelligencePII"
        const val MODEL_ID = "bert-small-pii"
    }

    private val scope = CoroutineScope(Dispatchers.Default + SupervisorJob())
    private var isInitialized = false
    private var config = PIIConfig()
    private val customPatterns = java.util.concurrent.ConcurrentHashMap<String, CustomPattern>()
    private var stats = PIIStats()
    private val model = BertModel(reactContext, MODEL_ID, scope)

    override fun invalidate() {
        scope.cancel()
        model.close()
        super.invalidate()
    }

    private val regexPatterns = mapOf(
        "email_address" to PatternInfo(
            """[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\.[a-zA-Z]{2,}""",
            "email_address"
        ),
        "phone_number" to PatternInfo("""(?<!\d)(?:\+?1[-. ]?)?(?:\([0-9]{3}\)|[0-9]{3})[-. ]?[0-9]{3}[-. ]?[0-9]{4}(?!\d)""", "phone_number"),
        "us_ssn" to PatternInfo("""\b(?!000|666|9\d{2})[0-8]\d{2}-(?!00)\d{2}-(?!0000)\d{4}\b""", "us_ssn"),
        "credit_card" to PatternInfo(
            """\b(?:[0-9]{4}[-\s]?){3}[0-9]{4}\b""",
            "credit_card"
        ),
        "ip_address" to PatternInfo(
            """\b(?:[0-9]{1,3}\.){3}[0-9]{1,3}\b""",
            "ip_address"
        ),
        "url" to PatternInfo(
            """https?://[^\s]+""",
            "url"
        ),
        "iban_code" to PatternInfo(
            """\b[A-Z]{2}[0-9]{2}[A-Z0-9]{4}[0-9]{7}([A-Z0-9]?){0,16}\b""",
            "iban_code"
        ),
        "mac_address" to PatternInfo(
            """\b([0-9A-Fa-f]{2}[:-]){5}([0-9A-Fa-f]{2})\b""",
            "mac_address"
        ),
        "coordinate" to PatternInfo(
            """\b[-+]?([1-8]?\d(\.\d+)?|90(\.0+)?),\s*[-+]?(180(\.0+)?|((1[0-7]\d)|([1-9]?\d))(\.\d+)?)\b""",
            "coordinate"
        ),
        "address" to PatternInfo(
            """\b\d+\s+[A-Z][a-z]+(?:\s+[A-Z][a-z]+)*\s+(?:Street|St|Avenue|Ave|Road|Rd|Boulevard|Blvd|Drive|Dr|Lane|Ln|Way|Court|Ct)\b""",
            "address"
        )
    )

    data class PIIConfig(
        var enabledTypes: List<String> = listOf(
            "person", "organization", "location", "email_address", "phone_number",
            "us_ssn", "credit_card", "date_time", "ip_address", "url"
        ),
        var redactionChar: String = "*",
        var minConfidence: Double = 0.7,
        var preserveLength: Boolean = true
    )

    data class PatternInfo(val pattern: String, val type: String)
    data class CustomPattern(val name: String, val pattern: String, val type: String)

    data class PIIStats(
        var totalScanned: Int = 0,
        var totalRedacted: Int = 0,
        var byType: MutableMap<String, Int> = mutableMapOf(),
        var totalProcessingTimeMs: Double = 0.0,
        var processCount: Int = 0
    )

    data class PIIEntity(
        val type: String,
        val text: String,
        val startIndex: Int,
        val endIndex: Int,
        val confidence: Double
    )

    override fun getName(): String = NAME

    private fun sendEvent(eventName: String, params: WritableMap) {
        reactApplicationContext
            .getJSModule(DeviceEventManagerModule.RCTDeviceEventEmitter::class.java)
            .emit(eventName, params)
    }

    @ReactMethod
    fun addListener(eventName: String) {}

    @ReactMethod
    fun removeListeners(count: Int) {}
    
    @ReactMethod
    fun notifyModelDownloaded(modelId: String, path: String) {
        if (modelId == MODEL_ID) model.load(path)
    }

    @ReactMethod
    fun initialize(configJson: String, promise: Promise) {
        try {
            val configObj = JSONObject(configJson)
            model.configureThreads(configObj)
            
            if (configObj.has("enabledTypes")) {
                val typesArray = configObj.getJSONArray("enabledTypes")
                config.enabledTypes = (0 until typesArray.length()).map { typesArray.getString(it) }
            }
            if (configObj.has("redactionChar")) {
                config.redactionChar = configObj.getString("redactionChar")
            }
            if (configObj.has("minConfidence")) {
                config.minConfidence = configObj.getDouble("minConfidence")
            }
            if (configObj.has("preserveLength")) {
                config.preserveLength = configObj.getBoolean("preserveLength")
            }
            
            customPatterns.clear()
            isInitialized = true
            promise.resolve(true)
        } catch (e: Exception) {
            promise.reject("INIT_ERROR", "Failed to initialize PII module", e)
        }
    }

    private fun needsModel() = config.enabledTypes.any { it !in regexPatterns && it != "custom" }

    @ReactMethod
    fun detectEntities(text: String, promise: Promise) {
        if (!isInitialized) {
            promise.reject("NOT_INITIALIZED", "PII module not initialized")
            return
        }
        
        if (needsModel() && !model.isReady) {
            promise.reject("MODEL_NOT_READY", "Download and load bert-small-pii before scanning.")
            return
        }

        scope.launch {
            try {
                val startTime = System.currentTimeMillis()
                val entities = detectEntitiesInternal(text)
                val processingTime = (System.currentTimeMillis() - startTime).toDouble()
                
                updateStats(entities, processingTime)
                
                val jsonArray = JSONArray()
                entities.forEach { entity ->
                    jsonArray.put(JSONObject().apply {
                        put("type", entity.type)
                        put("text", entity.text)
                        put("startIndex", entity.startIndex)
                        put("endIndex", entity.endIndex)
                        put("confidence", entity.confidence)
                    })
                }
                
                promise.resolve(jsonArray.toString())
            } catch (e: Exception) {
                promise.reject("DETECT_ERROR", e.message, e)
            }
        }
    }

    @ReactMethod
    fun redactText(text: String, promise: Promise) {
        if (!isInitialized) {
            promise.reject("NOT_INITIALIZED", "PII module not initialized")
            return
        }

        if (needsModel() && !model.isReady) {
            promise.reject("MODEL_NOT_READY", "Download and load bert-small-pii before scanning.")
            return
        }

        scope.launch {
            try {
                val startTime = System.currentTimeMillis()
                val entities = detectEntitiesInternal(text)
                val redactedText = performRedaction(text, entities)
                val processingTime = (System.currentTimeMillis() - startTime).toDouble()
                
                updateStats(entities, processingTime)
                
                val result = JSONObject().apply {
                    put("originalText", text)
                    put("redactedText", redactedText)
                    put("entities", JSONArray().apply {
                        entities.forEach { entity ->
                            put(JSONObject().apply {
                                put("type", entity.type)
                                put("text", entity.text)
                                put("startIndex", entity.startIndex)
                                put("endIndex", entity.endIndex)
                                put("confidence", entity.confidence)
                            })
                        }
                    })
                    put("processingTimeMs", processingTime)
                }
                
                // Emit event
                val params = Arguments.createMap().apply {
                    putString("text", redactedText)
                    putString("entities", result.getJSONArray("entities").toString())
                }
                sendEvent("onPIIRedaction", params)
                
                promise.resolve(result.toString())
            } catch (e: Exception) {
                promise.reject("REDACT_ERROR", e.message, e)
            }
        }
    }

    @ReactMethod
    fun redactBatch(texts: ReadableArray, promise: Promise) {
        if (!isInitialized) {
            promise.reject("NOT_INITIALIZED", "PII module not initialized")
            return
        }

        if (needsModel() && !model.isReady) {
            promise.reject("MODEL_NOT_READY", "Download and load bert-small-pii before scanning.")
            return
        }

        scope.launch {
            try {
                val results = JSONArray()
                
                for (i in 0 until texts.size()) {
                    val text = texts.getString(i) ?: continue
                    val startTime = System.currentTimeMillis()
                    val entities = detectEntitiesInternal(text)
                    val redactedText = performRedaction(text, entities)
                    val processingTime = (System.currentTimeMillis() - startTime).toDouble()
                    
                    updateStats(entities, processingTime)
                    results.put(JSONObject().apply {
                        put("originalText", text)
                        put("redactedText", redactedText)
                        put("entities", JSONArray().apply {
                            entities.forEach { entity ->
                                put(JSONObject().apply {
                                    put("type", entity.type)
                                    put("text", entity.text)
                                    put("startIndex", entity.startIndex)
                                    put("endIndex", entity.endIndex)
                                    put("confidence", entity.confidence)
                                })
                            }
                        })
                        put("processingTimeMs", processingTime)
                    })
                }
                
                promise.resolve(results.toString())
            } catch (e: Exception) {
                promise.reject("BATCH_ERROR", e.message, e)
            }
        }
    }

    @ReactMethod
    fun addCustomPattern(name: String, pattern: String, type: String, promise: Promise) {
        try {
            Pattern.compile(pattern)
            customPatterns[name] = CustomPattern(name, pattern, type)
            promise.resolve(true)
        } catch (e: Exception) {
            promise.reject("INVALID_PATTERN", "Invalid regex pattern", e)
        }
    }

    @ReactMethod
    fun removeCustomPattern(name: String, promise: Promise) {
        val removed = customPatterns.remove(name) != null
        promise.resolve(removed)
    }

    @Synchronized
    @ReactMethod
    fun getStats(promise: Promise) {
        try {
            val avgTime = if (stats.processCount > 0) {
                stats.totalProcessingTimeMs / stats.processCount
            } else 0.0
            
            val result = JSONObject().apply {
                put("totalScanned", stats.totalScanned)
                put("totalRedacted", stats.totalRedacted)
                put("byType", JSONObject(stats.byType.toMap()))
                put("averageProcessingTimeMs", avgTime)
            }
            
            promise.resolve(result.toString())
        } catch (e: Exception) {
            promise.reject("STATS_ERROR", "Failed to get stats", e)
        }
    }

    @Synchronized
    @ReactMethod
    fun resetStats(promise: Promise) {
        stats = PIIStats()
        promise.resolve(true)
    }

    @ReactMethod
    fun unloadModel(promise: Promise) {
        scope.launch {
            val released = model.unload()
            promise.resolve(released)
        }
    }

    @ReactMethod
    fun getModelStatus(promise: Promise) {
        promise.resolve(model.status(loadingStatus = "downloading"))
    }

    private fun detectEntitiesInternal(text: String): List<PIIEntity> {
        val entities = mutableListOf<PIIEntity>()
        
        // Regex-based detection for structured PII
        regexPatterns.forEach { (_, patternInfo) ->
            if (config.enabledTypes.contains(patternInfo.type)) {
                try {
                    val pattern = Pattern.compile(patternInfo.pattern)
                    val matcher = pattern.matcher(text)
                    
                    while (matcher.find()) {
                        entities.add(PIIEntity(
                            type = patternInfo.type,
                            text = matcher.group(),
                            startIndex = matcher.start(),
                            endIndex = matcher.end(),
                            confidence = 0.95
                        ))
                    }
                } catch (e: Exception) {
                    // Skip invalid patterns
                }
            }
        }
        
        // Custom patterns
        customPatterns.values.forEach { customPattern ->
            try {
                val pattern = Pattern.compile(customPattern.pattern)
                val matcher = pattern.matcher(text)
                
                while (matcher.find()) {
                    entities.add(PIIEntity(
                        type = customPattern.type,
                        text = matcher.group(),
                        startIndex = matcher.start(),
                        endIndex = matcher.end(),
                        confidence = 0.90
                    ))
                }
            } catch (e: Exception) {
                // Skip invalid patterns
            }
        }
        
        if (needsModel()) detectWithBERT(text, entities)
        val sorted = entities.filter { it.confidence >= config.minConfidence && it.startIndex < it.endIndex }
            .sortedWith(compareBy<PIIEntity> { it.startIndex }.thenByDescending { it.endIndex })
        // Merge overlaps, including the tail of a partially intersecting match.
        val merged = mutableListOf<PIIEntity>()
        for (entity in sorted) {
            val last = merged.lastOrNull()
            if (last == null || last.endIndex <= entity.startIndex) {
                merged.add(entity)
            } else if (entity.endIndex > last.endIndex) {
                merged[merged.lastIndex] = last.copy(
                    text = text.substring(last.startIndex, entity.endIndex),
                    endIndex = entity.endIndex,
                    confidence = minOf(last.confidence, entity.confidence)
                )
            }
        }
        return merged
    }

    private fun detectWithBERT(text: String, entities: MutableList<PIIEntity>) {
        val spans = try {
            model.run { it.detect(text, config.minConfidence) }
        } catch (e: MobileException.TooLong) {
            throw IllegalArgumentException("PII input exceeds 510 WordPiece tokens. Split the input before redacting.", e)
        }
        for (span in spans) {
            if (span.kind !in config.enabledTypes) continue
            entities.add(PIIEntity(
                span.kind, text.substring(span.startIndex, span.endIndex),
                span.startIndex, span.endIndex, span.confidence
            ))
        }
    }

    private fun performRedaction(text: String, entities: List<PIIEntity>): String {
        if (entities.isEmpty()) return text
        
        val sb = StringBuilder(text)
        
        // Process in reverse order to maintain indices
        entities.sortedByDescending { it.startIndex }.forEach { entity ->
            val replacement = if (config.preserveLength) {
                config.redactionChar.repeat(entity.text.length)
            } else {
                "[${entity.type.uppercase()}]"
            }
            sb.replace(entity.startIndex, entity.endIndex, replacement)
        }
        
        return sb.toString()
    }

    @Synchronized
    private fun updateStats(entities: List<PIIEntity>, processingTime: Double) {
        stats.totalScanned++
        stats.totalRedacted += entities.size
        stats.totalProcessingTimeMs += processingTime
        stats.processCount++
        
        entities.forEach { entity ->
            stats.byType[entity.type] = (stats.byType[entity.type] ?: 0) + 1
        }
    }
}
