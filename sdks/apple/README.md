# Optional Apple model engines

Add `sdks/apple` as a local Swift package in Xcode. Select `LocalMLX`, `LocalDiffusion` or both. This package targets iOS 17 and macOS 14 with Swift 6.2 or newer. The existing iOS 15 SDK remains independent. Use an Apple Silicon Mac or compatible physical device for inference. Install the Metal toolchain for MLX. The package contains no weights and performs no model downloads.

## Generate a reply with MLX

Supply an app-owned `MLXLMCommon.TokenizerLoader` that loads only from the provided directory. The folder should contain a compatible MLX checkpoint, its `config.json`, safetensors weights, tokenizer files and chat template. For an app using Hugging Face tokenizers, follow the [MLX Swift LM integration](https://github.com/ml-explore/mlx-swift-lm/tree/3.33.0) to add the `MLXHuggingFace`, `MLXLMCommon` and `Tokenizers` products to that app target.

```swift
import Foundation
import LocalMLX
import MLXHuggingFace
import MLXLMCommon
import Tokenizers

func answer(directory: URL) async throws -> String {
    let model = try await LocalMLXModel(
        directory: directory, tokenizer: #huggingFaceTokenizerLoader()
    )
    return try await model.complete("Why does the moon have phases?", maxTokens: 96)
}
```

Reuse the actor for successive prompts. Each completion has fresh chat history. Concurrent requests on a busy instance throw `Failure.busy`. The output cap is 1–2,048 tokens. Choose a lower cap and a shorter input if required by the checkpoint's context window and available memory. Release the actor when finished.

## Generate an image with Core ML

Prepare a compatible v1 or v2 resource directory as described by [Apple's Swift pipeline](https://github.com/apple/ml-stable-diffusion/tree/1.1.1). Include the compiled safety checker. Only use models and prompts you have permission to use.

```swift
import CoreGraphics
import Foundation
import LocalDiffusion

func landscape(directory: URL) async throws -> CGImage {
    let model = try LocalDiffusionModel(directory: directory)
    return try await model.generate("A watercolor of a mountain lake", seed: 35, steps: 25)
}
```

Initialization fails if the pipeline has no safety checker. Each call generates one image and unloads pipeline resources afterwards. The app decides whether to persist the image. Cancellation is checked between denoising steps. Missing or filtered output throws `Failure.noImage`.

## Verify the package

Run `swift test --package-path sdks/apple` on macOS with the Metal component installed. The tests validate request limits and local paths without model weights. They cannot establish output quality, memory use or sustained performance on a phone. Smoke test the app with its actual local model folders and device before shipping.
