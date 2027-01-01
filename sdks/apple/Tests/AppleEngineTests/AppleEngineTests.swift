import XCTest
@testable import LocalDiffusion
@testable import LocalMLX

final class AppleEngineTests: XCTestCase {
    func testMLXRejectsRemoteAndMissingWeights() throws {
        let url = try XCTUnwrap(URL(string: "https://example.org/model"))
        XCTAssertThrowsError(try LocalMLXModel.validateDirectory(url))
        let temp = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        XCTAssertThrowsError(try LocalMLXModel.validateDirectory(temp))
    }

    func testCompletionBounds() throws {
        try LocalMLXModel.validate(prompt: "Hello", maxTokens: 128)
        XCTAssertThrowsError(try LocalMLXModel.validate(prompt: " ", maxTokens: 8))
        XCTAssertThrowsError(try LocalMLXModel.validate(prompt: "test", maxTokens: 0))
        XCTAssertThrowsError(try LocalMLXModel.validate(prompt: "test", maxTokens: 2049))
    }

    func testImageBoundsAndLocalPath() throws {
        let url = try XCTUnwrap(URL(string: "https://example.org/model"))
        XCTAssertThrowsError(try LocalDiffusionModel(directory: url))
        try LocalDiffusionModel.validate(prompt: "A mountain", steps: 25)
        XCTAssertThrowsError(try LocalDiffusionModel.validate(prompt: " ", steps: 25))
        XCTAssertThrowsError(try LocalDiffusionModel.validate(prompt: "test", steps: 0))
        XCTAssertThrowsError(try LocalDiffusionModel.validate(prompt: "test", steps: 101))
    }
}
