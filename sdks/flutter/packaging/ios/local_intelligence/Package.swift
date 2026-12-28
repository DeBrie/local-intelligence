// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "local_intelligence",
    platforms: [.iOS(.v15)],
    products: [.library(name: "local-intelligence", targets: ["local_intelligence"])],
    targets: [
        .binaryTarget(name: "local_intelligence_sdkFFI", path: "local_intelligence_sdkFFI.xcframework"),
        .binaryTarget(name: "onnxruntime", path: "onnxruntime.xcframework"),
        .target(
            name: "local_intelligence",
            dependencies: ["local_intelligence_sdkFFI", "onnxruntime"],
            linkerSettings: [
                .linkedLibrary("c++"), .linkedFramework("CoreML"), .linkedFramework("Accelerate"),
                .linkedFramework("Metal"), .linkedFramework("MetalKit"),
                // Dart FFI looks these up at runtime. Retain both static entry points.
                .unsafeFlags(["-Xlinker", "-u", "-Xlinker", "_li_execute",
                              "-Xlinker", "-u", "-Xlinker", "_li_free"])
            ]
        )
    ]
)
