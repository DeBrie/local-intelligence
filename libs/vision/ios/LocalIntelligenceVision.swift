import CoreML
import Foundation
import React
import Vision

@objc(LocalIntelligenceVision)
final class LocalIntelligenceVision: NSObject {
    private static func label(_ observation: VNClassificationObservation) -> [String: Any] {
        ["label": observation.identifier, "confidence": observation.confidence]
    }

    @objc(classifyImage:resolve:reject:)
    func classifyImage(_ path: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        DispatchQueue.global(qos: .userInitiated).async {
            do {
                let request = VNClassifyImageRequest()
                try VNImageRequestHandler(url: URL(fileURLWithPath: path)).perform([request])
                resolve((request.results ?? []).filter { $0.confidence > 0 }.map(Self.label))
            } catch {
                reject("CLASSIFICATION_FAILED", error.localizedDescription, error)
            }
        }
    }

    @objc(detectObjects:modelPath:resolve:reject:)
    func detectObjects(_ path: String, modelPath: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        DispatchQueue.global(qos: .userInitiated).async {
            do {
                let model = try MLModel(contentsOf: URL(fileURLWithPath: modelPath), configuration: MLModelConfiguration())
                let request = VNCoreMLRequest(model: try VNCoreMLModel(for: model))
                request.imageCropAndScaleOption = .scaleFit
                try VNImageRequestHandler(url: URL(fileURLWithPath: path)).perform([request])
                guard let results = request.results as? [VNRecognizedObjectObservation] else {
                    reject("INVALID_MODEL", "Expected a Core ML object detector with built-in NMS", nil)
                    return
                }
                resolve(results.map { observation -> [String: Any] in
                    let box = observation.boundingBox
                    return ["labels": observation.labels.map(Self.label), "bounds": [
                        "x": box.minX, "y": 1 - box.maxY,
                        "width": box.width, "height": box.height
                    ]]
                })
            } catch {
                reject("DETECTION_FAILED", error.localizedDescription, error)
            }
        }
    }
}
