import XCTest
@testable import LocalMLX

private final class Reply: ChatTurn {
    func chunks(_ prompt: String) -> AsyncThrowingStream<String, Error> {
        AsyncThrowingStream { stream in
            stream.yield(prompt)
            stream.finish()
        }
    }

    nonisolated(nonsending) func synchronize() async {}
}

final class ClientTests: XCTestCase {
    @MainActor
    func testNativeClientCancellationBusyAndRetry() async throws {
        let client = LocalMLXClient(model: LocalMLXModel(makeTurn: { _ in Reply() }))
        let request = #"{"op":"chat","prompt":"Hello"}"#
        let result: String? = await withCheckedContinuation { continuation in
            client.execute(request) { cancelled, error in
                XCTAssertNil(cancelled)
                XCTAssertNotNil(error)
                client.execute(request) { text, error in
                    XCTAssertNil(error)
                    continuation.resume(returning: text)
                }
            }
            client.execute(request) { text, error in
                XCTAssertNil(text)
                XCTAssertNotNil(error)
            }
            client.cancel()
        }
        XCTAssertEqual(result, #""Hello""#)
    }
}
