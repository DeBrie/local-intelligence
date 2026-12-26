import Foundation
import React
import Speech

@objc(LocalIntelligenceTranscription)
final class LocalIntelligenceTranscription: NSObject {
    private var jobs: [UUID: SFSpeechRecognitionTask] = [:]

    @objc(transcribe:language:modelPath:resolve:reject:)
    func transcribe(_ path: String, language: String, modelPath: String, resolve: @escaping RCTPromiseResolveBlock, reject: @escaping RCTPromiseRejectBlock) {
        guard Bundle.main.object(forInfoDictionaryKey: "NSSpeechRecognitionUsageDescription") != nil else {
            reject("MISSING_PERMISSION", "Add NSSpeechRecognitionUsageDescription to Info.plist", nil)
            return
        }
        SFSpeechRecognizer.requestAuthorization { status in
            guard status == .authorized else {
                reject("PERMISSION_DENIED", "Speech recognition permission denied", nil)
                return
            }
            DispatchQueue.main.async {
                guard let recognizer = SFSpeechRecognizer(locale: Locale(identifier: language)),
                      recognizer.supportsOnDeviceRecognition else {
                    reject("MODEL_NOT_READY", "On-device speech recognition unavailable for this language", nil)
                    return
                }
                let request = SFSpeechURLRecognitionRequest(url: URL(fileURLWithPath: path))
                request.requiresOnDeviceRecognition = true
                request.shouldReportPartialResults = false
                let id = UUID()
                self.jobs[id] = recognizer.recognitionTask(with: request) { result, error in
                    DispatchQueue.main.async {
                        guard self.jobs[id] != nil else { return }
                        if let error {
                            self.jobs[id] = nil
                            reject("TRANSCRIPTION_FAILED", error.localizedDescription, error)
                        } else if let result, result.isFinal {
                            self.jobs[id] = nil
                            let transcript = result.bestTranscription
                            let segments = transcript.segments.map { segment -> [String: Any] in
                                ["text": segment.substring, "start": segment.timestamp, "end": segment.timestamp + segment.duration]
                            }
                            resolve(["text": transcript.formattedString, "segments": segments])
                        }
                    }
                }
            }
        }
    }
}
