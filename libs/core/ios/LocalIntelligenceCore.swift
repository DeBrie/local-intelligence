import Foundation
import React
import CommonCrypto
import Metal

@objc(LocalIntelligenceCore)
class LocalIntelligenceCore: RCTEventEmitter {
    
    private var config: CoreConfig?
    private let cacheLock = NSLock()
    private let retrievalQueue = DispatchQueue(label: "com.localintelligence.retrieval", qos: .userInitiated)
    private lazy var retrieval = MobileRetrieval()
    private var activeDownloads: [String: Task<Void, Never>] = [:]
    private var progress: [String: Double] = [:]
    private let kokoroModels: Set<String> = ["kokoro-82m-v1-int8", "kokoro-82m-v1-uint8"]
    private let kokoroFiles = [
        "tokenizer.json", "af_heart.bin", "af_bella.bin", "am_michael.bin", "am_fenrir.bin",
        "LICENSE.txt", "NOTICE.txt"
    ]
    // Rust resolves these files relative to the directory passed as modelPath.
    private let directoryModels = [
        "smollm2-135m-instruct-int8": ["model_quantized.onnx", "tokenizer.json"],
        "mobilenet-v2-12": ["mobilenet.onnx", "imagenet.txt"],
        "yolox": ["yolox.onnx", "coco.txt"],
        "pp-ocrv4": ["det.onnx", "rec.onnx"],
        "wav2vec2-base-960h-int8": ["model_quantized.onnx", "vocab.json"],
        "opus-mt-en-es-int8": [
            "encoder_model_quantized.onnx", "decoder_model_quantized.onnx",
            "config.json", "source.spm", "target.spm", "vocab.json"
        ]
    ].mapValues { $0 + ["LICENSE.txt", "NOTICE.txt"] }
    private let tokenizerModels: Set<String> = ["bert-small-pii", "distilbert-sst2", "minilm-l6-v2"]
    private var hasListeners = false
    
    override init() {
        super.init()
    }
    
    @objc override static func requiresMainQueueSetup() -> Bool {
        return false
    }
    
    override func supportedEvents() -> [String]! {
        return ["LocalIntelligenceDownloadProgress", "LocalIntelligenceModelDownloaded", "LocalIntelligenceDelta"]
    }
    
    override func startObserving() {
        hasListeners = true
    }
    
    override func stopObserving() {
        hasListeners = false
    }
    
    @objc(initialize:withResolver:withRejecter:)
    func initialize(configJson: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        do {
            guard let data = configJson.data(using: .utf8) else {
                reject("INVALID_CONFIG", "Invalid config JSON", nil)
                return
            }
            
            let decoder = JSONDecoder()
            config = try decoder.decode(CoreConfig.self, from: data)
            
            setupCacheDirectory()
            
            resolve(true)
        } catch {
            reject("INIT_ERROR", "Failed to initialize: \(error.localizedDescription)", error)
        }
    }
    
    private final class Stream: MobileDeltaListener, @unchecked Sendable {
        private let send: (String) -> Bool
        init(_ send: @escaping (String) -> Bool) { self.send = send }
        func onDelta(delta: String) -> Bool { send(delta) }
    }

    private let streamLock = NSLock()
    private var streams = Set<String>()

    @objc(cancelLocal:)
    func cancelLocal(_ id: String) {
        streamLock.lock()
        streams.remove(id)
        streamLock.unlock()
    }

    @objc(executeLocal:streamId:withResolver:withRejecter:)
    func runLocal(_ request: String, streamId id: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        var listener: Stream?
        if !id.isEmpty {
            streamLock.lock()
            streams.insert(id)
            streamLock.unlock()
            listener = Stream { [weak self] delta in
                guard let self else { return false }
                self.streamLock.lock()
                let active = self.streams.contains(id)
                self.streamLock.unlock()
                if active {
                    self.sendEvent(withName: "LocalIntelligenceDelta", body: ["id": id, "delta": delta])
                }
                return active
            }
        }
        DispatchQueue.global(qos: .userInitiated).async { [self, listener] in
            defer { cancelLocal(id) }
            do {
                resolve(try executeLocal(request: request, listener: listener))
            } catch MobileError.Failure(let detail) {
                reject("LOCAL_ERROR", detail, nil)
            } catch {
                reject("LOCAL_ERROR", error.localizedDescription, error)
            }
        }
    }

    @objc(executeRetrieval:withResolver:withRejecter:)
    func executeRetrieval(_ request: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        retrievalQueue.async { [self] in
            // Reopen existing op-sqlite indexes in Library or the configured app group.
            let directory: URL?
            if let group = Bundle.main.object(forInfoDictionaryKey: "OPSQLite_AppGroup") as? String {
                directory = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)
            } else {
                directory = FileManager.default.urls(for: .libraryDirectory, in: .userDomainMask).first
            }
            guard let directory = directory else {
                reject("RETRIEVAL_ERROR", "Database directory unavailable. Check the app group configuration.", nil)
                return
            }
            do {
                resolve(try retrieval.executeRetrieval(request: request, databaseDirectory: directory.path))
            } catch MobileError.Failure(let detail) {
                reject("RETRIEVAL_ERROR", detail, nil)
            } catch {
                reject("RETRIEVAL_ERROR", error.localizedDescription, error)
            }
        }
    }

    @objc(getDeviceCapabilities:withRejecter:)
    func getDeviceCapabilities(resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        let capabilities = DeviceCapabilities(
            platform: "ios",
            osVersion: UIDevice.current.systemVersion,
            hasNPU: checkNPUAvailability(),
            hasGPU: true,
            ramGB: getDeviceRAM(),
            supportsFoundationModels: checkFoundationModelsSupport(),
            supportedDelegates: getSupportedDelegates()
        )
        
        do {
            let encoder = JSONEncoder()
            let data = try encoder.encode(capabilities)
            let json = String(data: data, encoding: .utf8)
            resolve(json)
        } catch {
            reject("ENCODE_ERROR", "Failed to encode capabilities", error)
        }
    }
    
    @objc(getModelStatus:withResolver:withRejecter:)
    func getModelStatus(modelId: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        let status: ModelStatus
        
        cacheLock.lock()
        if activeDownloads[modelId] != nil {
            status = ModelStatus(state: "downloading", progress: progress[modelId] ?? 0, sizeBytes: nil, path: nil, message: nil)
        } else if let path = getModelPath(modelId: modelId) {
            let files = directoryModels[modelId]
            let url = URL(fileURLWithPath: path)
            let directory = files == nil ? url.deletingLastPathComponent() : url
            let extras = files ?? (kokoroModels.contains(modelId) ? kokoroFiles : ["model.onnx.data"])
            let size = extras.reduce(files == nil ? getFileSize(path: path) : 0) {
                $0 + getFileSize(path: directory.appendingPathComponent($1).path)
            }
            status = ModelStatus(state: "ready", progress: nil, sizeBytes: size, path: path, message: nil)
        } else {
            status = ModelStatus(state: "not_downloaded", progress: nil, sizeBytes: nil, path: nil, message: nil)
        }
        cacheLock.unlock()

        do {
            let encoder = JSONEncoder()
            let data = try encoder.encode(status)
            let json = String(data: data, encoding: .utf8)
            resolve(json)
        } catch {
            reject("ENCODE_ERROR", "Failed to encode status", error)
        }
    }
    
    @objc(downloadModel:withResolver:withRejecter:)
    func downloadModel(modelId: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        guard let config = config else {
            reject("NOT_INITIALIZED", "Core not initialized", nil)
            return
        }
        
        guard let root = getCacheDirectory(), validId(modelId),
              let base = URL(string: config.cdnBaseUrl ?? "https://cdn.localintelligence.dev/models") else {
            reject("INVALID_INPUT", "Invalid model ID, URL or cache directory", nil)
            return
        }
        cacheLock.lock()
        defer { cacheLock.unlock() }
        guard activeDownloads[modelId] == nil else {
            reject("BUSY", "Download already active", nil)
            return
        }
        activeDownloads[modelId] = Task {
            let fm = FileManager.default
            let cache = URL(fileURLWithPath: root, isDirectory: true)
            let staging = cache.appendingPathComponent(".\(UUID().uuidString).partial")
            let dest = cache.appendingPathComponent("\(modelId).model")
            let remote = base.appendingPathComponent(modelId).appendingPathComponent("latest")
            defer { try? fm.removeItem(at: staging) }
            do {
                try fm.createDirectory(at: staging, withIntermediateDirectories: true)
                let meta = staging.appendingPathComponent("\(modelId).metadata.json")
                try await fetch(remote, "metadata.json", to: meta)
                guard let metadata = try JSONSerialization.jsonObject(with: Data(contentsOf: meta)) as? [String: Any] else {
                    throw DownloadError("Invalid metadata")
                }
                let format = metadata["format"] as? String ?? "onnx"
                guard format == "onnx", modelId != "minilm-l6-v2" else {
                    throw DownloadError("Unsupported iOS model format. Semantic search uses NLEmbedding.")
                }
                let model = staging.appendingPathComponent("\(modelId).onnx")
                if kokoroModels.contains(modelId) || directoryModels[modelId] != nil {
                    let assets = try packageManifest(modelId, metadata)
                    let total = assets.reduce(Int64(0)) { $0 + $1.size }
                    var completed: Int64 = 0
                    for asset in assets {
                        let file = asset.name == "model.onnx" ? model : staging.appendingPathComponent(asset.name)
                        let delegate = DownloadDelegate(core: self, modelId: modelId, offset: completed, packageSize: total)
                        try await fetch(remote, asset.name, to: file, delegate: delegate)
                        guard getFileSize(path: file.path) == asset.size, sha256Hash(fileAt: file) == asset.sha else {
                            throw DownloadError("Size or checksum verification failed for \(asset.name)")
                        }
                        completed += asset.size
                    }
                } else {
                    let delegate = DownloadDelegate(core: self, modelId: modelId)
                    try await fetch(remote, "model.onnx", to: model, delegate: delegate)
                    let size = getFileSize(path: model.path)
                    let expected = metadata["size_bytes"] as? Int64 ?? 0
                    guard size >= 1024, expected == 0 || size == expected else {
                        throw DownloadError("Invalid model size: \(size) (expected \(expected))")
                    }
                    let checksum = metadata["sha256"] as? String ??
                        ((metadata["checksum_algorithm"] as? String == "sha256") ? metadata["checksum"] as? String : nil)
                    if let checksum = checksum, sha256Hash(fileAt: model) != checksum.lowercased() {
                        throw DownloadError("Checksum verification failed")
                    }
                    // ONNX resolves external tensors relative to the graph, by this exact name.
                    if try usesExternalWeights(model) {
                        try await fetch(remote, "model.onnx.data", to: staging.appendingPathComponent("model.onnx.data"), delegate: delegate)
                    }
                    try await fetch(remote, "vocab.txt", to: staging.appendingPathComponent("\(modelId).vocab.txt"),
                                    optional: !tokenizerModels.contains(modelId))
                }
                // Pinned SDK hashes cover the downloaded manifest and external tensors too.
                if base.absoluteString.trimmingCharacters(in: CharacterSet(charactersIn: "/")) == "https://cdn.localintelligence.dev/models",
                   tokenizerModels.contains(modelId) || directoryModels[modelId] != nil || kokoroModels.contains(modelId) {
                    let check = try JSONSerialization.data(withJSONObject: [
                        "op": "model.verifyCache", "modelId": modelId, "modelRoot": staging.path
                    ])
                    _ = try executeLocal(request: String(decoding: check, as: UTF8.self), listener: nil)
                    try Task.checkCancellation()
                }
                let path = directoryModels[modelId] != nil ? dest.path : dest.appendingPathComponent(model.lastPathComponent).path
                let result = try JSONSerialization.data(withJSONObject: ["path": path, "format": format])
                try install(staging, at: dest, modelId: modelId)
                if hasListeners {
                    sendEvent(withName: "LocalIntelligenceModelDownloaded", body: ["modelId": modelId, "path": path, "format": format])
                }
                resolve(String(decoding: result, as: UTF8.self))
            } catch {
                finishFailure(modelId)
                reject("DOWNLOAD_ERROR", Task.isCancelled ? "Download cancelled" : error.localizedDescription, error)
            }
        }
    }

    private struct DownloadError: LocalizedError {
        let errorDescription: String?
        init(_ message: String) { errorDescription = message }
    }

    private func validId(_ id: String) -> Bool {
        id.range(of: "^[a-zA-Z0-9_-][a-zA-Z0-9_.-]*$", options: .regularExpression) != nil
    }

    private struct ModelAsset {
        let name: String
        let size: Int64
        let sha: String
    }

    // Use fixed filenames only. A manifest cannot redirect writes outside staging.
    private func packageManifest(_ modelId: String, _ metadata: [String: Any]) throws -> [ModelAsset] {
        guard (metadata["format"] as? String ?? "onnx") == "onnx",
              let files = metadata["files"] as? [String: Any] else {
            throw DownloadError("Invalid ONNX manifest")
        }
        let names: [String]
        if kokoroModels.contains(modelId) {
            names = ["model.onnx"] + kokoroFiles
        } else {
            let ids = ["id", "model_id"].compactMap { metadata[$0] }
            guard !ids.isEmpty, ids.allSatisfy({ $0 as? String == modelId }),
                  metadata["format"] as? String == "onnx", metadata["license"] as? String == "Apache-2.0",
                  let required = directoryModels[modelId], Set(required) == Set(files.keys) else {
                throw DownloadError("Invalid package manifest for \(modelId)")
            }
            names = required
        }
        return try names.map { name in
            // Kokoro declares its graph checksum at the top level.
            let graph = name == "model.onnx"
            let entry = graph ? metadata : (files[name] as? [String: Any] ?? [:])
            guard let size = entry["size_bytes"] as? Int64,
                  size >= (name.hasSuffix(".onnx") ? 1024 : 1), size <= Int64(UInt32.max),
                  let sha = entry["sha256"] as? String, sha.utf8.count == 64, sha.allSatisfy({ $0.isHexDigit }) else {
                throw DownloadError("Missing or invalid size or SHA-256 for \(name)")
            }
            if graph, let copy = files[name] {
                guard let declared = copy as? [String: Any], declared["size_bytes"] as? Int64 == size,
                      (declared["sha256"] as? String)?.lowercased() == sha.lowercased() else {
                    throw DownloadError("Conflicting graph metadata")
                }
            }
            return ModelAsset(name: name, size: size, sha: sha.lowercased())
        }
    }

    private func usesExternalWeights(_ file: URL) throws -> Bool {
        let data = try Data(contentsOf: file, options: .mappedIfSafe)
        return data.range(of: Data("model.onnx.data".utf8)) != nil
    }

    private func fetch(_ base: URL, _ name: String, to dest: URL, optional: Bool = false,
                       delegate: DownloadDelegate? = nil) async throws {
        try Task.checkCancellation()
        let (file, response) = try await URLSession.shared.download(from: base.appendingPathComponent(name), delegate: delegate)
        defer { try? FileManager.default.removeItem(at: file) }
        let code = (response as? HTTPURLResponse)?.statusCode ?? 0
        if optional && code == 404 { return }
        guard code == 200 else { throw DownloadError("HTTP \(code) downloading \(name)") }
        let size = getFileSize(path: file.path)
        guard size > 0 else { throw DownloadError("Empty \(name)") }
        try FileManager.default.moveItem(at: file, to: dest)
    }

    private func install(_ staging: URL, at dest: URL, modelId: String) throws {
        cacheLock.lock()
        defer { cacheLock.unlock() }
        try Task.checkCancellation()
        let fm = FileManager.default
        if fm.fileExists(atPath: dest.path) {
            guard fm.fileExists(atPath: dest.appendingPathComponent("\(modelId).metadata.json").path) else {
                throw DownloadError("Refusing to overwrite an unrelated cache entry")
            }
            _ = try fm.replaceItemAt(dest, withItemAt: staging)
        } else {
            try fm.moveItem(at: staging, to: dest)
        }
        _ = try? deleteLegacy(dest.deletingLastPathComponent(), modelId)
        activeDownloads[modelId] = nil
        progress[modelId] = nil
    }

    private func finishFailure(_ id: String) {
        cacheLock.lock()
        defer { cacheLock.unlock() }
        activeDownloads[id] = nil
        progress[id] = nil
    }

    @objc(cancelDownload:withResolver:withRejecter:)
    func cancelDownload(modelId: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        cacheLock.lock()
        defer { cacheLock.unlock() }
        let task = activeDownloads[modelId]
        task?.cancel()
        resolve(task != nil)
    }

    private func deleteLegacy(_ root: URL, _ id: String) throws -> Bool {
        var deleted = false
        for ext in ["onnx", "mlmodel", "vocab.txt", "metadata.json"] {
            let file = root.appendingPathComponent("\(id).\(ext)")
            var isDirectory: ObjCBool = false
            if FileManager.default.fileExists(atPath: file.path, isDirectory: &isDirectory), !isDirectory.boolValue {
                try FileManager.default.removeItem(at: file)
                deleted = true
            }
        }
        return deleted
    }

    @objc(deleteModel:withResolver:withRejecter:)
    func deleteModel(modelId: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        guard let cache = getCacheDirectory(), validId(modelId) else { resolve(false); return }
        cacheLock.lock()
        defer { cacheLock.unlock() }
        activeDownloads[modelId]?.cancel()
        do {
            let root = URL(fileURLWithPath: cache)
            var deleted = try deleteLegacy(root, modelId)
            let dir = root.appendingPathComponent("\(modelId).model")
            if FileManager.default.fileExists(atPath: dir.appendingPathComponent("\(modelId).metadata.json").path) {
                try FileManager.default.removeItem(at: dir)
                deleted = true
            }
            resolve(deleted)
        } catch { reject("DELETE_ERROR", error.localizedDescription, error) }
    }

    @objc(clearModelCache:withRejecter:)
    func clearModelCache(resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        guard let cache = getCacheDirectory() else { resolve(false); return }
        cacheLock.lock()
        defer { cacheLock.unlock() }
        activeDownloads.values.forEach { $0.cancel() }
        do {
            let fm = FileManager.default
            let root = URL(fileURLWithPath: cache)
            for url in try fm.contentsOfDirectory(at: root, includingPropertiesForKeys: nil) {
                let id = url.deletingPathExtension().lastPathComponent
                if url.pathExtension == "model" && fm.fileExists(atPath: url.appendingPathComponent("\(id).metadata.json").path) {
                    try fm.removeItem(at: url)
                } else if url.lastPathComponent.hasSuffix(".metadata.json") {
                    _ = try deleteLegacy(root, String(url.lastPathComponent.dropLast(".metadata.json".count)))
                } else if config?.modelCacheDir == nil && !url.hasDirectoryPath && fm.fileExists(atPath: url.path) {
                    try fm.removeItem(at: url)
                }
            }
            resolve(true)
        } catch { reject("CLEAR_ERROR", error.localizedDescription, error) }
    }

    @objc(getCacheSize:withRejecter:)
    func getCacheSize(resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        guard let cacheDir = getCacheDirectory() else {
            resolve(0)
            return
        }
        
        var totalSize: Int64 = 0
        
        if let enumerator = FileManager.default.enumerator(atPath: cacheDir) {
            while let file = enumerator.nextObject() as? String {
                let filePath = (cacheDir as NSString).appendingPathComponent(file)
                if let attrs = try? FileManager.default.attributesOfItem(atPath: filePath),
                   let size = attrs[.size] as? Int64 {
                    totalSize += size
                }
            }
        }
        
        resolve(NSNumber(value: totalSize))
    }
    
    func sendDownloadProgress(modelId: String, bytesDownloaded: Int64, totalBytes: Int64) {

        
        let progress = totalBytes > 0 ? Double(bytesDownloaded) / Double(totalBytes) : 0
        
        cacheLock.lock()
        self.progress[modelId] = progress
        cacheLock.unlock()
        guard hasListeners else { return }
        sendEvent(withName: "LocalIntelligenceDownloadProgress", body: [
            "modelId": modelId,
            "bytesDownloaded": bytesDownloaded,
            "totalBytes": totalBytes,
            "progress": progress
        ])
    }
    
    private func sha256Hash(fileAt url: URL) -> String? {
        guard let data = try? Data(contentsOf: url, options: .mappedIfSafe), data.count <= Int(UInt32.max) else { return nil }
        var hash = [UInt8](repeating: 0, count: Int(CC_SHA256_DIGEST_LENGTH))
        data.withUnsafeBytes {
            _ = CC_SHA256($0.baseAddress, CC_LONG(data.count), &hash)
        }
        return hash.map { String(format: "%02x", $0) }.joined()
    }
    
    private func setupCacheDirectory() {
        guard let cacheDir = getCacheDirectory() else { return }
        
        if !FileManager.default.fileExists(atPath: cacheDir) {
            try? FileManager.default.createDirectory(atPath: cacheDir, withIntermediateDirectories: true)
        }
    }
    
    private func getCacheDirectory() -> String? {
        if let customDir = config?.modelCacheDir {
            return customDir
        }
        
        guard let documentsDir = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask).first else {
            return nil
        }
        
        return documentsDir.appendingPathComponent("local_intelligence_models").path
    }
    
    private func getModelPath(modelId: String) -> String? {
        guard let cacheDir = getCacheDirectory() else { return nil }
        
        let root = URL(fileURLWithPath: cacheDir)
        if kokoroModels.contains(modelId) || directoryModels[modelId] != nil {
            // Validate presence and sizes without rehashing a large graph on each status call.
            let dir = root.appendingPathComponent("\(modelId).model")
            let graph = dir.appendingPathComponent("\(modelId).onnx")
            let meta = dir.appendingPathComponent("\(modelId).metadata.json")
            guard let data = try? Data(contentsOf: meta),
                  let metadata = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
                  let manifest = try? packageManifest(modelId, metadata) else { return nil }
            for asset in manifest {
                let file = asset.name == "model.onnx" ? graph : dir.appendingPathComponent(asset.name)
                guard let attributes = try? file.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]),
                      attributes.isRegularFile == true, let size = attributes.fileSize,
                      Int64(size) == asset.size else { return nil }
            }
            return directoryModels[modelId] != nil ? dir.path : graph.path
        }
        for dir in [root.appendingPathComponent("\(modelId).model"), root] {
            for ext in ["onnx", "mlmodel"] {
                let file = dir.appendingPathComponent("\(modelId).\(ext)")
                let size = getFileSize(path: file.path)
                guard size >= 1024 else { continue }
                if tokenizerModels.contains(modelId), getFileSize(path: dir.appendingPathComponent("\(modelId).vocab.txt").path) == 0 { continue }
                if ext == "onnx", size < 1048576, (try? usesExternalWeights(file)) != false,
                   getFileSize(path: dir.appendingPathComponent("model.onnx.data").path) == 0 { continue }
                return file.path
            }
        }
        return extractBundledModelIfExists(modelId: modelId)
    }

    private func extractBundledModelIfExists(modelId: String) -> String? {
        guard let cacheDir = getCacheDirectory() else { return nil }
        
        let extensions = ["onnx", "mlmodel"]
        for ext in extensions {
            if let bundledURL = Bundle.main.url(forResource: modelId, withExtension: ext, subdirectory: "models") {
                let destPath = (cacheDir as NSString).appendingPathComponent("\(modelId).\(ext)")
                let destURL = URL(fileURLWithPath: destPath)
                
                do {
                    if FileManager.default.fileExists(atPath: destPath) {
                        try FileManager.default.removeItem(atPath: destPath)
                    }
                    try FileManager.default.copyItem(at: bundledURL, to: destURL)
                    
                    // Also try to extract vocab if bundled
                    if let vocabURL = Bundle.main.url(forResource: "\(modelId).vocab", withExtension: "txt", subdirectory: "models") {
                        let vocabDestPath = (cacheDir as NSString).appendingPathComponent("\(modelId).vocab.txt")
                        if FileManager.default.fileExists(atPath: vocabDestPath) {
                            try FileManager.default.removeItem(atPath: vocabDestPath)
                        }
                        try FileManager.default.copyItem(at: vocabURL, to: URL(fileURLWithPath: vocabDestPath))
                    }
                    
                    return destPath
                } catch {
                    // Failed to extract, continue
                }
            }
        }
        return nil
    }
    
    @objc(hasBundledModel:withResolver:withRejecter:)
    func hasBundledModel(modelId: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        let extensions = ["onnx", "mlmodel"]
        for ext in extensions {
            if Bundle.main.url(forResource: modelId, withExtension: ext, subdirectory: "models") != nil {
                resolve(true)
                return
            }
        }
        resolve(false)
    }
    
    @objc(getLocalModelMetadata:withResolver:withRejecter:)
    func getLocalModelMetadata(modelId: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        guard let cacheDir = getCacheDirectory() else {
            reject("METADATA_ERROR", "Failed to get cache directory", nil)
            return
        }
        
        let nested = (cacheDir as NSString).appendingPathComponent("\(modelId).model/\(modelId).metadata.json")
        let metadataPath = FileManager.default.fileExists(atPath: nested) ? nested : (cacheDir as NSString).appendingPathComponent("\(modelId).metadata.json")
        
        guard FileManager.default.fileExists(atPath: metadataPath) else {
            reject("METADATA_NOT_FOUND", "No local metadata found for model \(modelId)", nil)
            return
        }
        
        do {
            let data = try Data(contentsOf: URL(fileURLWithPath: metadataPath))
            let jsonString = String(data: data, encoding: .utf8) ?? "{}"
            resolve(jsonString)
        } catch {
            reject("METADATA_ERROR", "Failed to read metadata: \(error.localizedDescription)", error)
        }
    }
    
    private func getFileSize(path: String) -> Int64 {
        guard let attrs = try? FileManager.default.attributesOfItem(atPath: path),
              let size = attrs[.size] as? Int64 else {
            return 0
        }
        return size
    }
    
    private func checkNPUAvailability() -> Bool {
        // Check for actual Neural Engine presence using Metal device capabilities
        // Neural Engine (ANE) is available on A11+ chips (iPhone 8/X and later)
        if #available(iOS 15.0, *) {
            // Check if device supports Neural Engine via Core ML
            // A11 Bionic and later have Neural Engine
            let processInfo = ProcessInfo.processInfo
            
            // Check for specific device capabilities that indicate ANE presence
            // Devices with A11+ chips have at least 3GB RAM and support Metal 2
            let ramGB = Double(processInfo.physicalMemory) / (1024 * 1024 * 1024)
            
            // A11 Bionic (iPhone 8/X) and later have Neural Engine
            // These devices have iOS 15+ support and sufficient RAM
            // We also verify Metal GPU family support as a proxy for modern chips
            if let device = MTLCreateSystemDefaultDevice() {
                // Metal GPU Family Apple 4+ indicates A11 or later chip with Neural Engine
                if device.supportsFamily(.apple4) {
                    return true
                }
            }
            
            // Fallback: devices with 3GB+ RAM running iOS 15+ likely have ANE
            return ramGB >= 3.0
        }
        return false
    }
    
    private func checkFoundationModelsSupport() -> Bool {
        if #available(iOS 26.0, *) {
            return true
        }
        return false
    }
    
    private func getDeviceRAM() -> Double {
        return Double(ProcessInfo.processInfo.physicalMemory) / (1024 * 1024 * 1024)
    }
    
    private func getSupportedDelegates() -> [String] {
        var delegates = ["cpu"]
        delegates.append("gpu")
        if checkNPUAvailability() {
            delegates.append("coreml")  // iOS uses Core ML for Neural Engine, not NNAPI
            delegates.append("ane")     // Apple Neural Engine
        }
        return delegates
    }
}

final class DownloadDelegate: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    weak var core: LocalIntelligenceCore?
    let modelId: String

    let offset: Int64
    let packageSize: Int64?

    init(core: LocalIntelligenceCore, modelId: String, offset: Int64 = 0, packageSize: Int64? = nil) {
        self.core = core
        self.modelId = modelId
        self.offset = offset
        self.packageSize = packageSize
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {}

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didWriteData bytesWritten: Int64, totalBytesWritten: Int64, totalBytesExpectedToWrite: Int64) {
        core?.sendDownloadProgress(modelId: modelId, bytesDownloaded: offset + totalBytesWritten,
                                   totalBytes: packageSize ?? totalBytesExpectedToWrite)
    }
    
}

struct CoreConfig: Codable {
    let modelCacheDir: String?
    let cdnBaseUrl: String?
    let maxConcurrentDownloads: Int?
    let enableLogging: Bool?
}

struct DeviceCapabilities: Codable {
    let platform: String
    let osVersion: String
    let hasNPU: Bool
    let hasGPU: Bool
    let ramGB: Double
    let supportsFoundationModels: Bool
    let supportedDelegates: [String]
}

struct ModelStatus: Codable {
    let state: String
    let progress: Double?
    let sizeBytes: Int64?
    let path: String?
    let message: String?
}
