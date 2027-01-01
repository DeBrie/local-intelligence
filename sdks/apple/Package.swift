// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "LocalIntelligenceApple",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [
        .library(name: "LocalMLX", targets: ["LocalMLX"]),
        .library(name: "LocalDiffusion", targets: ["LocalDiffusion"]),
    ],
    dependencies: [
        .package(url: "https://github.com/ml-explore/mlx-swift-lm", exact: "3.33.0"),
        .package(url: "https://github.com/apple/ml-stable-diffusion", exact: "1.1.1"),
    ],
    targets: [
        .target(name: "LocalMLX", dependencies: [
            .product(name: "MLXLLM", package: "mlx-swift-lm"),
            .product(name: "MLXLMCommon", package: "mlx-swift-lm"),
        ]),
        .target(name: "LocalDiffusion", dependencies: [
            .product(name: "StableDiffusion", package: "ml-stable-diffusion")
        ]),
        .testTarget(name: "AppleEngineTests", dependencies: ["LocalMLX", "LocalDiffusion"]),
    ]
)
