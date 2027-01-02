import Foundation
import MLXLLM
import MLXLMCommon

// Only the actor owns a turn. An MLX ChatSession must never be shared across tasks.
protocol ChatTurn: AnyObject {
    func chunks(_ prompt: String) -> AsyncThrowingStream<String, Error>
    nonisolated(nonsending) func synchronize() async
}

extension ChatSession: ChatTurn {
    func chunks(_ prompt: String) -> AsyncThrowingStream<String, Error> {
        streamResponse(to: prompt, role: .user)
    }
}

/// A local MLX language model. Each completion starts with a fresh chat history.
public actor LocalMLXModel {
    public enum Failure: Error, Equatable {
        case missingLocalModel, invalidRequest, busy
    }

    private let makeTurn: @Sendable (Int) -> any ChatTurn
    private var generating = false

    public init(directory: URL, tokenizer: any TokenizerLoader) async throws {
        try Self.validateDirectory(directory)
        try Task.checkCancellation()
        let model = try await LLMModelFactory.shared.loadContainer(from: directory, using: tokenizer)
        try Task.checkCancellation()
        makeTurn = { limit in
            ChatSession(model, generateParameters: GenerateParameters(maxTokens: limit, temperature: 0))
        }
    }

    init(makeTurn: @escaping @Sendable (Int) -> any ChatTurn) {
        self.makeTurn = makeTurn
    }

    static func validateDirectory(_ directory: URL) throws {
        guard directory.isFileURL,
              FileManager.default.isReadableFile(atPath: directory.appending(path: "config.json").path),
              let entries = try? FileManager.default.contentsOfDirectory(atPath: directory.path),
              entries.contains(where: { $0.hasSuffix(".safetensors") })
        else { throw Failure.missingLocalModel }
    }

    static func validate(prompt: String, maxTokens: Int) throws {
        guard (1...2048).contains(maxTokens), prompt.utf8.count <= 65_536,
              !prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        else { throw Failure.invalidRequest }
    }

    // JSONSerialization collapses repeated keys. In this flat, scalar-only
    // request each unquoted colon must correspond to one distinct decoded key.
    private static func memberCount(_ request: String) -> Int {
        var count = 0
        var inString = false
        var escaped = false
        for byte in request.utf8 {
            if escaped { escaped = false }
            else if byte == 0x5C && inString { escaped = true }
            else if byte == 0x22 { inString.toggle() }
            else if byte == 0x3A && !inString { count += 1 }
        }
        return count
    }

    static func parse(_ request: String) throws -> (prompt: String, maxTokens: Int) {
        guard let fields = try? JSONSerialization.jsonObject(with: Data(request.utf8)) as? [String: Any],
              fields.count == memberCount(request),
              fields.keys.allSatisfy({ ["op", "prompt", "maxTokens"].contains($0) }),
              fields["op"] as? String == "chat", let prompt = fields["prompt"] as? String
        else { throw Failure.invalidRequest }
        var limit = 128
        if let value = fields["maxTokens"] {
            // Foundation bridges JSON booleans and integral doubles to Int, too.
            guard let number = value as? NSNumber,
                  ["s", "i", "l", "q", "S", "I", "L", "Q"].contains(String(cString: number.objCType)),
                  let count = Int(exactly: number)
            else { throw Failure.invalidRequest }
            limit = count
        }
        try validate(prompt: prompt, maxTokens: limit)
        return (prompt, limit)
    }

    /// Accept a single JSON chat request. Deltas are plain text. The return value is a JSON string.
    public func execute(_ request: String, onDelta: (@Sendable (String) -> Bool)? = nil) async throws -> String {
        let (prompt, limit) = try Self.parse(request)
        let text = try await generate(prompt, maxTokens: limit, onDelta: onDelta)
        return String(decoding: try JSONEncoder().encode(text), as: UTF8.self)
    }

    public func complete(_ prompt: String, maxTokens: Int = 128) async throws -> String {
        try Self.validate(prompt: prompt, maxTokens: maxTokens)
        return try await generate(prompt, maxTokens: maxTokens, onDelta: nil)
    }

    /// Return false from the callback to cancel generation and throw CancellationError.
    public func complete(_ prompt: String, maxTokens: Int = 128,
                         onDelta: @escaping @Sendable (String) -> Bool) async throws -> String {
        try Self.validate(prompt: prompt, maxTokens: maxTokens)
        return try await generate(prompt, maxTokens: maxTokens, onDelta: onDelta)
    }

    private func generate(_ prompt: String, maxTokens: Int,
                          onDelta: (@Sendable (String) -> Bool)?) async throws -> String {
        try Task.checkCancellation()
        guard !generating else { throw Failure.busy }
        generating = true
        defer { generating = false }
        let turn = makeTurn(maxTokens)
        let result: String
        do {
            result = try await Self.collect(turn.chunks(prompt), onDelta: onDelta)
        } catch {
            // Dropping the stream cancels MLX's producer. Wait for GPU cleanup
            // before releasing the busy guard, even when the caller cancelled.
            await turn.synchronize()
            throw error
        }
        await turn.synchronize()
        try Task.checkCancellation()
        return result
    }

    private static func collect(_ chunks: consuming AsyncThrowingStream<String, Error>,
                                onDelta: (@Sendable (String) -> Bool)?) async throws -> String {
        var result = ""
        for try await chunk in chunks {
            try Task.checkCancellation()
            guard !chunk.isEmpty else { continue }
            if onDelta?(chunk) == false { throw CancellationError() }
            result += chunk
        }
        try Task.checkCancellation()
        return result
    }
}
