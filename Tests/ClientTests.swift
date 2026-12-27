import XCTest
import LocalIntelligence

final class ClientTests: XCTestCase {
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
