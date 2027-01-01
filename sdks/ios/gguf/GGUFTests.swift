import Foundation
import LocalIntelligence
import XCTest

// The SDK invokes callbacks synchronously on the calling thread.
private final class Listener: DeltaListener, @unchecked Sendable {
    private(set) var text = ""
    let cancel: Bool

    init(cancel: Bool = false) { self.cancel = cancel }

    func onDelta(delta: String) -> Bool {
        text += delta
        return !cancel
    }
}

final class GGUFTests: XCTestCase {
    func testArchivedRuntime() throws {
        let device = try Client.device()
        XCTAssertEqual(device.gguf, true)
        #if targetEnvironment(simulator)
        XCTAssertEqual(device.ggufMetal, false)
        #else
        XCTAssertEqual(device.ggufMetal, true)
        #endif

        let model = try XCTUnwrap(Bundle.module.url(
            forResource: "model", withExtension: "gguf", subdirectory: "EnergyFixture"))
        struct Placement: Decodable {
            let provider: String
            let offloadedLayers: Int
        }
        let placement = try Client.call(
            ["op": "gguf.probe", "modelPath": model.path, "ggufAcceleration": "cpu"],
            as: Placement.self)
        XCTAssertEqual(placement.provider, "cpu")
        XCTAssertEqual(placement.offloadedLayers, 0)
        let request: [String: Any] = [
            "op": "chat", "modelPath": model.path, "prompt": "What is the capital of France?",
            "maxTokens": 16, "ggufAcceleration": "cpu"
        ]
        let prompt = String(decoding: try JSONSerialization.data(withJSONObject: request), as: UTF8.self)
        let listener = Listener()
        let raw = try stream(request: prompt, listener: listener)
        let answer = try JSONDecoder().decode(String.self, from: Data(raw.utf8))
        XCTAssertFalse(answer.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        XCTAssertEqual(listener.text, answer)

        let cancelling = Listener(cancel: true)
        do {
            _ = try stream(request: prompt, listener: cancelling)
            XCTFail("The listener requested cancellation")
        } catch SdkError.Request(let detail) {
            XCTAssertEqual(detail, "Generation cancelled")
            XCTAssertFalse(cancelling.text.isEmpty)
        }
        XCTAssertEqual(try execute(request: #"{"op":"unload"}"#), "true")
        let reloaded = try execute(request: prompt)
        XCTAssertEqual(try JSONDecoder().decode(String.self, from: Data(reloaded.utf8)), answer)
        XCTAssertEqual(try execute(request: #"{"op":"unload"}"#), "true")
        print("LI_GGUF_SWIFT_PACKAGE_TESTED")
    }
}
