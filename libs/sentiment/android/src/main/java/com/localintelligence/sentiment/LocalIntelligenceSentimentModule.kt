package com.localintelligence.sentiment

import com.facebook.react.bridge.*
import com.facebook.react.modules.core.DeviceEventManagerModule
import com.localintelligence.core.BertModel
import kotlinx.coroutines.*
import org.json.JSONArray
import org.json.JSONObject
import java.util.concurrent.ConcurrentHashMap

class LocalIntelligenceSentimentModule(reactContext: ReactApplicationContext) :
    ReactContextBaseJavaModule(reactContext) {

    companion object {
        const val NAME = "LocalIntelligenceSentiment"
        const val MODEL_ID = "distilbert-sst2"
        const val MAX_TEXT_LENGTH = 10000 // Characters
        const val MAX_BATCH_SIZE = 100
    }

    private val scope = CoroutineScope(Dispatchers.Default + SupervisorJob())
    private var isInitialized = false
    private var config = SentimentConfig()
    private var stats = SentimentStats()
    private val cache = ConcurrentHashMap<String, CachedResult>()
    private val model = BertModel(reactContext, MODEL_ID, scope)

    override fun invalidate() {
        scope.cancel()
        model.close()
        super.invalidate()
    }

    data class SentimentConfig(
        var minConfidence: Double = 0.5,
        var defaultLabel: String = "neutral",
        var enableCaching: Boolean = true,
        var maxCacheSize: Int = 100
    )

    data class CachedResult(
        val result: SentimentResult,
        val timestamp: Long
    )

    data class SentimentStats(
        var totalAnalyzed: Int = 0,
        var byLabel: MutableMap<String, Int> = mutableMapOf("positive" to 0, "negative" to 0, "neutral" to 0),
        var totalConfidence: Double = 0.0,
        var totalProcessingTimeMs: Double = 0.0
    )

    data class SentimentResult(
        val text: String,
        val label: String,
        val confidence: Double,
        val scores: Scores,
        val processingTimeMs: Double
    ) {
        data class Scores(
            val positive: Double,
            val negative: Double,
            val neutral: Double
        )
    }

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
    fun initialize(configJson: String, promise: Promise) {
        try {
            val configObj = JSONObject(configJson)
            model.configureThreads(configObj)
            
            if (configObj.has("minConfidence")) {
                config.minConfidence = configObj.getDouble("minConfidence")
            }
            if (configObj.has("defaultLabel")) {
                config.defaultLabel = configObj.getString("defaultLabel")
            }
            if (configObj.has("enableCaching")) {
                config.enableCaching = configObj.getBoolean("enableCaching")
            }
            if (configObj.has("maxCacheSize")) {
                config.maxCacheSize = configObj.getInt("maxCacheSize")
            }
            
            cache.clear()
            isInitialized = true
            promise.resolve(true)
        } catch (e: Exception) {
            promise.reject("INIT_ERROR", "Failed to initialize sentiment module", e)
        }
    }

    @ReactMethod
    fun analyze(text: String, promise: Promise) {
        if (!isInitialized) {
            promise.reject("NOT_INITIALIZED", "Sentiment module not initialized")
            return
        }
        
        // Input validation
        if (text.isBlank()) {
            promise.reject("INVALID_INPUT", "Text cannot be empty")
            return
        }
        
        if (text.length > MAX_TEXT_LENGTH) {
            promise.reject("INVALID_INPUT", "Text exceeds maximum length of $MAX_TEXT_LENGTH characters")
            return
        }

        scope.launch {
            try {
                // Check cache
                if (config.enableCaching && model.isReady) {
                    cache[text]?.let { cached ->
                        val result = cached.result
                        val json = resultToJson(result)
                        promise.resolve(json.toString())
                        return@launch
                    }
                }

                val startTime = System.currentTimeMillis()
                val result = analyzeSentiment(text, startTime)
                
                // Update stats
                synchronized(stats) {
                    stats.totalAnalyzed++
                    stats.byLabel[result.label] = (stats.byLabel[result.label] ?: 0) + 1
                    stats.totalConfidence += result.confidence
                    stats.totalProcessingTimeMs += result.processingTimeMs
                }
                
                // Cache result
                if (config.enableCaching && model.isReady) {
                    cacheResult(text, result)
                }
                
                // Emit event
                val params = Arguments.createMap().apply {
                    putString("result", resultToJson(result).toString())
                }
                sendEvent("onSentimentAnalysis", params)
                
                promise.resolve(resultToJson(result).toString())
            } catch (e: Exception) {
                promise.reject("ANALYZE_ERROR", "Failed to analyze sentiment", e)
            }
        }
    }

    @ReactMethod
    fun analyzeBatch(texts: ReadableArray, promise: Promise) {
        if (!isInitialized) {
            promise.reject("NOT_INITIALIZED", "Sentiment module not initialized")
            return
        }
        
        // Input validation
        if (texts.size() == 0) {
            promise.reject("INVALID_INPUT", "Batch cannot be empty")
            return
        }
        
        if (texts.size() > MAX_BATCH_SIZE) {
            promise.reject("INVALID_INPUT", "Batch exceeds maximum size of $MAX_BATCH_SIZE items")
            return
        }
        
        for (i in 0 until texts.size()) {
            val text = texts.getString(i) ?: ""
            if (text.isBlank()) {
                promise.reject("INVALID_INPUT", "Text at index $i cannot be empty")
                return
            }
            if (text.length > MAX_TEXT_LENGTH) {
                promise.reject("INVALID_INPUT", "Text at index $i exceeds maximum length of $MAX_TEXT_LENGTH characters")
                return
            }
        }

        scope.launch {
            try {
                val batchStartTime = System.currentTimeMillis()
                val results = mutableListOf<SentimentResult>()
                var totalConfidence = 0.0
                
                for (i in 0 until texts.size()) {
                    val text = texts.getString(i) ?: continue
                    val startTime = System.currentTimeMillis()
                    val result = analyzeSentiment(text, startTime)
                    results.add(result)
                    totalConfidence += result.confidence
                    
                    // Update stats
                    synchronized(stats) {
                        stats.totalAnalyzed++
                        stats.byLabel[result.label] = (stats.byLabel[result.label] ?: 0) + 1
                        stats.totalConfidence += result.confidence
                        stats.totalProcessingTimeMs += result.processingTimeMs
                    }
                }
                
                val totalTime = (System.currentTimeMillis() - batchStartTime).toDouble()
                val avgConfidence = if (results.isNotEmpty()) totalConfidence / results.size else 0.0
                
                val batchResult = JSONObject().apply {
                    put("results", JSONArray().apply {
                        results.forEach { put(resultToJson(it)) }
                    })
                    put("totalProcessingTimeMs", totalTime)
                    put("averageConfidence", avgConfidence)
                }
                
                promise.resolve(batchResult.toString())
            } catch (e: Exception) {
                promise.reject("BATCH_ERROR", "Failed to analyze batch", e)
            }
        }
    }

    @ReactMethod
    fun getStats(promise: Promise) {
        try {
            val avgConfidence = if (stats.totalAnalyzed > 0) {
                stats.totalConfidence / stats.totalAnalyzed
            } else 0.0
            
            val avgTime = if (stats.totalAnalyzed > 0) {
                stats.totalProcessingTimeMs / stats.totalAnalyzed
            } else 0.0
            
            val result = JSONObject().apply {
                put("totalAnalyzed", stats.totalAnalyzed)
                put("byLabel", JSONObject(stats.byLabel.toMap()))
                put("averageConfidence", avgConfidence)
                put("averageProcessingTimeMs", avgTime)
            }
            
            promise.resolve(result.toString())
        } catch (e: Exception) {
            promise.reject("STATS_ERROR", "Failed to get stats", e)
        }
    }

    @ReactMethod
    fun resetStats(promise: Promise) {
        stats = SentimentStats()
        promise.resolve(true)
    }

    @ReactMethod
    fun clearCache(promise: Promise) {
        cache.clear()
        promise.resolve(true)
    }

    private fun analyzeSentiment(text: String, startTime: Long): SentimentResult {
        val scores = model.run { it.sentiment(text, config.minConfidence) }
        return SentimentResult(
            text = text,
            label = if (scores.label == "neutral") config.defaultLabel else scores.label,
            confidence = scores.confidence,
            scores = SentimentResult.Scores(scores.positive, scores.negative, 0.0),
            processingTimeMs = (System.currentTimeMillis() - startTime).toDouble()
        )
    }

    private fun resultToJson(result: SentimentResult): JSONObject {
        return JSONObject().apply {
            put("text", result.text)
            put("label", result.label)
            put("confidence", result.confidence)
            put("scores", JSONObject().apply {
                put("positive", result.scores.positive)
                put("negative", result.scores.negative)
                put("neutral", result.scores.neutral)
            })
            put("processingTimeMs", result.processingTimeMs)
        }
    }

    @ReactMethod
    fun notifyModelDownloaded(modelId: String, path: String) {
        if (modelId != MODEL_ID) return
        cache.clear()
        model.load(path) {
            cache.clear()
            sendEvent("onModelReady", Arguments.createMap().apply { putString("modelId", MODEL_ID) })
        }
    }

    @ReactMethod
    fun unloadModel(promise: Promise) {
        scope.launch {
            val released = model.unload()
            cache.clear()
            promise.resolve(released)
        }
    }

    @ReactMethod
    fun getModelStatus(promise: Promise) {
        promise.resolve(model.status())
    }

    @Synchronized
    private fun cacheResult(text: String, result: SentimentResult) {
        if (config.maxCacheSize <= 0) return
        // Evict oldest entries if cache is full
        if (cache.size >= config.maxCacheSize) {
            val sortedEntries = cache.entries.sortedBy { it.value.timestamp }
            val toRemove = sortedEntries.take(cache.size - config.maxCacheSize + 1)
            toRemove.forEach { cache.remove(it.key) }
        }
        
        cache[text] = CachedResult(result, System.currentTimeMillis())
    }
}
