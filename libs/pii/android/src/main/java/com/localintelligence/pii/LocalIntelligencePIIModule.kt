package com.localintelligence.pii

import ai.onnxruntime.OnnxTensor
import ai.onnxruntime.OrtEnvironment
import ai.onnxruntime.OrtSession
import android.content.ComponentCallbacks2
import android.content.res.Configuration
import com.facebook.react.bridge.*
import com.facebook.react.modules.core.DeviceEventManagerModule
import com.localintelligence.core.WordPieceTokenizer
import kotlinx.coroutines.*
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.nio.LongBuffer
import java.util.regex.Pattern

class LocalIntelligencePIIModule(reactContext: ReactApplicationContext) :
    ReactContextBaseJavaModule(reactContext), ComponentCallbacks2 {

    companion object {
        const val NAME = "LocalIntelligencePII"
        const val MEMORY_PRESSURE_IDLE_THRESHOLD_MS = 30_000L

        // PII Labels from gravitee-io/bert-small-pii-detection model
        val PII_LABELS = listOf(
            "O",  // Outside (not PII)
            "AGE",
            "COORDINATE",
            "CREDIT_CARD",
            "DATE_TIME",
            "EMAIL_ADDRESS",
            "FINANCIAL",
            "IBAN_CODE",
            "IMEI",
            "IP_ADDRESS",
            "LOCATION",
            "MAC_ADDRESS",
            "NRP",
            "ORGANIZATION",
            "PASSWORD",
            "PERSON",
            "PHONE_NUMBER",
            "TITLE",
            "URL",
            "US_BANK_NUMBER",
            "US_DRIVER_LICENSE",
            "US_ITIN",
            "US_LICENSE_PLATE",
            "US_PASSPORT",
            "US_SSN"
        )

        fun labelToType(label: String): String = label.lowercase()
    }

    private val scope = CoroutineScope(Dispatchers.Default + SupervisorJob())
    private var isInitialized = false
    @Volatile private var isModelReady = false
    @Volatile private var loadError: String? = null
    @Volatile private var isModelDownloading = false
    private var config = PIIConfig()
    private val customPatterns = java.util.concurrent.ConcurrentHashMap<String, CustomPattern>()
    private var stats = PIIStats()
    
    // ONNX Runtime for BERT PII model
    @Volatile private var ortEnvironment: OrtEnvironment? = null
    @Volatile private var ortSession: OrtSession? = null
    @Volatile private var tokenizer: WordPieceTokenizer? = null
    private val modelLock = Any()
    @Volatile private var lastAccessTimeMs: Long = System.currentTimeMillis()

    init {
        reactApplicationContext.registerComponentCallbacks(this)
    }

    override fun invalidate() {
        reactApplicationContext.unregisterComponentCallbacks(this)
        scope.cancel()
        unloadModelInternal()
        super.invalidate()
    }

    override fun onConfigurationChanged(newConfig: Configuration) {}

    override fun onLowMemory() {
        handleMemoryPressure(ComponentCallbacks2.TRIM_MEMORY_COMPLETE)
    }

    override fun onTrimMemory(level: Int) {
        handleMemoryPressure(level)
    }

    private fun handleMemoryPressure(level: Int) {
        val timeSinceLastAccess = System.currentTimeMillis() - lastAccessTimeMs
        
        when {
            level >= ComponentCallbacks2.TRIM_MEMORY_COMPLETE -> {
                unloadModelInternal()
            }
            level >= ComponentCallbacks2.TRIM_MEMORY_MODERATE && timeSinceLastAccess > MEMORY_PRESSURE_IDLE_THRESHOLD_MS -> {
                unloadModelInternal()
            }
            level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND && timeSinceLastAccess > MEMORY_PRESSURE_IDLE_THRESHOLD_MS * 2 -> {
                unloadModelInternal()
            }
        }
    }

    private fun unloadModelInternal() {
        synchronized(modelLock) {
            ortSession?.close()
            ortSession = null
            tokenizer = null
            isModelReady = false
        }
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

    data class RedactionResult(
        val originalText: String,
        val redactedText: String,
        val entities: List<PIIEntity>,
        val processingTimeMs: Double
    )

    override fun getName(): String = NAME

    private fun sendEvent(eventName: String, params: WritableMap) {
        reactApplicationContext
            .getJSModule(DeviceEventManagerModule.RCTDeviceEventEmitter::class.java)
            .emit(eventName, params)
    }

    private var modelDownloadSubscription: Any? = null
    
    @ReactMethod
    fun addListener(eventName: String) {
        // Subscribe to model download events from core module
        if (eventName == "onPIIRedaction" && modelDownloadSubscription == null) {
            // Will be handled via JS bridge
        }
    }

    @ReactMethod
    fun removeListeners(count: Int) {}
    
    @ReactMethod
    fun notifyModelDownloaded(modelId: String, path: String) {
        // Called from JS when core module emits LocalIntelligenceModelDownloaded
        if (modelId == "bert-small-pii") {
            val modelFile = File(path)
            val vocabFile = File(modelFile.parent, "bert-small-pii.vocab.txt")
            isModelReady = false
            isModelDownloading = true
            loadError = null
            scope.launch { loadOnnxModel(modelFile, vocabFile) }
        }
    }

    @ReactMethod
    fun initialize(configJson: String, promise: Promise) {
        try {
            val configObj = JSONObject(configJson)
            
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
        
        if (needsModel() && !isModelReady) {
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

        if (needsModel() && !isModelReady) {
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

        if (needsModel() && !isModelReady) {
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
    fun getModelStatus(promise: Promise) {
        try {
            val status = when {
                isModelReady -> "ready"
                isModelDownloading -> "downloading"
                else -> "not_ready"
            }
            
            val result = JSONObject().apply {
                put("status", status)
                put("modelId", "bert-small-pii")
                put("isModelReady", isModelReady)
                put("isModelLoading", isModelDownloading)
                put("error", loadError)
            }
            
            promise.resolve(result.toString())
        } catch (e: Exception) {
            promise.reject("STATUS_ERROR", "Failed to get model status", e)
        }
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

    private fun detectWithBERT(text: String, entities: MutableList<PIIEntity>) = synchronized(modelLock) {
        val session = checkNotNull(ortSession)
        val env = checkNotNull(ortEnvironment)
        val tok = checkNotNull(tokenizer)
        lastAccessTimeMs = System.currentTimeMillis()
        val maxLength = 512
        val tokens = tok.tokenize(text, maxLength + 1)
        require(tokens.tokenCount <= maxLength) {
            "PII input exceeds 510 WordPiece tokens. Split the input before redacting."
        }
        fun tensor(values: IntArray) = OnnxTensor.createTensor(
            env, LongBuffer.wrap(LongArray(maxLength) { values[it].toLong() }), longArrayOf(1, maxLength.toLong())
        )
        tensor(tokens.inputIds).use { ids ->
            tensor(tokens.attentionMask).use { mask ->
                session.run(mapOf("input_ids" to ids, "attention_mask" to mask)).use { result ->
                    @Suppress("UNCHECKED_CAST")
                    val rows = (result[0].value as Array<Array<FloatArray>>)[0]
                    var previousToken = -2
                    for (i in 0 until tokens.tokenCount) {
                        val start = tokens.tokenToCharStart[i]
                        val end = tokens.tokenToCharEnd[i]
                        if (start < 0) continue
                        val row = rows[i]
                        val bio = row.size == 2 * PII_LABELS.size - 1
                        require(bio || row.size == PII_LABELS.size) { "Unexpected PII output width" }
                        val id = row.indices.maxBy { row[it] }
                        if (id == 0) continue
                        val type = PII_LABELS[if (bio) (id + 1) / 2 else id].lowercase()
                        if (type !in config.enabledTypes) continue
                        var score = 1.0 / row.sumOf { kotlin.math.exp((it - row[id]).toDouble()) }
                        require(score.isFinite())
                        if (score < config.minConfidence) continue
                        var first = start
                        val last = entities.lastOrNull()
                        if (previousToken + 1 == i && last?.type == type &&
                            (!bio || id % 2 == 0 || last.startIndex == start)) {
                            first = last.startIndex
                            score = minOf(score, last.confidence)
                            entities.removeAt(entities.lastIndex)
                        }
                        entities.add(PIIEntity(type, text.substring(first, end), first, end, score))
                        previousToken = i
                    }
                }
            }
        }
    }

    private fun loadOnnxModel(modelFile: File, vocabFile: File) {
        synchronized(modelLock) {
            try {
                // Load tokenizer first
                tokenizer = WordPieceTokenizer(vocabFile)
                
                // Then load ONNX model
                ortEnvironment = OrtEnvironment.getEnvironment()
                ortSession?.close()
                ortSession = ortEnvironment?.createSession(modelFile.absolutePath)
                
                isModelReady = true
                isModelDownloading = false
            } catch (e: Exception) {
                loadError = e.message ?: "PII model could not be loaded"
                android.util.Log.e("PII", "Error loading model: ${e.message}", e)
                tokenizer = null
                ortSession = null
                isModelReady = false
                isModelDownloading = false
            }
        }
    }
    
    fun onModelDownloaded(modelId: String, path: String) {
        if (modelId == "bert-small-pii") {
            val modelFile = File(path)
            val vocabFile = File(modelFile.parent, "bert-small-pii.vocab.txt")
            if (modelFile.exists() && vocabFile.exists()) {
                loadOnnxModel(modelFile, vocabFile)
            } else {
                android.util.Log.e("PII", "Missing required files for model loading")
            }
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
