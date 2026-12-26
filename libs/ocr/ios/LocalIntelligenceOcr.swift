import Foundation
import React
import Vision

@objc(LocalIntelligenceOcr)
final class LocalIntelligenceOcr: NSObject {
    @objc(extractText:resolve:reject:)
    func extractText(_ path: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        DispatchQueue.global(qos: .userInitiated).async {
            do {
                let request = VNRecognizeTextRequest()
                request.recognitionLevel = .accurate
                let url = URL(fileURLWithPath: path)
                try VNImageRequestHandler(url: url).perform([request])
                let lines: [[String: Any]] = (request.results ?? []).compactMap { observation in
                    guard let text = observation.topCandidates(1).first?.string else { return nil }
                    let box = observation.boundingBox
                    return ["text": text, "bounds": [
                        "x": box.minX, "y": 1 - box.maxY,
                        "width": box.width, "height": box.height
                    ]]
                }
                resolve(["text": lines.compactMap { $0["text"] as? String }.joined(separator: "\n"), "lines": lines])
            } catch {
                reject("OCR_FAILED", error.localizedDescription, error)
            }
        }
    }
}
