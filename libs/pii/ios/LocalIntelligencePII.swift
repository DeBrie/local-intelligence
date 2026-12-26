import Foundation
import React
import onnxruntime_objc
import UIKit

@objc(LocalIntelligencePII)
class LocalIntelligencePII: RCTEventEmitter {
    
    private var isInitialized = false
    private var config: PIIConfig = PIIConfig()
    private var customPatterns: [String: CustomPattern] = [:]
    private var stats = PIIStats()
    
    // ONNX Runtime for BERT PII model
    private var ortSession: ORTSession?
    private var ortEnv: ORTEnv?
    private var tokenizer: WordPieceTokenizer?
    private var isModelReady = false
    private var isModelLoading = false
    private var loadError: String?
    private let modelLock = NSRecursiveLock()
    private let worker = DispatchQueue(label: "com.localintelligence.pii.inference", qos: .userInitiated)
    private var memoryWarningObserver: NSObjectProtocol?
    private var lastAccessTime: Date = Date()
    
    // PII Labels from gravitee-io/bert-small-pii-detection model
    private let piiLabels = [
        "O",  // Outside (not PII)
        "AGE", "COORDINATE", "CREDIT_CARD", "DATE_TIME", "EMAIL_ADDRESS",
        "FINANCIAL", "IBAN_CODE", "IMEI", "IP_ADDRESS", "LOCATION",
        "MAC_ADDRESS", "NRP", "ORGANIZATION", "PASSWORD", "PERSON",
        "PHONE_NUMBER", "TITLE", "URL", "US_BANK_NUMBER", "US_DRIVER_LICENSE",
        "US_ITIN", "US_LICENSE_PLATE", "US_PASSPORT", "US_SSN"
    ]
    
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
        modelLock.lock()
        defer { modelLock.unlock() }
        let timeSinceLastAccess = Date().timeIntervalSince(lastAccessTime)
        if timeSinceLastAccess > 30 {
            unloadModelInternal()
        }
    }
    
    private func unloadModelInternal() {
        modelLock.lock()
        defer { modelLock.unlock() }
        ortSession = nil
        tokenizer = nil
        isModelReady = false
    }
    
    @objc override static func requiresMainQueueSetup() -> Bool {
        return false
    }
    
    override func supportedEvents() -> [String]! {
        return ["onPIIRedaction"]
    }
    
    @objc(initialize:withResolver:withRejecter:)
    func initialize(_ configJson: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        modelLock.lock()
        defer { modelLock.unlock() }
        do {
            if let data = configJson.data(using: .utf8),
               let configDict = try JSONSerialization.jsonObject(with: data) as? [String: Any] {
                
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
    
    private enum ScanError: LocalizedError {
        case notReady, tooLong, invalidOutput
        var errorDescription: String? {
            switch self {
            case .notReady: return "PII model not ready. Download and load bert-small-pii first."
            case .tooLong: return "PII input exceeds 510 WordPiece tokens. Split the input before redacting."
            case .invalidOutput: return "Unexpected PII model output"
            }
        }
    }

    private func scan(_ text: String) throws -> [PIIEntity] {
        var entities: [PIIEntity] = []
        var learned: [PIIEntity] = []
        let needsModel = config.enabledTypes.contains { regexPatterns[$0] == nil && $0 != "custom" }
        if needsModel {
            guard isModelReady else { throw ScanError.notReady }
            try detectWithBERT(text: text, entities: &learned)
        }
        let source = text as NSString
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
        worker.async { [self] in
            modelLock.lock()
            defer { modelLock.unlock() }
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
        modelLock.lock()
        defer { modelLock.unlock() }
        do {
            _ = try NSRegularExpression(pattern: pattern, options: [])
            customPatterns[name] = CustomPattern(name: name, pattern: pattern, type: type)
            resolve(true)
        } catch {
            reject("INVALID_PATTERN", "Invalid regex pattern", error)
        }
    }
    
    @objc(removeCustomPattern:withResolver:withRejecter:)
    func removeCustomPattern(_ name: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        modelLock.lock()
        defer { modelLock.unlock() }
        if customPatterns.removeValue(forKey: name) != nil {
            resolve(true)
        } else {
            resolve(false)
        }
    }
    
    @objc(getStats:withRejecter:)
    func getStats(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        modelLock.lock()
        defer { modelLock.unlock() }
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
    
    @objc(resetStats:withRejecter:)
    func resetStats(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        modelLock.lock()
        defer { modelLock.unlock() }
        stats = PIIStats()
        resolve(true)
    }
    
    @objc(getModelStatus:withRejecter:)
    func getModelStatus(_ resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        modelLock.lock()
        defer { modelLock.unlock() }
        let status = isModelReady ? "ready" : "not_ready"
        var result: [String: Any] = [
            "status": status,
            "isModelLoading": isModelLoading,
            "modelId": "bert-small-pii",
            "isModelReady": isModelReady
        ]
        result["error"] = loadError
        
        do {
            let jsonData = try JSONSerialization.data(withJSONObject: result)
            let jsonString = String(data: jsonData, encoding: .utf8) ?? "{}"
            resolve(jsonString)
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
    
    // MARK: - BERT Model Support
    
    @objc(notifyModelDownloaded:withPath:)
    func notifyModelDownloaded(_ modelId: String, path: String) {
        
        if modelId == "bert-small-pii" {
            let modelFile = URL(fileURLWithPath: path)
            let vocabFile = modelFile.deletingLastPathComponent().appendingPathComponent("bert-small-pii.vocab.txt")
            
            modelLock.lock()
            isModelReady = false
            isModelLoading = true
            loadError = nil
            modelLock.unlock()
            DispatchQueue.global(qos: .userInitiated).async { [weak self] in
                self?.loadOnnxModel(modelFile: modelFile, vocabFile: vocabFile)
            }
        }
    }

    private func loadOnnxModel(modelFile: URL, vocabFile: URL) {
        modelLock.lock()
        defer {
            isModelLoading = false
            modelLock.unlock()
        }
        
        do {
            // Load tokenizer first
            tokenizer = try WordPieceTokenizer(vocabFile: vocabFile)
            
            // Initialize ONNX Runtime environment
            ortEnv = try ORTEnv(loggingLevel: .warning)
            
            // Create session options
            let sessionOptions = try ORTSessionOptions()
            try sessionOptions.setGraphOptimizationLevel(.all)
            
            // Create session
            ortSession = try ORTSession(env: ortEnv!, modelPath: modelFile.path, sessionOptions: sessionOptions)
            
            isModelReady = true
        } catch {
            loadError = error.localizedDescription
            print("[PII] ERROR loading model: \(error.localizedDescription)")
            tokenizer = nil
            ortSession = nil
            ortEnv = nil
            isModelReady = false
        }
    }
    
    private func detectWithBERT(text: String, entities: inout [PIIEntity]) throws {
        guard let session = ortSession, let tok = tokenizer else { throw ScanError.notReady }
        lastAccessTime = Date()
        let maxLength = 512
        let tokenized = tok.tokenize(text: text, maxLength: maxLength + 1)
        guard tokenized.tokenCount <= maxLength else { throw ScanError.tooLong }

        // Create input tensors - must keep arrays alive during Data creation
        let inputIds: [Int64] = tokenized.inputIds.prefix(maxLength).map { Int64($0) }
        let attentionMask: [Int64] = tokenized.attentionMask.prefix(maxLength).map { Int64($0) }

        let inputIdsData = inputIds.withUnsafeBufferPointer { buffer in
            Data(buffer: buffer)
        }
        let attentionMaskData = attentionMask.withUnsafeBufferPointer { buffer in
            Data(buffer: buffer)
        }

        let inputShape: [NSNumber] = [1, NSNumber(value: maxLength)]

        let inputIdsTensor = try ORTValue(tensorData: NSMutableData(data: inputIdsData),
                                           elementType: .int64,
                                           shape: inputShape)
        let attentionMaskTensor = try ORTValue(tensorData: NSMutableData(data: attentionMaskData),
                                                elementType: .int64,
                                                shape: inputShape)

        // Run inference
        let outputs = try session.run(withInputs: [
            "input_ids": inputIdsTensor,
            "attention_mask": attentionMaskTensor
        ], outputNames: ["logits"], runOptions: nil)

        guard let logitsValue = outputs["logits"] else { throw ScanError.invalidOutput }
        let data = try logitsValue.tensorData() as Data
        let width = data.count / MemoryLayout<Float>.size / maxLength
        let bio = width == 2 * piiLabels.count - 1
        guard (bio || width == piiLabels.count), data.count == maxLength * width * 4 else {
            throw ScanError.invalidOutput
        }
        let source = text as NSString
        var previousToken = -2
        try data.withUnsafeBytes { bytes in
            let logits = bytes.bindMemory(to: Float.self)
            for i in 0..<tokenized.tokenCount {
                let start = tokenized.tokenToCharStart[i]
                let end = tokenized.tokenToCharEnd[i]
                guard start >= 0 else { continue }
                let row = logits[(i * width)..<((i + 1) * width)]
                guard let best = row.indices.max(by: { row[$0] < row[$1] }), row[best].isFinite else {
                    throw ScanError.invalidOutput
                }
                let id = best - row.startIndex
                guard id != 0 else { continue }
                let type = piiLabels[bio ? (id + 1) / 2 : id].lowercased()
                guard config.enabledTypes.contains(type) else { continue }
                let confidence = 1.0 / row.reduce(0.0) { $0 + exp(Double($1 - row[best])) }
                guard confidence >= config.minConfidence else { continue }
                var first = start
                var score = confidence
                if let last = entities.last, last.type == type, previousToken + 1 == i,
                   !bio || id % 2 == 0 || last.startIndex == start {
                    first = last.startIndex
                    score = min(last.confidence, confidence)
                    entities.removeLast()
                }
                let range = NSRange(location: first, length: end - first)
                entities.append(PIIEntity(type: type, text: source.substring(with: range),
                    startIndex: first, endIndex: end, confidence: score))
                previousToken = i
            }
        }
    }
}
