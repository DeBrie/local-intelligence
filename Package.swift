// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "LocalIntelligence",
    platforms: [.iOS(.v15)],
    products: [.library(name: "LocalIntelligence", targets: ["LocalIntelligence"])],
    targets: [
        .binaryTarget(name: "local_intelligence_sdkFFI", url: "https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/local_intelligence_sdkFFI.xcframework.zip", checksum: "caf5dd09a1a1c632cd9a470950b18146c37a6d3339633a0fad6114aebb0d3fbb"),
        .binaryTarget(name: "onnxruntime", url: "https://github.com/DeBrie/local-intelligence/releases/download/0.2.1/onnxruntime.xcframework.zip", checksum: "fad653667e38cbb7ecbf8487fe7fd4c0be01ba9f24ca9a99346febfe97127ab3"),
        .target(
            name: "LocalIntelligence",
            dependencies: ["local_intelligence_sdkFFI", "onnxruntime"],
            linkerSettings: [
                .linkedLibrary("c++"), .linkedFramework("CoreML"), .linkedFramework("Accelerate"),
                .linkedFramework("Metal"), .linkedFramework("MetalKit")
            ]
        ),
        .testTarget(name: "LocalIntelligenceTests", dependencies: ["LocalIntelligence"],
                    path: "Tests", resources: [.copy("EnergyFixture")])
    ]
)
