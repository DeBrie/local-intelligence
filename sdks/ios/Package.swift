// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "LocalIntelligence",
    platforms: [.iOS(.v15)],
    products: [.library(name: "LocalIntelligence", targets: ["LocalIntelligence"])],
    targets: [
        .binaryTarget(name: "local_intelligence_sdkFFI", path: "dist/local_intelligence_sdkFFI.xcframework"),
        .binaryTarget(name: "onnxruntime", path: "dist/onnxruntime.xcframework"),
        .target(
            name: "LocalIntelligence",
            dependencies: ["local_intelligence_sdkFFI", "onnxruntime"],
            path: ".",
            exclude: ["build.sh", "dist/LICENSE", "dist/local_intelligence_sdkFFI.xcframework",
                      "dist/onnxruntime.xcframework", "Tests"],
            sources: ["Sources", "dist/Bindings"],
            linkerSettings: [
                .linkedLibrary("c++"), .linkedFramework("CoreML"), .linkedFramework("Accelerate"),
                .linkedFramework("Metal"), .linkedFramework("MetalKit"), .linkedFramework("AVFoundation")
            ]
        ),
        .testTarget(name: "LocalIntelligenceTests", dependencies: ["LocalIntelligence"],
                    path: "Tests", resources: [.copy("EnergyFixture")])
    ]
)
