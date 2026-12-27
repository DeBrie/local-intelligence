package com.localintelligence.core

import android.app.ActivityManager
import android.content.Context
import android.os.Build
import com.facebook.react.bridge.*
import com.facebook.react.module.annotations.ReactModule
import com.facebook.react.modules.core.DeviceEventManagerModule
import kotlinx.coroutines.*
import org.json.JSONObject
import uniffi.local_intelligence_mobile.MobileDeltaListener
import uniffi.local_intelligence_mobile.executeLocal as executeRust
import uniffi.local_intelligence_mobile.MobileRetrieval
import uniffi.local_intelligence_mobile.MobileException
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

@ReactModule(name = LocalIntelligenceCoreModule.NAME)
class LocalIntelligenceCoreModule(reactContext: ReactApplicationContext) : ReactContextBaseJavaModule(reactContext) {

    companion object {
        const val NAME = "LocalIntelligenceCore"
    }

    private var config: CoreConfig? = null
    private val activeDownloads = java.util.concurrent.ConcurrentHashMap<String, Job>()
    private val progress = java.util.concurrent.ConcurrentHashMap<String, Double>()
    private val cacheLock = Any()
    private val kokoroModels = setOf("kokoro-82m-v1-int8", "kokoro-82m-v1-uint8")
    private val kokoroFiles = listOf(
        "tokenizer.json", "af_heart.bin", "af_bella.bin", "am_michael.bin", "am_fenrir.bin",
        "LICENSE.txt", "NOTICE.txt"
    )
    // Rust resolves these files relative to the directory passed as modelPath.
    private val directoryModels = mapOf(
        "smollm2-135m-instruct-int8" to listOf("model_quantized.onnx", "tokenizer.json"),
        "mobilenet-v2-12" to listOf("mobilenet.onnx", "imagenet.txt"),
        "yolox" to listOf("yolox.onnx", "coco.txt"),
        "pp-ocrv4" to listOf("det.onnx", "rec.onnx"),
        "wav2vec2-base-960h-int8" to listOf("model_quantized.onnx", "vocab.json"),
        "opus-mt-en-es-int8" to listOf(
            "encoder_model_quantized.onnx", "decoder_model_quantized.onnx",
            "config.json", "source.spm", "target.spm", "vocab.json"
        )
    ).mapValues { it.value + listOf("LICENSE.txt", "NOTICE.txt") }
    private val tokenizerModels = setOf("bert-small-pii", "distilbert-sst2", "minilm-l6-v2")
    private val lifetime = SupervisorJob()
    private val scope = CoroutineScope(Dispatchers.IO + lifetime)
    private val retrieval = lazy { MobileRetrieval() }
    // Keep a close request behind earlier writes submitted by the JS bridge.
    @OptIn(ExperimentalCoroutinesApi::class)
    private val retrievalDispatcher = Dispatchers.IO.limitedParallelism(1)
    private val databaseDirectory by lazy {
        // Resolve relative names beside existing op-sqlite databases.
        val directory = requireNotNull(reactApplicationContext.getDatabasePath("defaultDatabase").parentFile)
        check(directory.isDirectory || directory.mkdirs()) { "Cannot create database directory" }
        directory.absolutePath
    }
    @Volatile private var listenerCount = 0

    init {
        // Close only after all in-flight native calls have returned.
        lifetime.invokeOnCompletion {
            if (retrieval.isInitialized()) retrieval.value.close()
        }
    }

    override fun getName(): String = NAME

    private val streams = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()

    @ReactMethod
    fun cancelLocal(streamId: String) {
        streams.remove(streamId)
    }

    @ReactMethod
    fun executeLocal(request: String, streamId: String, promise: Promise) {
        val listener = if (streamId.isEmpty()) null else object : MobileDeltaListener {
            override fun onDelta(delta: String): Boolean {
                if (!lifetime.isActive || !streams.contains(streamId)) return false
                val event = Arguments.createMap().apply {
                    putString("id", streamId)
                    putString("delta", delta)
                }
                reactApplicationContext.getJSModule(DeviceEventManagerModule.RCTDeviceEventEmitter::class.java)
                    .emit("LocalIntelligenceDelta", event)
                return true
            }
        }
        if (listener != null) streams.add(streamId)
        scope.launch {
            try {
                promise.resolve(executeRust(request, listener))
            } catch (e: MobileException.Failure) {
                promise.reject("LOCAL_ERROR", e.detail, e)
            } catch (e: LinkageError) {
                promise.reject("LOCAL_ERROR", e.message, e)
            } catch (e: Exception) {
                promise.reject("LOCAL_ERROR", e.message, e)
            } finally {
                streams.remove(streamId)
            }
        }
    }

    @ReactMethod
    fun executeRetrieval(request: String, promise: Promise) {
        scope.launch(retrievalDispatcher) {
            try {
                promise.resolve(retrieval.value.executeRetrieval(request, databaseDirectory))
            } catch (e: MobileException.Failure) {
                promise.reject("RETRIEVAL_ERROR", e.detail, e)
            } catch (e: LinkageError) {
                promise.reject("RETRIEVAL_ERROR", e.message, e)
            } catch (e: Exception) {
                promise.reject("RETRIEVAL_ERROR", e.message, e)
            }
        }
    }

    @ReactMethod
    fun initialize(configJson: String, promise: Promise) {
        try {
            val json = JSONObject(configJson)
            config = CoreConfig(
                modelCacheDir = json.optString("modelCacheDir").takeIf { it.isNotBlank() },
                cdnBaseUrl = json.optString("cdnBaseUrl", "https://cdn.localintelligence.dev/models"),
                maxConcurrentDownloads = json.optInt("maxConcurrentDownloads", 2),
                enableLogging = json.optBoolean("enableLogging", false)
            )
            
            setupCacheDirectory()
            promise.resolve(true)
        } catch (e: Exception) {
            promise.reject("INIT_ERROR", "Failed to initialize: ${e.message}", e)
        }
    }

    @ReactMethod
    fun getDeviceCapabilities(promise: Promise) {
        try {
            val capabilities = JSONObject().apply {
                put("platform", "android")
                put("osVersion", Build.VERSION.RELEASE)
                put("hasNPU", checkNNAPIAvailability())
                put("hasGPU", checkGPUAvailability())
                put("ramGB", getDeviceRAM())
                put("supportsFoundationModels", false)
                put("supportedDelegates", getSupportedDelegates())
            }
            promise.resolve(capabilities.toString())
        } catch (e: Exception) {
            promise.reject("ENCODE_ERROR", "Failed to encode capabilities", e)
        }
    }

    @ReactMethod
    fun getModelStatus(modelId: String, promise: Promise) {
        try {
            val status = synchronized(cacheLock) {
                val path = if (activeDownloads.containsKey(modelId)) null else getModelPath(modelId)
                when {
                    activeDownloads.containsKey(modelId) -> ModelStatus("downloading", progress[modelId] ?: 0.0, null, null, null)
                    path != null -> {
                        val file = File(path)
                        val size = directoryModels[modelId]?.sumOf { File(file, it).length() } ?: run {
                            val extras = if (modelId in kokoroModels) kokoroFiles else listOf("model.onnx.data")
                            file.length() + extras.sumOf { File(file.parentFile, it).length() }
                        }
                        ModelStatus("ready", null, size, path, null)
                    }
                    else -> ModelStatus("not_downloaded", null, null, null, null)
                }
            }
            promise.resolve(status.toJson().toString())
        } catch (e: Exception) {
            promise.reject("ENCODE_ERROR", "Failed to encode status", e)
        }
    }

    @ReactMethod
    fun downloadModel(modelId: String, promise: Promise) {
        val cfg = config
        if (cfg == null) {
            promise.reject("NOT_INITIALIZED", "Core not initialized", null)
            return
        }

        if (!modelId.matches(Regex("[a-zA-Z0-9_-][a-zA-Z0-9_.-]*"))) {
            promise.reject("INVALID_INPUT", "Invalid model identifier")
            return
        }
        // Register before launching, including metadata and vocabulary requests.
        val job = Job(scope.coroutineContext[Job])
        if (activeDownloads.putIfAbsent(modelId, job) != null) {
            job.complete()
            promise.reject("BUSY", "Download already active")
            return
        }
        scope.launch(job, start = CoroutineStart.UNDISPATCHED) {
            var staging: File? = null
            try {
                yield()
                ensureActive()
                val root = File(requireNotNull(getCacheDirectory()))
                val dir = File(root, ".$modelId-${java.util.UUID.randomUUID()}.partial")
                check(dir.mkdirs()) { "Could not create download directory" }
                staging = dir
                val base = "${cfg.cdnBaseUrl.trimEnd('/')}/$modelId/latest"
                val metadataFile = File(dir, "$modelId.metadata.json")
                fetch("$base/metadata.json", metadataFile)
                val metadata = JSONObject(metadataFile.readText())
                val kokoro = modelId in kokoroModels
                val format = metadata.optString("format", if (kokoro) "onnx" else "tflite")
                val model = File(dir, "$modelId.$format")
                if (kokoro || modelId in directoryModels) {
                    val assets = packageManifest(modelId, metadata)
                    val total = assets.sumOf { it.size }
                    var completed = 0L
                    for (asset in assets) {
                        ensureActive()
                        val file = if (asset.name == "model.onnx") model else File(dir, asset.name)
                        fetch("$base/${asset.name}", file, modelId, offset = completed, packageSize = total)
                        check(file.length() == asset.size && calculateSHA256(file).equals(asset.sha, true)) {
                            "Size or checksum verification failed for ${asset.name}"
                        }
                        completed += asset.size
                    }
                } else {
                    val filename = when (format) {
                        "onnx" -> "model.onnx"
                        "tflite" -> "android.tflite"
                        else -> error("Unsupported model format: $format")
                    }
                    fetch("$base/$filename", model, modelId)
                    val size = metadata.optLong("size_bytes", 0)
                    check(model.length() >= 1024 && (size == 0L || model.length() == size)) {
                        "Invalid $filename size: ${model.length()} (expected $size)"
                    }
                    val sha = metadata.optString("sha256").ifEmpty {
                        if (metadata.optString("checksum_algorithm") == "sha256") metadata.optString("checksum") else ""
                    }
                    check(sha.isEmpty() || calculateSHA256(model).equals(sha, true)) { "Checksum verification failed" }
                    // The exported ONNX graph references this exact sibling name.
                    if (format == "onnx" && usesExternalWeights(model)) {
                        fetch("$base/model.onnx.data", File(dir, "model.onnx.data"), modelId)
                    }
                    fetch("$base/vocab.txt", File(dir, "$modelId.vocab.txt"), optional = modelId !in tokenizerModels)
                }
                // Check the staged bytes against the SDK's pinned catalog before promotion.
                if (cfg.cdnBaseUrl.trimEnd('/') == "https://cdn.localintelligence.dev/models" &&
                    (modelId in tokenizerModels || modelId in directoryModels || kokoro)) {
                    executeRust(JSONObject().put("op", "model.verifyCache").put("modelId", modelId)
                        .put("modelRoot", dir.absolutePath).toString(), null)
                    ensureActive()
                }
                val dest = File(root, "$modelId.model")
                synchronized(cacheLock) {
                    ensureActive()
                    val backup = File(root, "$modelId.previous")
                    for (candidate in listOf(dest, backup)) {
                        check(!candidate.exists() || File(candidate, "$modelId.metadata.json").isFile) {
                            "Refusing to overwrite an unrelated cache entry"
                        }
                    }
                    if (backup.exists()) check(backup.deleteRecursively())
                    if (dest.exists()) check(dest.renameTo(backup))
                    if (!dir.renameTo(dest)) {
                        backup.renameTo(dest)
                        error("Failed to install model")
                    }
                    backup.deleteRecursively()
                    deleteLegacy(root, modelId)
                    activeDownloads.remove(modelId, job)
                }
                val path = if (modelId in directoryModels) dest.absolutePath else File(dest, model.name).absolutePath
                if (listenerCount > 0) {
                    val params = Arguments.createMap().apply {
                        putString("modelId", modelId)
                        putString("path", path)
                        putString("format", format)
                    }
                    reactApplicationContext.getJSModule(DeviceEventManagerModule.RCTDeviceEventEmitter::class.java)
                        .emit("LocalIntelligenceModelDownloaded", params)
                }
                promise.resolve(JSONObject().put("path", path).put("format", format).toString())
            } catch (e: Exception) {
                activeDownloads.remove(modelId, job)
                promise.reject("DOWNLOAD_ERROR", if (isActive) e.message else "Download cancelled", e)
            } finally {
                staging?.deleteRecursively()
                progress.remove(modelId)
                job.complete()
            }
        }
    }

    private data class ModelAsset(val name: String, val size: Long, val sha: String)

    // Use fixed filenames only. A manifest cannot redirect writes outside staging.
    private fun packageManifest(modelId: String, metadata: JSONObject): List<ModelAsset> {
        val files = metadata.getJSONObject("files")
        val names = if (modelId in kokoroModels) {
            check(metadata.optString("format", "onnx") == "onnx") { "Kokoro requires ONNX" }
            listOf("model.onnx") + kokoroFiles
        } else {
            val required = directoryModels.getValue(modelId)
            val ids = listOf("id", "model_id").filter { metadata.has(it) }
            check(ids.isNotEmpty() && ids.all { metadata.get(it) == modelId } &&
                metadata.optString("format") == "onnx" && metadata.optString("license") == "Apache-2.0" &&
                files.length() == required.size && required.all { files.has(it) }) {
                "Invalid package manifest for $modelId"
            }
            required
        }
        return names.map { name ->
            // Kokoro declares its graph checksum at the top level.
            val graph = name == "model.onnx"
            val entry = if (graph) metadata else files.getJSONObject(name)
            val sha = entry.getString("sha256")
            val size = entry.getLong("size_bytes")
            check(size in (if (name.endsWith(".onnx")) 1024L else 1L)..0xffffffffL &&
                sha.matches(Regex("[0-9a-fA-F]{64}"))) {
                "Missing or invalid size or SHA-256 for $name"
            }
            if (graph && files.has(name)) {
                val copy = files.getJSONObject(name)
                check(copy.getLong("size_bytes") == size && copy.getString("sha256").equals(sha, true)) {
                    "Conflicting graph metadata"
                }
            }
            ModelAsset(name, size, sha)
        }
    }

    private suspend fun fetch(url: String, dest: File, id: String? = null, optional: Boolean = false,
                              offset: Long = 0, packageSize: Long? = null) {
        val connection = URL(url).openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = 15000
            connection.readTimeout = 30000
            val code = connection.responseCode
            if (optional && code == 404) return
            check(code == 200) { "HTTP $code downloading ${url.substringAfterLast('/')}" }
            val total = connection.contentLengthLong
            var received = 0L
            val buffer = ByteArray(65536)
            connection.inputStream.use { input ->
                dest.outputStream().use { output ->
                    while (true) {
                        currentCoroutineContext().ensureActive()
                        val count = input.read(buffer)
                        if (count < 0) break
                        output.write(buffer, 0, count)
                        received += count
                        val expected = packageSize ?: total
                        if (id != null && expected > 0) {
                            val fraction = (offset + received).toDouble() / expected
                            progress[id] = fraction
                            if (listenerCount > 0) sendDownloadProgress(id, offset + received, expected, fraction)
                        }
                    }
                }
            }
            check(received > 0 && (total <= 0 || total == received)) { "Incomplete ${dest.name}" }
        } finally {
            connection.disconnect()
        }
    }

    private fun usesExternalWeights(file: File): Boolean {
        val marker = "model.onnx.data".toByteArray()
        file.inputStream().buffered().use { stream ->
            var matched = 0
            while (true) {
                val byte = stream.read()
                if (byte < 0) return false
                matched = when (byte) {
                    marker[matched].toInt() -> matched + 1
                    marker[0].toInt() -> 1
                    else -> 0
                }
                if (matched == marker.size) return true
            }
        }
    }

    @ReactMethod
    fun cancelDownload(modelId: String, promise: Promise) {
        synchronized(cacheLock) {
            val job = activeDownloads[modelId]
            job?.cancel()
            promise.resolve(job != null)
        }
    }

    private fun deleteLegacy(root: File, id: String): Boolean {
        var deleted = false
        for (ext in listOf("onnx", "tflite", "metadata.json", "vocab.txt")) {
            val file = File(root, "$id.$ext")
            if (file.isFile) {
                check(file.delete())
                deleted = true
            }
        }
        return deleted
    }

    @ReactMethod
    fun deleteModel(modelId: String, promise: Promise) {
        try {
            require(modelId.matches(Regex("[a-zA-Z0-9_-][a-zA-Z0-9_.-]*")))
            synchronized(cacheLock) {
                activeDownloads[modelId]?.cancel()
                val root = File(requireNotNull(getCacheDirectory()))
                var deleted = deleteLegacy(root, modelId)
                for (suffix in listOf("model", "previous")) {
                    val dir = File(root, "$modelId.$suffix")
                    if (dir.isDirectory && File(dir, "$modelId.metadata.json").isFile) {
                        check(dir.deleteRecursively())
                        deleted = true
                    }
                }
                promise.resolve(deleted)
            }
        } catch (e: Exception) {
            promise.reject("DELETE_ERROR", "Failed to delete model", e)
        }
    }

    @ReactMethod
    fun clearModelCache(promise: Promise) {
        try {
            synchronized(cacheLock) {
                activeDownloads.values.forEach { it.cancel() }
                val root = File(requireNotNull(getCacheDirectory()))
                for (file in root.listFiles().orEmpty()) {
                    val id = file.name.substringBeforeLast(".")
                    if (file.extension in listOf("model", "previous") && File(file, "$id.metadata.json").isFile) {
                        check(file.deleteRecursively())
                    } else if (file.name.endsWith(".metadata.json")) {
                        deleteLegacy(root, file.name.removeSuffix(".metadata.json"))
                    } else if (config?.modelCacheDir == null && file.isFile) {
                        check(file.delete())
                    }
                }
            }
            promise.resolve(true)
        } catch (e: Exception) {
            promise.reject("CLEAR_ERROR", "Failed to clear cache", e)
        }
    }

    @ReactMethod
    fun getCacheSize(promise: Promise) {
        try {
            val cacheDir = getCacheDirectory()
            val size = if (cacheDir != null) {
                File(cacheDir).walkTopDown().filter { it.isFile }.map { it.length() }.sum()
            } else {
                0L
            }
            promise.resolve(size.toDouble())
        } catch (e: Exception) {
            promise.resolve(0.0)
        }
    }

    @ReactMethod
    fun getLocalModelMetadata(modelId: String, promise: Promise) {
        try {
            val cacheDir = getCacheDirectory()
            if (cacheDir == null) {
                promise.reject("METADATA_ERROR", "Failed to get cache directory")
                return
            }
            
            val metadataFile = File(cacheDir, "$modelId.model/$modelId.metadata.json").takeIf { it.isFile } ?: File(cacheDir, "$modelId.metadata.json")
            if (!metadataFile.exists()) {
                promise.reject("METADATA_NOT_FOUND", "No local metadata found for model $modelId")
                return
            }
            
            val jsonString = metadataFile.readText()
            promise.resolve(jsonString)
        } catch (e: Exception) {
            promise.reject("METADATA_ERROR", "Failed to read metadata: ${e.message}", e)
        }
    }

    @ReactMethod
    fun addListener(eventName: String) {
        listenerCount++
    }

    @ReactMethod
    fun removeListeners(count: Int) {
        listenerCount = maxOf(0, listenerCount - count)
    }

    private fun sendDownloadProgress(modelId: String, bytesDownloaded: Long, totalBytes: Long, progress: Double) {
        val params = Arguments.createMap().apply {
            putString("modelId", modelId)
            putDouble("bytesDownloaded", bytesDownloaded.toDouble())
            putDouble("totalBytes", totalBytes.toDouble())
            putDouble("progress", progress)
        }
        
        reactApplicationContext
            .getJSModule(DeviceEventManagerModule.RCTDeviceEventEmitter::class.java)
            .emit("LocalIntelligenceDownloadProgress", params)
    }

    private fun setupCacheDirectory() {
        val cacheDir = getCacheDirectory()
        if (cacheDir != null) {
            File(cacheDir).mkdirs()
        }
    }

    private fun getCacheDirectory(): String? {
        config?.modelCacheDir?.let { return it }
        return reactApplicationContext.filesDir?.let {
            File(it, "local_intelligence_models").absolutePath
        }
    }

    private fun getModelPath(modelId: String): String? {
        val cacheDir = getCacheDirectory() ?: return null
        val dir = File(cacheDir, "$modelId.model")
        val backup = File(cacheDir, "$modelId.previous")
        if (!dir.exists() && backup.exists()) backup.renameTo(dir)
        if (modelId in kokoroModels || modelId in directoryModels) {
            // Validate presence and sizes without rehashing a large graph on each status call.
            val metadata = File(dir, "$modelId.metadata.json")
            val manifest = runCatching { packageManifest(modelId, JSONObject(metadata.readText())) }.getOrNull() ?: return null
            val graph = File(dir, "$modelId.onnx")
            for (asset in manifest) {
                val file = if (asset.name == "model.onnx") graph else File(dir, asset.name)
                if (!file.isFile || file.length() != asset.size) return null
            }
            return if (modelId in directoryModels) dir.absolutePath else graph.absolutePath
        }
        for (root in listOf(dir, File(cacheDir))) {
            for (ext in listOf("onnx", "tflite")) {
                val file = File(root, "$modelId.$ext")
                if (!file.isFile || file.length() < 1024) continue
                if (modelId in tokenizerModels && File(root, "$modelId.vocab.txt").length() == 0L) continue
                if (ext == "onnx" && file.length() < 1048576 && usesExternalWeights(file) &&
                    File(root, "model.onnx.data").length() == 0L) continue
                return file.absolutePath
            }
        }
        return extractBundledModelIfExists(modelId)
    }

    private fun extractBundledModelIfExists(modelId: String): String? {
        val cacheDir = getCacheDirectory() ?: return null
        val assets = reactApplicationContext.assets
        
        // Try different extensions for bundled models
        val extensions = listOf("onnx", "tflite")
        for (ext in extensions) {
            val assetPath = "models/$modelId.$ext"
            try {
                assets.open(assetPath).use { input ->
                    val destFile = File(cacheDir, "$modelId.$ext")
                    FileOutputStream(destFile).use { output ->
                        input.copyTo(output)
                    }
                    
                    // Also try to extract vocab if bundled
                    try {
                        assets.open("models/$modelId.vocab.txt").use { vocabInput ->
                            val vocabFile = File(cacheDir, "$modelId.vocab.txt")
                            FileOutputStream(vocabFile).use { vocabOutput ->
                                vocabInput.copyTo(vocabOutput)
                            }
                        }
                    } catch (e: Exception) {
                        // Vocab not bundled, that's ok
                    }
                    
                    return destFile.absolutePath
                }
            } catch (e: Exception) {
                // Asset doesn't exist for this extension, try next
            }
        }
        return null
    }
    
    @ReactMethod
    fun hasBundledModel(modelId: String, promise: Promise) {
        val assets = reactApplicationContext.assets
        val extensions = listOf("onnx", "tflite")
        
        for (ext in extensions) {
            try {
                assets.open("models/$modelId.$ext").close()
                promise.resolve(true)
                return
            } catch (e: Exception) {
                // Not found with this extension
            }
        }
        promise.resolve(false)
    }

    private fun checkNNAPIAvailability(): Boolean {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1
    }

    private fun checkGPUAvailability(): Boolean {
        // Check for OpenGL ES 3.1+ which is required for GPU delegate
        val activityManager = reactApplicationContext.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
        val configInfo = activityManager?.deviceConfigurationInfo
        
        // OpenGL ES 3.1 is version 0x00030001 (196609)
        // GPU delegate requires OpenGL ES 3.1 or higher
        val glVersion = configInfo?.reqGlEsVersion ?: 0
        return glVersion >= 0x00030001
    }

    private fun getDeviceRAM(): Double {
        val activityManager = reactApplicationContext.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager
        val memInfo = ActivityManager.MemoryInfo()
        activityManager.getMemoryInfo(memInfo)
        return memInfo.totalMem.toDouble() / (1024 * 1024 * 1024)
    }

    private fun getSupportedDelegates(): org.json.JSONArray {
        val delegates = org.json.JSONArray()
        delegates.put("cpu")
        if (checkGPUAvailability()) delegates.put("gpu")
        if (checkNNAPIAvailability()) {
            delegates.put("nnapi")
        }
        return delegates
    }
    
    private fun calculateSHA256(file: File): String {
        val digest = MessageDigest.getInstance("SHA-256")
        FileInputStream(file).use { fis ->
            val buffer = ByteArray(8192)
            var bytesRead: Int
            while (fis.read(buffer).also { bytesRead = it } != -1) {
                digest.update(buffer, 0, bytesRead)
            }
        }
        return digest.digest().joinToString("") { "%02x".format(it) }
    }

    override fun invalidate() {
        scope.cancel()
        super.invalidate()
    }
}

data class CoreConfig(
    val modelCacheDir: String?,
    val cdnBaseUrl: String,
    val maxConcurrentDownloads: Int,
    val enableLogging: Boolean
)

data class ModelStatus(
    val state: String,
    val progress: Double?,
    val sizeBytes: Long?,
    val path: String?,
    val message: String?
) {
    fun toJson(): JSONObject {
        return JSONObject().apply {
            put("state", state)
            progress?.let { put("progress", it) }
            sizeBytes?.let { put("sizeBytes", it) }
            path?.let { put("path", it) }
            message?.let { put("message", it) }
        }
    }
}
