import Foundation
import XCTest
@testable import LocalMLX

private final class FixtureTurn: ChatTurn {
    let produce: (String) -> AsyncThrowingStream<String, Error>
    let cleanup: @Sendable () async -> Void

    init(cleanup: @escaping @Sendable () async -> Void = {},
         produce: @escaping (String) -> AsyncThrowingStream<String, Error>) {
        self.produce = produce
        self.cleanup = cleanup
    }

    func chunks(_ prompt: String) -> AsyncThrowingStream<String, Error> {
        produce(prompt)
    }

    nonisolated(nonsending) func synchronize() async { await cleanup() }
}

@MainActor
final class MLXChatTests: XCTestCase {
    func testOnlyBoundedSingleTurnRequestsAreAccepted() throws {
        let request = try LocalMLXModel.parse(#"{"op":"chat","prompt":" Hello "}"#)
        XCTAssertEqual(request.prompt, " Hello ")
        XCTAssertEqual(request.maxTokens, 128)
        for limit in [1, 2048] {
            let input = #"{"op":"chat","prompt":"Hello","maxTokens":\#(limit)}"#
            XCTAssertEqual(try LocalMLXModel.parse(input).maxTokens, limit)
        }
        let full = String(repeating: "🌊", count: 16_384)
        try LocalMLXModel.validate(prompt: full, maxTokens: 1)
        XCTAssertThrowsError(try LocalMLXModel.validate(prompt: full + "x", maxTokens: 1))
        let quoted = #"{"op":"chat","prompt":"A: \"x\": y"}"#
        XCTAssertEqual(try LocalMLXModel.parse(quoted).prompt, #"A: "x": y"#)
        var invalid: [String] = [
            #"{"op":"chat","prompt":"first","prompt":"second"}"#,
            #"{"op":"chat","prompt":"x","maxTokens":0,"max\u0054okens":1}"#,
            "[]", "{", "null", #"{"op":"chat"}"#, #"{"prompt":"x"}"#,
            #"{"op":"chat","prompt":" \n "}"#, #"{"op":"chat","prompt":1}"#,
            #"{"op":"embed","prompt":"x"}"#, #"{"op":"chat","prompt":"x","modelPath":"/tmp"}"#,
            #"{"op":"chat","prompt":"x","modelId":"another"}"#
        ]
        for value in ["true", "false", "null", "0", "2049", "1.5", "1.0", #""1""#] {
            invalid.append(#"{"op":"chat","prompt":"x","maxTokens":\#(value)}"#)
        }
        for input in invalid {
            XCTAssertThrowsError(try LocalMLXModel.parse(input), input) { error in
                XCTAssertEqual(error as? LocalMLXModel.Failure, .invalidRequest)
            }
        }
    }

    func testJSONResponseAndTextDeltas() async throws {
        let model = LocalMLXModel { limit in
            FixtureTurn { prompt in
                AsyncThrowingStream { continuation in
                    continuation.yield(prompt)
                    continuation.yield("")
                    continuation.yield("🎈\n\"\(limit)\"")
                    continuation.finish()
                }
            }
        }
        let (stream, sink) = AsyncStream<String>.makeStream()
        let reply = try await model.execute(#"{"op":"chat","prompt":"Hi","maxTokens":7}"#) {
            sink.yield($0)
            return true
        }
        sink.finish()
        var received = [String]()
        for await chunk in stream { received.append(chunk) }
        XCTAssertEqual(received, ["Hi", "🎈\n\"7\""])
        XCTAssertEqual(try JSONDecoder().decode(String.self, from: Data(reply.utf8)), received.joined())
    }

    func testCallbackCancellationAndReuse() async throws {
        let (events, sink) = AsyncStream<String>.makeStream()
        let model = LocalMLXModel { _ in
            FixtureTurn(cleanup: { sink.yield("cleanup") }) { prompt in
                AsyncThrowingStream { continuation in
                    continuation.yield(prompt)
                    continuation.yield("!")
                    continuation.finish()
                }
            }
        }
        do {
            _ = try await model.complete("stop") { chunk in
                sink.yield(chunk)
                return false
            }
            XCTFail("Cancelled generation should throw")
        } catch is CancellationError {}
        let reply = try await model.complete("next")
        XCTAssertEqual(reply, "next!")
        sink.finish()
        var recorded = [String]()
        for await event in events { recorded.append(event) }
        XCTAssertEqual(recorded, ["stop", "cleanup", "cleanup"])
    }

    func testBusyUntilCancelledTurnFinishesCleanup() async throws {
        let enteredCleanup = XCTestExpectation(description: "MLX cleanup started")
        let (release, gate) = AsyncStream<Void>.makeStream()
        defer { gate.finish() }
        let model = LocalMLXModel { limit in
            FixtureTurn(cleanup: {
                // Only block the first turn. If an overlapping request is
                // incorrectly admitted, let it complete so the test fails.
                guard limit == 1 else { return }
                enteredCleanup.fulfill()
                for await _ in release { break }
            }) { prompt in
                AsyncThrowingStream { continuation in
                    continuation.yield(prompt)
                    // Leave the first stream open until the callback cancels it.
                    if limit != 1 { continuation.finish() }
                }
            }
        }
        let active = Task {
            try await model.complete("stop", maxTokens: 1) { _ in false }
        }
        defer { active.cancel() }
        let started = await XCTWaiter.fulfillment(of: [enteredCleanup], timeout: 5)
        guard started == .completed else { return XCTFail("Cancellation skipped cleanup") }
        do {
            _ = try await model.complete("overlap")
            XCTFail("Another turn started before cleanup finished")
        } catch let error as LocalMLXModel.Failure {
            XCTAssertEqual(error, .busy)
        }
        gate.finish()
        do {
            _ = try await active.value
            XCTFail("Expected cancellation after cleanup")
        } catch is CancellationError {}
        let reply = try await model.complete("retry")
        XCTAssertEqual(reply, "retry")
    }

    func testBusyWhileWaitingForProducerAndTaskCancellation() async throws {
        let (started, signal) = AsyncStream<Void>.makeStream()
        let model = LocalMLXModel { _ in
            FixtureTurn { _ in
                AsyncThrowingStream { _ in
                    signal.yield(())
                    signal.finish()
                }
            }
        }
        let active = Task { try await model.complete("first") }
        for await _ in started { break }
        do {
            _ = try await model.complete("overlap")
            XCTFail("Expected a busy error")
        } catch let error as LocalMLXModel.Failure {
            XCTAssertEqual(error, .busy)
        }
        active.cancel()
        do {
            _ = try await active.value
            XCTFail("Task cancellation should throw")
        } catch is CancellationError {}
    }
}
