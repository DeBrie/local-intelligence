import Foundation
import NaturalLanguage
import CoreML
import React
import UIKit

@objc(LocalIntelligenceSemanticSearch)
class LocalIntelligenceSemanticSearch: NSObject {
    
    private let lock = NSRecursiveLock()
    private var isInitialized = false
    private var config = SemanticSearchConfig()
    private var embeddingModel: NLEmbedding?
    private var stats = EmbeddingStats()
    private var memoryWarningObserver: NSObjectProtocol?
    private var lastAccessTime: Date = Date()
    
    struct SemanticSearchConfig {
        var databasePath: String = ""
        var tableName: String = "semantic_index"
        // iOS NLEmbedding returns 512-dimensional vectors natively
        // Keep native dimensions to preserve semantic information
        var embeddingDimensions: Int = 512
        var modelId: String = "minilm-l6-v2"
    }
    
    struct EmbeddingStats {
        var totalGenerated: Int = 0
        var totalProcessingTimeMs: Double = 0
        var processCount: Int = 0
    }
    
    override init() {
        super.init()
        setupMemoryWarningObserver()
    }
    
    deinit {
        if let observer = memoryWarningObserver {
            NotificationCenter.default.removeObserver(observer)
        }
    }
    
    private func setupMemoryWarningObserver() {
        memoryWarningObserver = NotificationCenter.default.addObserver(
            forName: UIApplication.didReceiveMemoryWarningNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            self?.handleMemoryWarning()
        }
    }
    
    private func handleMemoryWarning() {
        lock.lock()
        defer { lock.unlock() }
        // Unload model if it hasn't been used recently (> 30 seconds)
        let timeSinceLastAccess = Date().timeIntervalSince(lastAccessTime)
        if timeSinceLastAccess > 30 {
            embeddingModel = nil
        }
    }
    
    @objc static func requiresMainQueueSetup() -> Bool {
        return false
    }
    
    @objc func initialize(_ configJson: String,
                          resolve: @escaping RCTPromiseResolveBlock,
                          reject: @escaping RCTPromiseRejectBlock) {
        lock.lock()
        defer { lock.unlock() }
        do {
            if let data = configJson.data(using: .utf8),
               let json = try JSONSerialization.jsonObject(with: data) as? [String: Any] {
                
                if let databasePath = json["databasePath"] as? String {
                    config.databasePath = databasePath
                }
                if let tableName = json["tableName"] as? String {
                    config.tableName = tableName
                }
                if let dimensions = json["embeddingDimensions"] as? Int {
                    config.embeddingDimensions = dimensions
                }
                if let modelId = json["modelId"] as? String {
                    config.modelId = modelId
                }
            }
            
            // Initialize NLEmbedding for sentence embeddings
            // Using the built-in sentence embedding which provides semantic similarity
            if #available(iOS 13.0, *) {
                embeddingModel = NLEmbedding.sentenceEmbedding(for: .english)
            }
            
            guard embeddingModel != nil else {
                reject("MODEL_NOT_READY", "English sentence embeddings unavailable", nil)
                return
            }
            isInitialized = true
            resolve(true)
        } catch {
            reject("INIT_ERROR", "Failed to initialize semantic search: \(error.localizedDescription)", error)
        }
    }
    
    @objc func generateEmbedding(_ text: String,
                                  resolve: @escaping RCTPromiseResolveBlock,
                                  reject: @escaping RCTPromiseRejectBlock) {
        guard isInitialized else {
            reject("NOT_INITIALIZED", "Semantic search not initialized", nil)
            return
        }
        
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self = self else { return }
            
            let startTime = CFAbsoluteTimeGetCurrent()
            
            do {
                let embedding = try self.generateEmbeddingInternal(text: text)
                let processingTime = (CFAbsoluteTimeGetCurrent() - startTime) * 1000
                
                self.updateStats(processingTime: processingTime)
                
                let result: [String: Any] = [
                    "text": text,
                    "embedding": embedding,
                    "processingTimeMs": processingTime
                ]
                
                let jsonData = try JSONSerialization.data(withJSONObject: result)
                let jsonString = String(data: jsonData, encoding: .utf8) ?? "{}"
                
                resolve(jsonString)
            } catch {
                reject("EMBEDDING_ERROR", "Failed to generate embedding: \(error.localizedDescription)", error)
            }
        }
    }
    
    @objc func generateEmbeddingBatch(_ texts: [String],
                                       resolve: @escaping RCTPromiseResolveBlock,
                                       reject: @escaping RCTPromiseRejectBlock) {
        guard isInitialized else {
            reject("NOT_INITIALIZED", "Semantic search not initialized", nil)
            return
        }
        
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            guard let self = self else { return }
            
            let startTime = CFAbsoluteTimeGetCurrent()
            var embeddings: [[String: Any]] = []
            
            do {
                for text in texts {
                    let textStartTime = CFAbsoluteTimeGetCurrent()
                    let embedding = try self.generateEmbeddingInternal(text: text)
                    let textProcessingTime = (CFAbsoluteTimeGetCurrent() - textStartTime) * 1000
                    
                    embeddings.append([
                        "text": text,
                        "embedding": embedding,
                        "processingTimeMs": textProcessingTime
                    ])
                }
                
                let totalProcessingTime = (CFAbsoluteTimeGetCurrent() - startTime) * 1000
                self.updateStats(processingTime: totalProcessingTime, count: texts.count)
                
                let result: [String: Any] = [
                    "embeddings": embeddings,
                    "totalProcessingTimeMs": totalProcessingTime
                ]
                
                let jsonData = try JSONSerialization.data(withJSONObject: result)
                let jsonString = String(data: jsonData, encoding: .utf8) ?? "{}"
                
                resolve(jsonString)
            } catch {
                reject("BATCH_ERROR", "Failed to generate batch embeddings: \(error.localizedDescription)", error)
            }
        }
    }
    
    @objc func getModelStatus(_ resolve: @escaping RCTPromiseResolveBlock,
                               reject: @escaping RCTPromiseRejectBlock) {
        lock.lock()
        defer { lock.unlock() }

        let result: [String: Any] = [
            "status": embeddingModel == nil ? "not_downloaded" : "ready",
            "progress": embeddingModel == nil ? 0 : 100
        ]
        
        do {
            let jsonData = try JSONSerialization.data(withJSONObject: result)
            let jsonString = String(data: jsonData, encoding: .utf8) ?? "{}"
            resolve(jsonString)
        } catch {
            reject("STATUS_ERROR", "Failed to get model status", error)
        }
    }
    
    @objc func preloadModel(_ resolve: @escaping RCTPromiseResolveBlock,
                             reject: @escaping RCTPromiseRejectBlock) {
        lock.lock()
        defer { lock.unlock() }
        // iOS uses built-in NLEmbedding, no preload needed
        if #available(iOS 13.0, *) {
            embeddingModel = NLEmbedding.sentenceEmbedding(for: .english)
        }
        resolve(embeddingModel != nil)
    }
    
    @objc func unloadModel(_ resolve: @escaping RCTPromiseResolveBlock,
                            reject: @escaping RCTPromiseRejectBlock) {
        lock.lock()
        defer { lock.unlock() }
        embeddingModel = nil
        resolve(true)
    }
    
    @objc func addListener(_ eventName: String) {
        // Required for RCTEventEmitter
    }
    
    @objc func removeListeners(_ count: Int) {
        // Required for RCTEventEmitter
    }
    
    // MARK: - Private Methods
    
    private func generateEmbeddingInternal(text: String) throws -> [Double] {
        lock.lock()
        defer { lock.unlock() }
        // Track last access time for memory pressure handling
        lastAccessTime = Date()
        
        // Use NLEmbedding for sentence-level embeddings on iOS 13+
        if #available(iOS 13.0, *), let embedding = embeddingModel {
            if let vector = embedding.vector(for: text) {
                // NLEmbedding returns 512-dimensional vectors natively
                // Keep native dimensions to preserve semantic information
                // WARNING: iOS embeddings are NOT compatible with Android embeddings
                // Indexes must be platform-specific
                return vector
            }
        }
        
        // Error: Model not available - do not use fallback as it provides no semantic value
        throw SemanticSearchError.modelNotReady
    }
    
    enum SemanticSearchError: Error {
        case modelNotReady
        case embeddingFailed
    }
    
    private func updateStats(processingTime: Double, count: Int = 1) {
        lock.lock()
        defer { lock.unlock() }
        stats.totalGenerated += count
        stats.totalProcessingTimeMs += processingTime
        stats.processCount += 1
    }
}
