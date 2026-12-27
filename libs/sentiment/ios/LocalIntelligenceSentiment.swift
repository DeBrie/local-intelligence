import Foundation
import React
import local_intelligence_core

@objc(LocalIntelligenceSentiment)
class LocalIntelligenceSentiment: RCTEventEmitter {

    private let model = LocalBertModel(id: "distilbert-sst2")
    private static let MAX_TEXT_LENGTH = 10000 // Characters
    private static let MAX_BATCH_SIZE = 100

    private var isInitialized = false
    private var config = SentimentConfig()
    private var stats = SentimentStats()
    private var cache: [String: CachedResult] = [:]

    struct SentimentConfig {
        var minConfidence: Double = 0.5
        var defaultLabel: String = "neutral"
        var enableCaching: Bool = true
        var maxCacheSize: Int = 100
    }

    struct CachedResult {
        let result: SentimentResult
        let timestamp: Date
    }

    struct SentimentStats {
        var totalAnalyzed: Int = 0
        var byLabel: [String: Int] = ["positive": 0, "negative": 0, "neutral": 0]
        var totalConfidence: Double = 0
        var totalProcessingTimeMs: Double = 0
    }

    struct SentimentResult: Codable {
        let text: String
        let label: String
        let confidence: Double
        let scores: Scores
        let processingTimeMs: Double

        struct Scores: Codable {
            let positive: Double
            let negative: Double
            let neutral: Double
        }
    }

    struct BatchResult: Codable {
        let results: [SentimentResult]
        let totalProcessingTimeMs: Double
        let averageConfidence: Double
    }

    @objc override static func requiresMainQueueSetup() -> Bool {
        return false
    }

    override func supportedEvents() -> [String]! {
        return ["onSentimentAnalysis", "onModelReady"]
    }

    @objc(initialize:withResolver:withRejecter:)
    func initialize(_ configJson: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            do {
                if let data = configJson.data(using: .utf8),
                   let configDict = try JSONSerialization.jsonObject(with: data) as? [String: Any] {

                    try model.configureThreads(configDict["intraOpNumThreads"])
                    if let minConf = configDict["minConfidence"] as? Double {
                        config.minConfidence = minConf
                    }
                    if let defaultLbl = configDict["defaultLabel"] as? String {
                        config.defaultLabel = defaultLbl
                    }
                    if let caching = configDict["enableCaching"] as? Bool {
                        config.enableCaching = caching
                    }
                    if let maxCache = configDict["maxCacheSize"] as? Int {
                        config.maxCacheSize = maxCache
                    }
                }

                cache.removeAll()
                isInitialized = true
                resolve(true)
            } catch {
                reject("INIT_ERROR", "Failed to initialize sentiment module", error)
            }
        }
    }

    @objc(analyze:withResolver:withRejecter:)
    func analyze(_ text: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        process([text], batch: false, resolve: resolve, reject: reject)
    }

    @objc(analyzeBatch:withResolver:withRejecter:)
    func analyzeBatch(_ texts: [String], resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        process(texts, batch: true, resolve: resolve, reject: reject)
    }

    private func process(_ texts: [String], batch: Bool,
                         resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            guard isInitialized else {
                reject("NOT_INITIALIZED", "Sentiment module not initialized", nil)
                return
            }
            guard !texts.isEmpty else {
                reject("INVALID_INPUT", "Batch cannot be empty", nil)
                return
            }
            guard texts.count <= Self.MAX_BATCH_SIZE else {
                reject("INVALID_INPUT", "Batch exceeds maximum size of \(Self.MAX_BATCH_SIZE) items", nil)
                return
            }
            for (index, text) in texts.enumerated() {
                let name = batch ? "Text at index \(index)" : "Text"
                guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                    reject("INVALID_INPUT", "\(name) cannot be empty", nil)
                    return
                }
                guard text.count <= Self.MAX_TEXT_LENGTH else {
                    reject("INVALID_INPUT", "\(name) exceeds maximum length of \(Self.MAX_TEXT_LENGTH) characters", nil)
                    return
                }
            }
            guard let session = model.currentSession() else {
                reject("MODEL_NOT_READY", "Model not loaded. Call downloadModel() and wait for it to complete before analyzing.", nil)
                return
            }
            do {
                let encoder = JSONEncoder()
                if !batch, config.enableCaching, let cached = cache[texts[0]] {
                    resolve(String(decoding: try encoder.encode(cached.result), as: UTF8.self))
                    return
                }
                let batchStart = CFAbsoluteTimeGetCurrent()
                let results = try texts.map { text -> SentimentResult in
                    let start = CFAbsoluteTimeGetCurrent()
                    let scores = try session.sentiment(text: text, threshold: config.minConfidence)
                    return SentimentResult(
                        text: text,
                        label: scores.label == "neutral" ? config.defaultLabel : scores.label,
                        confidence: scores.confidence,
                        scores: .init(positive: scores.positive, negative: scores.negative, neutral: 0),
                        processingTimeMs: (CFAbsoluteTimeGetCurrent() - start) * 1000
                    )
                }
                for result in results {
                    stats.totalAnalyzed += 1
                    stats.byLabel[result.label, default: 0] += 1
                    stats.totalConfidence += result.confidence
                    stats.totalProcessingTimeMs += result.processingTimeMs
                }
                if batch {
                    let output = BatchResult(
                        results: results,
                        totalProcessingTimeMs: (CFAbsoluteTimeGetCurrent() - batchStart) * 1000,
                        averageConfidence: results.reduce(0) { $0 + $1.confidence } / Double(results.count)
                    )
                    resolve(String(decoding: try encoder.encode(output), as: UTF8.self))
                } else {
                    let result = results[0]
                    if config.enableCaching && config.maxCacheSize > 0 {
                        if cache.count >= config.maxCacheSize,
                           let oldest = cache.min(by: { $0.value.timestamp < $1.value.timestamp }) {
                            cache.removeValue(forKey: oldest.key)
                        }
                        cache[result.text] = CachedResult(result: result, timestamp: Date())
                    }
                    let json = String(decoding: try encoder.encode(result), as: UTF8.self)
                    sendEvent(withName: "onSentimentAnalysis", body: ["result": json])
                    resolve(json)
                }
            } catch {
                reject("MODEL_NOT_READY", error.localizedDescription, error)
            }
        }
    }

    @objc(getStats:withRejecter:)
    func getStats(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            let count = Double(max(1, stats.totalAnalyzed))
            let output: [String: Any] = [
                "totalAnalyzed": stats.totalAnalyzed,
                "byLabel": stats.byLabel,
                "averageConfidence": stats.totalConfidence / count,
                "averageProcessingTimeMs": stats.totalProcessingTimeMs / count
            ]
            do {
                resolve(String(decoding: try JSONSerialization.data(withJSONObject: output), as: UTF8.self))
            } catch {
                reject("ENCODE_ERROR", "Failed to encode stats", error)
            }
        }
    }

    @objc(resetStats:withRejecter:)
    func resetStats(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            stats = SentimentStats()
            resolve(true)
        }
    }

    @objc(clearCache:withRejecter:)
    func clearCache(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            cache.removeAll()
            resolve(true)
        }
    }

    @objc(notifyModelDownloaded:withPath:)
    func notifyModelDownloaded(_ modelId: String, path: String) {
        guard modelId == model.id else { return }
        model.load(path: path) { [weak self] in
            self?.cache.removeAll()
            self?.sendEvent(withName: "onModelReady", body: ["modelId": modelId])
        }
    }

    @objc(unloadModel:withRejecter:)
    func unloadModel(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            cache.removeAll()
            resolve(model.unload())
        }
    }

    @objc(getModelStatus:withRejecter:)
    func getModelStatus(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        do {
            resolve(try model.statusJSON())
        } catch {
            reject("STATUS_ERROR", "Failed to get model status", error)
        }
    }
}
