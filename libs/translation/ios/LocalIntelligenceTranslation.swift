import Foundation
import React
#if canImport(Translation)
import Translation
#endif

@objc(LocalIntelligenceTranslation)
final class LocalIntelligenceTranslation: NSObject {
    @objc(prepare:target:resolve:reject:)
    func prepare(_ source: String, target: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        run(nil, source, target, resolve, reject)
    }

    @objc(translate:source:target:resolve:reject:)
    func translate(_ text: String, source: String, target: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        run(text, source, target, resolve, reject)
    }

    private func run(_ text: String?, _ source: String, _ target: String, _ resolve: @escaping RCTPromiseResolveBlock, _ reject: @escaping RCTPromiseRejectBlock) {
        #if canImport(Translation) && compiler(>=6.2)
        if #available(iOS 26, *) {
            Task {
                let from = Locale.Language(identifier: source)
                let to = Locale.Language(identifier: target)
                switch await LanguageAvailability().status(from: from, to: to) {
                case .installed:
                    guard let text else { resolve(nil); return }
                    do {
                        let session = TranslationSession(installedSource: from, target: to)
                        let result = try await session.translate(text)
                        resolve(result.targetText)
                    } catch {
                        reject("TRANSLATION_FAILED", error.localizedDescription, error)
                    }
                case .supported:
                    reject("MODEL_NOT_READY", "Download both languages in the Translate app first", nil)
                default:
                    reject("UNSUPPORTED_LANGUAGE", "Unsupported language pair", nil)
                }
            }
            return
        }
        #endif
        reject("UNSUPPORTED_PLATFORM", "Offline translation requires iOS 26 and the iOS 26 SDK", nil)
    }
}
