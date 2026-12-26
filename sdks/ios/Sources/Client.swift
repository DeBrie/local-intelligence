import Foundation

/// Synchronous local operations. Call off the main actor.
public enum Client {
    public struct Device: Decodable, Sendable {
        public let platform, architecture: String
        public let cpuThreads: Int
        public let simd: Bool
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
