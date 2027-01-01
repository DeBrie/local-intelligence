import CoreGraphics
import CoreML
import Foundation
import StableDiffusion

/// One Core ML Stable Diffusion v1/v2 pipeline per actor.
public actor LocalDiffusionModel {
    public enum Failure: Error, Equatable {
        case missingLocalModel, invalidRequest, missingSafetyChecker, noImage
    }

    private let pipeline: StableDiffusionPipeline

    public init(directory: URL, computeUnits: MLComputeUnits = .all) throws {
        guard directory.isFileURL, FileManager.default.isReadableFile(atPath: directory.path)
        else { throw Failure.missingLocalModel }
        let configuration = MLModelConfiguration()
        configuration.computeUnits = computeUnits
        let pipeline = try StableDiffusionPipeline(
            resourcesAt: directory, controlNet: [], configuration: configuration,
            disableSafety: false, reduceMemory: true
        )
        guard pipeline.canSafetyCheck else { throw Failure.missingSafetyChecker }
        self.pipeline = pipeline
    }

    static func validate(prompt: String, steps: Int) throws {
        guard (2...100).contains(steps), prompt.utf8.count <= 4096,
              !prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        else { throw Failure.invalidRequest }
    }

    /// The caller controls whether and where the result is saved.
    public func generate(_ prompt: String, seed: UInt32, steps: Int = 25) throws -> CGImage {
        try Self.validate(prompt: prompt, steps: steps)
        try Task.checkCancellation()
        var config = StableDiffusionPipeline.Configuration(prompt: prompt)
        config.stepCount = steps
        config.seed = seed
        defer { pipeline.unloadResources() }
        let images = try pipeline.generateImages(configuration: config) { _ in
            !Task.isCancelled
        }
        try Task.checkCancellation()
        guard let image = images.first ?? nil else { throw Failure.noImage }
        return image
    }
}
