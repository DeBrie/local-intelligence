// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "LocalIntelligence",
    platforms: [.iOS(.v15)],
    products: [.library(name: "LocalIntelligence", targets: ["LocalIntelligence"])],
    targets: [
        .binaryTarget(name: "local_intelligence_sdkFFI", url: "https://github.com/DeBrie/local-intelligence/releases/download/0.1.0/local_intelligence_sdkFFI.xcframework.zip", checksum: "af0c50add8a688ace85c633d42ea43681325ec0855565802131990f9d9183171"),
        .binaryTarget(name: "onnxruntime", url: "https://github.com/DeBrie/local-intelligence/releases/download/0.1.0/onnxruntime.xcframework.zip", checksum: "d5434fc7f887d4ec77ef1de6da965cefdcbbf39a0b70fcb9f3586bc7851bb3ad"),
        .target(
            name: "LocalIntelligence",
            dependencies: ["local_intelligence_sdkFFI", "onnxruntime"],
            linkerSettings: [.linkedLibrary("c++"), .linkedFramework("CoreML")]
        ),
        .testTarget(name: "LocalIntelligenceTests", dependencies: ["LocalIntelligence"], path: "Tests")
    ]
)
