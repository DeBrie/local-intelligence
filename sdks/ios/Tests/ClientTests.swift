import XCTest
import LocalIntelligence

final class ClientTests: XCTestCase {
    func testCataloguePreflight() throws {
        let packages = try Client.models()
        let chat = try XCTUnwrap(packages.first { $0.operation == "chat" && $0.isDefault })
        XCTAssertGreaterThan(chat.estimatedWorkingSetMiB, 0)
        XCTAssertFalse(chat.memoryEstimateBasis.isEmpty)
        XCTAssertTrue(chat.sourceUrl.hasPrefix("https://"))
        XCTAssertEqual(chat.verification, "size-and-sha256")
        let baseline = try Client.compatibility(modelId: chat.id)
        XCTAssertEqual(baseline.recommendedChat, chat.id)
        let limited = try Client.compatibility(
            modelId: chat.id, maxDownloadBytes: chat.sizeBytes,
            maxWorkingSetMiB: chat.estimatedWorkingSetMiB - 1
        )
        XCTAssertNil(limited.recommendedChat)
        let result = try XCTUnwrap(limited.models.first)
        XCTAssertEqual(result.package.id, chat.id)
        XCTAssertFalse(result.compatible)
        XCTAssertEqual(result.reason, "working-set-budget")
    }

    func testVisionPackagePaths() throws {
        let vision = try XCTUnwrap(Client.models().first { $0.operation == "vision.chat" })
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let status = try Client.models(.status, modelId: vision.id, modelRoot: root.path)
        XCTAssertEqual(status.state, "missing")
        let path = try XCTUnwrap(status.modelPath)
        let projector = try XCTUnwrap(status.projectorPath)
        XCTAssertNotEqual(path, projector)
    }

    func testLocalRequests() throws {
        XCTAssertGreaterThan(try Client.device().cpuThreads, 0)
        XCTAssertTrue(try Client.models().contains { $0.operation == "ocr" })
        let root = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        XCTAssertEqual(try Client.models(.status, modelId: "chat", modelRoot: root.path).state, "missing")
        XCTAssertThrowsError(try execute(request: "invalid"))
        let vocab = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: vocab) }
        try "[PAD]\n[UNK]\n[CLS]\n[SEP]\nplay\n##ing".write(to: vocab, atomically: true, encoding: .utf8)
        let tokens = try Client.tokenize(vocabPath: vocab.path, text: "🌱 Playing", maxLength: 6)
        XCTAssertEqual(Array(tokens.tokenToCharStart[2...3]), [3, 3])
    }
}
