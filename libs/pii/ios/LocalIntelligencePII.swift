import Foundation
import React
import local_intelligence_core

@objc(LocalIntelligencePII)
class LocalIntelligencePII: RCTEventEmitter {

    private var isInitialized = false
    private var config: PIIConfig = PIIConfig()
    private var customPatterns: [String: CustomPattern] = [:]
    private var stats = PIIStats()

    private let model = LocalBertModel(id: "bert-small-pii")

    private let regexPatterns: [String: (pattern: String, type: String)] = [
        "email_address": ("[a-zA-Z0-9._%+-]+@[a-zA-Z0-9.-]+\\.[a-zA-Z]{2,}", "email_address"),
        "phone_number": (#"(?<!\d)(?:\+?1[-. ]?)?(?:\([0-9]{3}\)|[0-9]{3})[-. ]?[0-9]{3}[-. ]?[0-9]{4}(?!\d)"#, "phone_number"),
        "us_ssn": (#"\b(?!000|666|9\d{2})[0-8]\d{2}-(?!00)\d{2}-(?!0000)\d{4}\b"#, "us_ssn"),
        "credit_card": ("\\b(?:[0-9]{4}[-\\s]?){3}[0-9]{4}\\b", "credit_card"),
        "ip_address": ("\\b(?:[0-9]{1,3}\\.){3}[0-9]{1,3}\\b", "ip_address"),
        "url": ("https?://[^\\s]+", "url"),
        "iban_code": (#"\b[A-Z]{2}[0-9]{2}[A-Z0-9]{4}[0-9]{7}[A-Z0-9]{0,16}\b"#, "iban_code"),
        "mac_address": (#"\b([0-9A-Fa-f]{2}[:-]){5}([0-9A-Fa-f]{2})\b"#, "mac_address"),
        "coordinate": (#"[-+]?(?:[1-8]?\d(?:\.\d+)?|90(?:\.0+)?),\s*[-+]?(?:180(?:\.0+)?|(?:1[0-7]\d|[1-9]?\d)(?:\.\d+)?)\b"#, "coordinate"),
        "address": ("\\b\\d+\\s+[A-Z][a-z]+(?:\\s+[A-Z][a-z]+)*\\s+(?:Street|St|Avenue|Ave|Road|Rd|Boulevard|Blvd|Drive|Dr|Lane|Ln|Way|Court|Ct)\\b", "address"),
    ]

    struct PIIConfig {
        var enabledTypes: [String] = ["person", "organization", "location", "email_address", "phone_number", "us_ssn", "credit_card"]
        var redactionChar: String = "*"
        var minConfidence: Double = 0.7
        var preserveLength: Bool = true
    }

    struct CustomPattern {
        let name: String
        let pattern: String
        let type: String
    }

    struct PIIStats {
        var totalScanned: Int = 0
        var totalRedacted: Int = 0
        var byType: [String: Int] = [:]
        var totalProcessingTimeMs: Double = 0
        var processCount: Int = 0
    }

    struct PIIEntity: Codable {
        let type: String
        let text: String
        let startIndex: Int
        let endIndex: Int
        let confidence: Double
    }

    struct RedactionResult: Codable {
        let originalText: String
        let redactedText: String
        let entities: [PIIEntity]
        let processingTimeMs: Double
    }

    @objc override static func requiresMainQueueSetup() -> Bool {
        return false
    }

    override func supportedEvents() -> [String]! {
        return ["onPIIRedaction"]
    }

    @objc(initialize:withResolver:withRejecter:)
    func initialize(_ configJson: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            do {
                if let data = configJson.data(using: .utf8),
                   let configDict = try JSONSerialization.jsonObject(with: data) as? [String: Any] {

                    try model.configureThreads(configDict["intraOpNumThreads"])
                    if let types = configDict["enabledTypes"] as? [String] {
                        config.enabledTypes = types
                    }
                    if let char = configDict["redactionChar"] as? String {
                        config.redactionChar = char
                    }
                    if let confidence = configDict["minConfidence"] as? Double {
                        config.minConfidence = confidence
                    }
                    if let preserve = configDict["preserveLength"] as? Bool {
                        config.preserveLength = preserve
                    }
                }

                customPatterns.removeAll()
                isInitialized = true
                resolve(true)
            } catch {
                reject("INIT_ERROR", "Failed to initialize PII module", error)
            }
        }
    }

    private enum ScanError: LocalizedError {
        case notReady, invalidOutput

        var errorDescription: String? {
            switch self {
            case .notReady: return "PII model not ready. Download and load bert-small-pii first."
            case .invalidOutput: return "Unexpected PII model output"
            }
        }
    }

    private func scan(_ text: String) throws -> [PIIEntity] {
        var entities: [PIIEntity] = []
        var learned: [PIIEntity] = []
        let source = text as NSString
        let needsModel = config.enabledTypes.contains { regexPatterns[$0] == nil && $0 != "custom" }
        if needsModel {
            guard let session = model.currentSession() else { throw ScanError.notReady }
            let spans = try session.detect(text: text, threshold: config.minConfidence)
            for span in spans where config.enabledTypes.contains(span.kind) {
                let start = Int(span.startIndex)
                let end = Int(span.endIndex)
                guard start >= 0, end > start, end <= source.length else { throw ScanError.invalidOutput }
                let range = NSRange(location: start, length: end - start)
                learned.append(PIIEntity(type: span.kind, text: source.substring(with: range),
                                         startIndex: start, endIndex: end, confidence: span.confidence))
            }
        }
        func match(_ pattern: String, _ type: String, _ confidence: Double) throws {
            guard confidence >= config.minConfidence else { return }
            let regex = try NSRegularExpression(pattern: pattern)
            for match in regex.matches(in: text, range: NSRange(location: 0, length: source.length)) where match.range.length > 0 {
                entities.append(PIIEntity(type: type, text: source.substring(with: match.range),
                                          startIndex: match.range.location, endIndex: NSMaxRange(match.range),
                                          confidence: confidence))
            }
        }
        for item in regexPatterns.values where config.enabledTypes.contains(item.type) {
            try match(item.pattern, item.type, 0.95)
        }
        for item in customPatterns.values {
            try match(item.pattern, item.type, 0.90)
        }
        // For identical spans, prefer a structured match (e.g. address) over a generic ML label.
        entities.append(contentsOf: learned)
        // Merge intersecting spans so a shorter match cannot expose the tail of a longer one.
        var merged: [PIIEntity] = []
        for entity in entities.sorted(by: { $0.startIndex == $1.startIndex ? $0.endIndex > $1.endIndex : $0.startIndex < $1.startIndex }) {
            if let last = merged.last, entity.startIndex < last.endIndex {
                if entity.endIndex > last.endIndex {
                    let range = NSRange(location: last.startIndex, length: entity.endIndex - last.startIndex)
                    merged[merged.count - 1] = PIIEntity(type: last.type, text: source.substring(with: range),
                        startIndex: last.startIndex, endIndex: entity.endIndex, confidence: min(last.confidence, entity.confidence))
                }
            } else {
                merged.append(entity)
            }
        }
        return merged
    }

    private func process(_ texts: [String], detectOnly: Bool = false, batch: Bool = false,
                         resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            guard isInitialized else { reject("NOT_INITIALIZED", "PII module not initialized", nil); return }
            do {
                let encoder = JSONEncoder()
                let results = try texts.map { text -> RedactionResult in
                    let start = CFAbsoluteTimeGetCurrent()
                    let entities = try scan(text)
                    let output = NSMutableString(string: text)
                    if !detectOnly {
                        for entity in entities.reversed() {
                            let span = NSRange(location: entity.startIndex, length: entity.endIndex - entity.startIndex)
                            let replacement = config.preserveLength
                                ? String(repeating: config.redactionChar, count: span.length)
                                : "[\(entity.type.uppercased())]"
                            output.replaceCharacters(in: span, with: replacement)
                        }
                    }
                    return RedactionResult(originalText: text, redactedText: output as String, entities: entities,
                                           processingTimeMs: (CFAbsoluteTimeGetCurrent() - start) * 1000)
                }
                for result in results {
                    updateStats(entities: result.entities, processingTime: result.processingTimeMs)
                }
                let data: Data
                if batch {
                    data = try encoder.encode(results)
                } else if detectOnly {
                    data = try encoder.encode(results[0].entities)
                } else {
                    let result = results[0]
                    data = try encoder.encode(result)
                    sendEvent(withName: "onPIIRedaction", body: [
                        "text": result.redactedText,
                        "entities": String(decoding: try encoder.encode(result.entities), as: UTF8.self)
                    ])
                }
                resolve(String(decoding: data, as: UTF8.self))
            } catch MobileError.TooLong {
                reject("PII_ERROR", "PII input exceeds 510 WordPiece tokens. Split the input before redacting.", nil)
            } catch ScanError.notReady {
                reject("MODEL_NOT_READY", ScanError.notReady.localizedDescription, nil)
            } catch {
                reject("PII_ERROR", error.localizedDescription, error)
            }
        }
    }

    @objc(detectEntities:withResolver:withRejecter:)
    func detectEntities(_ text: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        process([text], detectOnly: true, resolve: resolve, reject: reject)
    }

    @objc(redactText:withResolver:withRejecter:)
    func redactText(_ text: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        process([text], resolve: resolve, reject: reject)
    }

    @objc(redactBatch:withResolver:withRejecter:)
    func redactBatch(_ texts: [String], resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        process(texts, batch: true, resolve: resolve, reject: reject)
    }

    @objc(addCustomPattern:withPattern:withType:withResolver:withRejecter:)
    func addCustomPattern(_ name: String, pattern: String, type: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            do {
                _ = try NSRegularExpression(pattern: pattern, options: [])
                customPatterns[name] = CustomPattern(name: name, pattern: pattern, type: type)
                resolve(true)
            } catch {
                reject("INVALID_PATTERN", "Invalid regex pattern", error)
            }
        }
    }

    @objc(removeCustomPattern:withResolver:withRejecter:)
    func removeCustomPattern(_ name: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            if customPatterns.removeValue(forKey: name) != nil {
                resolve(true)
            } else {
                resolve(false)
            }
        }
    }

    @objc(getStats:withRejecter:)
    func getStats(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            let avgTime = stats.processCount > 0 ? stats.totalProcessingTimeMs / Double(stats.processCount) : 0

            let statsDict: [String: Any] = [
                "totalScanned": stats.totalScanned,
                "totalRedacted": stats.totalRedacted,
                "byType": stats.byType,
                "averageProcessingTimeMs": avgTime
            ]

            do {
                let jsonData = try JSONSerialization.data(withJSONObject: statsDict)
                let jsonString = String(data: jsonData, encoding: .utf8) ?? "{}"
                resolve(jsonString)
            } catch {
                reject("ENCODE_ERROR", "Failed to encode stats", error)
            }
        }
    }

    @objc(resetStats:withRejecter:)
    func resetStats(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
            stats = PIIStats()
            resolve(true)
        }
    }

    @objc(unloadModel:withRejecter:)
    func unloadModel(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        model.queue.async { [self] in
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

    private func updateStats(entities: [PIIEntity], processingTime: Double) {
        stats.totalScanned += 1
        stats.totalRedacted += entities.count
        stats.totalProcessingTimeMs += processingTime
        stats.processCount += 1

        for entity in entities {
            stats.byType[entity.type, default: 0] += 1
        }
    }

    @objc(notifyModelDownloaded:withPath:)
    func notifyModelDownloaded(_ modelId: String, path: String) {
        if modelId == model.id { model.load(path: path) }
    }
}
