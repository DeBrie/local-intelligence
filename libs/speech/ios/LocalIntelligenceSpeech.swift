import AVFoundation
import React

@objc(LocalIntelligenceSpeech)
final class LocalIntelligenceSpeech: NSObject, AVSpeechSynthesizerDelegate {
    private lazy var synthesizer: AVSpeechSynthesizer = {
        let engine = AVSpeechSynthesizer()
        engine.delegate = self
        return engine
    }()
    private var active: (utterance: AVSpeechUtterance, resolve: RCTPromiseResolveBlock, reject: RCTPromiseRejectBlock)?

    @objc(speak:language:resolve:reject:)
    func speak(_ text: String, language: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        DispatchQueue.main.async {
            guard self.active == nil else {
                reject("BUSY", "Speech is already active", nil)
                return
            }
            guard let voice = AVSpeechSynthesisVoice(language: language) else {
                reject("VOICE_UNAVAILABLE", "No installed voice for this language", nil)
                return
            }
            let utterance = AVSpeechUtterance(string: text)
            utterance.voice = voice
            self.active = (utterance, resolve, reject)
            self.synthesizer.speak(utterance)
        }
    }

    @objc(stop:reject:)
    func stop(_ resolve: @escaping RCTPromiseResolveBlock, reject: RCTPromiseRejectBlock) {
        DispatchQueue.main.async {
            guard let active = self.active else { resolve(false); return }
            self.active = nil
            self.synthesizer.stopSpeaking(at: .immediate)
            active.reject("CANCELLED", "Speech cancelled", nil)
            resolve(true)
        }
    }

    func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didFinish utterance: AVSpeechUtterance) {
        finish(utterance, cancelled: false)
    }

    func speechSynthesizer(_ synthesizer: AVSpeechSynthesizer, didCancel utterance: AVSpeechUtterance) {
        finish(utterance, cancelled: true)
    }

    private func finish(_ utterance: AVSpeechUtterance, cancelled: Bool) {
        DispatchQueue.main.async {
            guard let active = self.active, active.utterance === utterance else { return }
            self.active = nil
            if cancelled { active.reject("CANCELLED", "Speech cancelled", nil) }
            else { active.resolve(nil) }
        }
    }

    deinit { synthesizer.stopSpeaking(at: .immediate) }
}
