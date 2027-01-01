import Foundation
import MLXLLM
import MLXLMCommon

/// A local MLX language model. Each completion starts with a fresh chat history.
public actor LocalMLXModel {
    public enum Failure: Error, Equatable {
        case missingLocalModel, invalidRequest, busy
    }

    private let model: ModelContainer
    private var generating = false

    public init(directory: URL, tokenizer: any TokenizerLoader) async throws {
        try Self.validateDirectory(directory)
        try Task.checkCancellation()
        model = try await LLMModelFactory.shared.loadContainer(from: directory, using: tokenizer)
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

    public func complete(_ prompt: String, maxTokens: Int = 128) async throws -> String {
        try Self.validate(prompt: prompt, maxTokens: maxTokens)
        try Task.checkCancellation()
        guard !generating else { throw Failure.busy }
        generating = true
        defer { generating = false }
        let parameters = GenerateParameters(maxTokens: maxTokens, temperature: 0)
        let session = ChatSession(model, generateParameters: parameters)
        let result = try await session.respond(to: prompt)
        try Task.checkCancellation()
        return result
    }
}
