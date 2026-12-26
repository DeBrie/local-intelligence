import Foundation
import LocalIntelligence
import XCTest

// Rust invokes these callbacks synchronously on the calling thread.
private final class ParityListener: DeltaListener, @unchecked Sendable {
    private(set) var text = ""
    let cancel: Bool

    init(cancel: Bool = false) { self.cancel = cancel }

    func onDelta(delta: String) -> Bool {
        text += delta
        return !cancel
    }
}

final class ParityTests: XCTestCase {
    func testParity() throws {
        #if targetEnvironment(simulator)
        let root = URL(fileURLWithPath: #filePath)
            .deletingLastPathComponent() // Tests
            .deletingLastPathComponent() // ios
            .deletingLastPathComponent() // sdks
            .deletingLastPathComponent() // repository
        let directory = root.appendingPathComponent("dist/parity", isDirectory: true)
        let input = directory.appendingPathComponent("swift.jsonl")
        guard FileManager.default.fileExists(atPath: input.path) else {
            throw XCTSkip("Prepare dist/parity/swift.jsonl to run cross-SDK parity")
        }

        let requests = try String(contentsOf: input, encoding: .utf8).split(whereSeparator: \.isNewline)
        XCTAssertFalse(requests.isEmpty)
        var responses = ""
        for line in requests {
            let request = String(line)
            let fields = try JSONSerialization.jsonObject(with: Data(request.utf8)) as? [String: Any]
            let op = try XCTUnwrap(fields?["op"] as? String)
            let response = try op == "chat" ? checkStream(request) : execute(request: request)
            responses += response + "\n"
        }
        try responses.write(to: directory.appendingPathComponent("swift.out"), atomically: true, encoding: .utf8)
        #else
        throw XCTSkip("Cross-SDK fixture paths require the simulator")
        #endif
    }

    private func checkStream(_ request: String) throws -> String {
        let listener = ParityListener()
        let response = try stream(request: request, listener: listener)
        let text = try JSONDecoder().decode(String.self, from: Data(response.utf8))
        XCTAssertFalse(text.isEmpty)
        XCTAssertEqual(listener.text, text)

        let cancelling = ParityListener(cancel: true)
        do {
            _ = try stream(request: request, listener: cancelling)
            XCTFail("Generation continued after the listener requested cancellation")
        } catch SdkError.Request(let detail) {
            XCTAssertEqual(detail, "Generation cancelled")
            XCTAssertFalse(cancelling.text.isEmpty)
        }
        return response
    }
}
