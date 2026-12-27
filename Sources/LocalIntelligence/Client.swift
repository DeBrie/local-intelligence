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
        public let isDefault: Bool
    }

    public struct ModelStatus: Decodable, Sendable {
        public let id, path, state: String
        public let loaded, verified: Bool
    }

    public enum ModelAction: String, Sendable {
        case status, download, verify, load, unload, delete
    }

    public static func models() throws -> [Package] {
        try call(["op": "model.list"], as: [Package].self)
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
