package com.localintelligence.semanticsearch

import android.content.ComponentCallbacks2
import android.content.res.Configuration
import com.facebook.react.bridge.*
import com.facebook.react.modules.core.DeviceEventManagerModule
import uniffi.local_intelligence_mobile.MobileTokenizer
import kotlinx.coroutines.*
import org.json.JSONArray
import org.json.JSONObject
import org.tensorflow.lite.Interpreter
import org.tensorflow.lite.gpu.GpuDelegate
import java.io.File
import java.io.FileInputStream
import java.nio.MappedByteBuffer
import java.nio.channels.FileChannel
import kotlin.math.sqrt

class LocalIntelligenceSemanticSearchModule(reactContext: ReactApplicationContext) :
    ReactContextBaseJavaModule(reactContext), ComponentCallbacks2 {

    companion object {
        const val NAME = "LocalIntelligenceSemanticSearch"
        const val DEFAULT_EMBEDDING_DIMENSIONS = 384
        const val MEMORY_PRESSURE_IDLE_THRESHOLD_MS = 30_000L
    }

    // TFLite GPU delegates must be created, used and closed on the same thread.
    private val worker = java.util.concurrent.Executors.newSingleThreadExecutor().asCoroutineDispatcher()
    private val scope = CoroutineScope(worker + SupervisorJob())
    private var isInitialized = false
    @Volatile private var isModelReady = false
    private var config = SemanticSearchConfig()
    private var stats = EmbeddingStats()
    @Volatile private var interpreter: Interpreter? = null
    private var gpuDelegate: GpuDelegate? = null
    @Volatile private var tokenizer: MobileTokenizer? = null
    private val modelLock = Any()
    @Volatile private var lastAccessTimeMs: Long = System.currentTimeMillis()

    init {
        reactContext.registerComponentCallbacks(this)
    }

    override fun invalidate() {
        reactApplicationContext.unregisterComponentCallbacks(this)
        scope.launch {
            unloadModelInternal()
            scope.cancel()
            worker.close()
        }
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
                // Critical memory pressure - unload immediately
                scope.launch { unloadModelInternal() }
            }
            level >= ComponentCallbacks2.TRIM_MEMORY_MODERATE && timeSinceLastAccess > MEMORY_PRESSURE_IDLE_THRESHOLD_MS -> {
                // Moderate pressure and model idle - unload
                scope.launch { unloadModelInternal() }
            }
            level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND && timeSinceLastAccess > MEMORY_PRESSURE_IDLE_THRESHOLD_MS * 2 -> {
                // Background and model very idle - unload
                scope.launch { unloadModelInternal() }
            }
        }
    }

    private fun unloadModelInternal() {
        synchronized(modelLock) {
            interpreter?.close()
            interpreter = null
            gpuDelegate?.close()
            gpuDelegate = null
            tokenizer?.close()
            tokenizer = null
            isModelReady = false
        }
    }

    data class SemanticSearchConfig(
        var databasePath: String = "",
        var tableName: String = "semantic_index",
        var embeddingDimensions: Int = DEFAULT_EMBEDDING_DIMENSIONS,
        var modelId: String = "minilm-l6-v2"
    )

    data class EmbeddingStats(
        var totalGenerated: Int = 0,
        var totalProcessingTimeMs: Double = 0.0,
        var processCount: Int = 0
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
    fun loadModelAtPath(modelId: String, path: String, promise: Promise) {
        scope.launch {
            try {
                require(modelId == config.modelId)
                val model = File(path)
                loadModel(model, File(model.parent, "$modelId.vocab.txt"))
                promise.resolve(true)
            } catch (e: LinkageError) {
                unloadModelInternal()
                promise.reject("PRELOAD_ERROR", e.message, e)
            } catch (e: Exception) {
                promise.reject("PRELOAD_ERROR", e.message, e)
            }
        }
    }

    @ReactMethod
    fun initialize(configJson: String, promise: Promise) {
        try {
            val configObj = JSONObject(configJson)
            
            if (configObj.has("databasePath")) {
                config.databasePath = configObj.getString("databasePath")
            }
            if (configObj.has("tableName")) {
                config.tableName = configObj.getString("tableName")
            }
            if (configObj.has("embeddingDimensions")) {
                config.embeddingDimensions = configObj.getInt("embeddingDimensions")
            }
            if (configObj.has("modelId")) {
                config.modelId = configObj.getString("modelId")
            }
            

            
            isInitialized = true
            promise.resolve(true)
        } catch (e: Exception) {
            promise.reject("INIT_ERROR", "Failed to initialize semantic search", e)
        }
    }

    @ReactMethod
    fun generateEmbedding(text: String, promise: Promise) {
        if (!isInitialized) {
            promise.reject("NOT_INITIALIZED", "Semantic search not initialized")
            return
        }

        scope.launch {
            try {
                val startTime = System.currentTimeMillis()
                val embedding = generateEmbeddingInternal(text)
                val processingTime = (System.currentTimeMillis() - startTime).toDouble()
                
                updateStats(processingTime)
                
                val result = JSONObject().apply {
                    put("text", text)
                    put("embedding", JSONArray(embedding.toList()))
                    put("processingTimeMs", processingTime)
                }
                
                promise.resolve(result.toString())
            } catch (e: Exception) {
                promise.reject("EMBEDDING_ERROR", "Failed to generate embedding", e)
            }
        }
    }

    @ReactMethod
    fun generateEmbeddingBatch(texts: ReadableArray, promise: Promise) {
        if (!isInitialized) {
            promise.reject("NOT_INITIALIZED", "Semantic search not initialized")
            return
        }

        scope.launch {
            try {
                val startTime = System.currentTimeMillis()
                val embeddings = JSONArray()
                
                for (i in 0 until texts.size()) {
                    val text = texts.getString(i) ?: continue
                    val textStartTime = System.currentTimeMillis()
                    val embedding = generateEmbeddingInternal(text)
                    val textProcessingTime = (System.currentTimeMillis() - textStartTime).toDouble()
                    
                    embeddings.put(JSONObject().apply {
                        put("text", text)
                        put("embedding", JSONArray(embedding.toList()))
                        put("processingTimeMs", textProcessingTime)
                    })
                }
                
                val totalProcessingTime = (System.currentTimeMillis() - startTime).toDouble()
                updateStats(totalProcessingTime, texts.size())
                
                val result = JSONObject().apply {
                    put("embeddings", embeddings)
                    put("totalProcessingTimeMs", totalProcessingTime)
                }
                
                promise.resolve(result.toString())
            } catch (e: Exception) {
                promise.reject("BATCH_ERROR", "Failed to generate batch embeddings", e)
            }
        }
    }

    @ReactMethod
    fun getModelStatus(promise: Promise) {
        try {
            val status = when {
                isModelReady -> "ready"
                else -> "not_downloaded"
            }
            
            val result = JSONObject().apply {
                put("status", status)
            }
            
            promise.resolve(result.toString())
        } catch (e: Exception) {
            promise.reject("STATUS_ERROR", "Failed to get model status", e)
        }
    }

    @ReactMethod
    fun unloadModel(promise: Promise) {
        scope.launch {
            unloadModelInternal()
            promise.resolve(true)
        }
    }

    // MARK: - Private Methods

    private fun generateEmbeddingInternal(text: String): DoubleArray {
        // Track last access time for memory pressure handling
        lastAccessTimeMs = System.currentTimeMillis()
        
        // Check if TFLite model is available
        if (isModelReady) {
            return generateWithTFLite(text)
        }
        
        // Error: Model not available - do not use fallback as it provides no semantic value
        throw IllegalStateException("Embedding model not ready. Call Core.downloadModel('${config.modelId}') first.")
    }

    private fun generateWithTFLite(text: String): DoubleArray {
        val interp: Interpreter
        val tok: MobileTokenizer
        
        synchronized(modelLock) {
            interp = interpreter ?: throw IllegalStateException("TFLite interpreter not initialized")
            tok = tokenizer ?: throw IllegalStateException("Tokenizer not initialized")
        }
        
        try {
            // Tokenize text using proper WordPiece tokenizer
            val maxLength = 256
            val tokenized = tok.encode(text, maxLength.toUInt(), true)
            
            // Prepare input tensors as proper 2D int arrays [batch_size, seq_length]
            val inputIds = arrayOf(tokenized.inputIds.toIntArray())
            val attentionMask = arrayOf(tokenized.attentionMask.toIntArray())
            
            // This export orders attention_mask before input_ids and has dynamic dimensions.
            val inputs = Array<Any>(interp.inputTensorCount) { index ->
                val tensor = interp.getInputTensor(index)
                val input = when {
                    tensor.name().contains("attention_mask") -> attentionMask
                    tensor.name().contains("input_ids") -> inputIds
                    tensor.name().contains("token_type_ids") -> arrayOf(IntArray(maxLength))
                    else -> error("Unknown MiniLM input: ${tensor.name()}")
                }
                if (!tensor.shape().contentEquals(intArrayOf(1, maxLength))) {
                    interp.resizeInput(index, intArrayOf(1, maxLength))
                }
                input
            }
            interp.allocateTensors()
            // Get output shape from interpreter
            val outputTensor = interp.getOutputTensor(0)
            val outputShape = outputTensor.shape()
            
            require(outputShape.last() == config.embeddingDimensions) { "Unexpected MiniLM dimensions" }
            // Output shape could be [1, seq_len, hidden_size] or [1, hidden_size]
            val output: Any = if (outputShape.size == 3) {
                Array(1) { Array(outputShape[1]) { FloatArray(outputShape[2]) } }
            } else {
                Array(1) { FloatArray(outputShape[1]) }
            }
            
            // Run inference
            interp.runForMultipleInputsOutputs(inputs, mapOf(0 to output))
            
            // Extract embeddings based on output shape
            val embedding = DoubleArray(config.embeddingDimensions)
            
            if (outputShape.size == 3) {
                // [1, seq_len, hidden_size] - need mean pooling
                @Suppress("UNCHECKED_CAST")
                val output3d = output as Array<Array<FloatArray>>
                val seqLen = tokenized.tokenCount.toInt().coerceAtMost(outputShape[1])
                
                for (dim in 0 until config.embeddingDimensions.coerceAtMost(outputShape[2])) {
                    var sum = 0.0
                    var count = 0
                    for (seq in 0 until seqLen) {
                        if (tokenized.attentionMask[seq] == 1) {
                            sum += output3d[0][seq][dim].toDouble()
                            count++
                        }
                    }
                    embedding[dim] = if (count > 0) sum / count else 0.0
                }
            } else {
                // [1, hidden_size] - already pooled
                @Suppress("UNCHECKED_CAST")
                val output2d = output as Array<FloatArray>
                for (dim in 0 until config.embeddingDimensions.coerceAtMost(outputShape[1])) {
                    embedding[dim] = output2d[0][dim].toDouble()
                }
            }
            
            // L2 normalize
            val magnitude = sqrt(embedding.sumOf { it * it })
            if (magnitude > 0) {
                for (i in embedding.indices) {
                    embedding[i] /= magnitude
                }
            }
            
            return embedding
        } catch (e: Exception) {
            // Re-throw error instead of using fallback - fallback provides no semantic value
            throw IllegalStateException("Failed to generate embedding: ${e.message}", e)
        }
    }

    private fun loadModel(modelFile: File, vocabFile: File) {
        synchronized(modelLock) {
            try {
                unloadModelInternal()
                // Load tokenizer first
                tokenizer = MobileTokenizer.load(vocabFile.absolutePath)
                
                // Try GPU delegate first
                try {
                    gpuDelegate = GpuDelegate()
                    val options = Interpreter.Options().addDelegate(gpuDelegate)
                    interpreter = Interpreter(loadModelFile(modelFile), options)
                } catch (e: Exception) {
                    // Fallback to CPU
                    gpuDelegate?.close()
                    gpuDelegate = null
                    interpreter = Interpreter(loadModelFile(modelFile))
                }
                
                isModelReady = true
            } catch (e: Exception) {
                unloadModelInternal()
                throw e
            }
        }
    }

    private fun loadModelFile(file: File): MappedByteBuffer {
        FileInputStream(file).use { fileInputStream ->
            val fileChannel = fileInputStream.channel
            return fileChannel.map(FileChannel.MapMode.READ_ONLY, 0, fileChannel.size())
        }
    }
    
    private fun updateStats(processingTime: Double, count: Int = 1) {
        stats.totalGenerated += count
        stats.totalProcessingTimeMs += processingTime
        stats.processCount++
    }
}
