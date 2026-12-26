import Foundation
import React
#if canImport(FoundationModels)
import FoundationModels
#endif

@objc(LocalIntelligenceChat)
final class LocalIntelligenceChat: RCTEventEmitter {
    private var jobs: [String: Task<Void, Never>] = [:]

    override func supportedEvents() -> [String] {
        ["LocalIntelligenceChatDelta"]
    }

    @objc(generate:prompt:modelPath:stream:resolve:reject:)
    func generate(_ id: String, prompt: String, modelPath: String, stream: Bool, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        #if canImport(FoundationModels)
        if #available(iOS 26, *) {
            DispatchQueue.main.async {
                guard SystemLanguageModel.default.isAvailable else {
                    reject("MODEL_NOT_READY", "Apple Intelligence is unavailable or its model is not installed", nil)
                    return
                }
                self.jobs[id] = Task { @MainActor in
                    defer { self.jobs[id] = nil }
                    do {
                        let session = LanguageModelSession(model: SystemLanguageModel.default)
                        var result = ""
                        for try await snapshot in session.streamResponse(to: prompt) {
                            try Task.checkCancellation()
                            let text = snapshot.content
                            let delta = String(decoding: text.utf8.dropFirst(result.utf8.count), as: UTF8.self)
                            result = text
                            if stream && !delta.isEmpty {
                                self.sendEvent(withName: "LocalIntelligenceChatDelta", body: ["id": id, "delta": delta])
                            }
                        }
                        try Task.checkCancellation()
                        resolve(result)
                    } catch {
                        reject(Task.isCancelled ? "CANCELLED" : "GENERATION_FAILED", error.localizedDescription, error)
                    }
                }
            }
            return
        }
        #endif
        reject("UNSUPPORTED_PLATFORM", "Chat requires iOS 26 and the iOS 26 SDK", nil)
    }

    @objc(cancel:)
    func cancel(_ id: String) {
        DispatchQueue.main.async { self.jobs[id]?.cancel() }
    }

    override func invalidate() {
        DispatchQueue.main.async { self.jobs.values.forEach { $0.cancel() } }
        super.invalidate()
    }
}
