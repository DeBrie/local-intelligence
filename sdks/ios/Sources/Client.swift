import Foundation

/// Synchronous local operations. Call off the main actor.
public enum Client {
    public struct Device: Decodable, Sendable {
        public let platform, architecture: String
        public let cpuThreads: Int
        public let simd: Bool
        public let gguf: Bool?
        public let ggufMetal: Bool?
        public let ggufVulkan: Bool?
    }

    public struct Tokens: Decodable, Sendable {
        public let inputIds, attentionMask, tokenToCharStart, tokenToCharEnd: [Int]
        public let tokenCount: Int
        public let truncated: Bool
    }

    /// Accepts any Encodable request containing an op and its fields.
    public static func call<Request: Encodable, Response: Decodable>(
        _ request: Request, as type: Response.Type
    ) throws -> Response {
        let data = try JSONEncoder().encode(request)
        let result = try execute(request: String(decoding: data, as: UTF8.self))
        return try JSONDecoder().decode(type, from: Data(result.utf8))
    }

    public struct Package: Decodable, Sendable {
        public let id, name, operation, format, platform, source: String
        public let sizeBytes: Int
        /// Planning estimate for a single request. Actual peak usage may vary.
        public let estimatedWorkingSetMiB: Int
        public let memoryEstimateBasis, sourceUrl, verification: String
        public let isDefault: Bool
    }

    public struct Compatibility: Decodable, Sendable {
        public struct Assessment: Decodable, Sendable {
            public let package: Package
            public let compatible: Bool
            public let reason: String?

            private enum CodingKeys: CodingKey { case compatible, reason }

            public init(from decoder: Decoder) throws {
                package = try Package(from: decoder)
                let values = try decoder.container(keyedBy: CodingKeys.self)
                compatible = try values.decode(Bool.self, forKey: .compatible)
                reason = try values.decodeIfPresent(String.self, forKey: .reason)
            }
        }

        public struct Backends: Decodable, Sendable {
            public let onnx, gguf: [String]
            public let visionChat, lora: Bool
        }

        public let device: Device
        public let memoryMiB: Int?
        public let recommendedChat: String?
        public let backends: Backends
        public let models: [Assessment]
    }

    public struct ModelStatus: Decodable, Sendable {
        public let id, path, state: String
        public let modelPath, projectorPath: String?
        public let loaded, verified: Bool
    }

    public enum ModelAction: String, Sendable {
        case status, download, verify, load, unload, delete
    }

    public static func models() throws -> [Package] {
        try call(["op": "model.list"], as: [Package].self)
    }

    /// Check local engine availability and optional per-package budgets without downloading files.
    public static func compatibility(
        modelId: String? = nil, maxDownloadBytes: Int? = nil, maxWorkingSetMiB: Int? = nil
    ) throws -> Compatibility {
        struct Request: Encodable {
            let op = "model.compatibility"
            let modelId: String?
            let maxDownloadBytes, maxWorkingSetMiB: Int?
        }
        return try call(Request(modelId: modelId, maxDownloadBytes: maxDownloadBytes,
                                maxWorkingSetMiB: maxWorkingSetMiB), as: Compatibility.self)
    }

    public static func models(_ action: ModelAction, modelId: String, modelRoot: String) throws -> ModelStatus {
        try call(["op": "model." + action.rawValue, "modelId": modelId, "modelRoot": modelRoot],
                 as: ModelStatus.self)
    }

    public static func device() throws -> Device {
        try call(["op": "device"], as: Device.self)
    }

    public static func tokenize(vocabPath: String, text: String, maxLength: Int = 512) throws -> Tokens {
        struct Request: Encodable {
            let op = "tokenize"
            let vocabPath, text: String
            let maxLength: Int
        }
        return try call(Request(vocabPath: vocabPath, text: text, maxLength: maxLength), as: Tokens.self)
    }
}
