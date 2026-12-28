import AVFoundation
import Foundation

/// Foreground microphone and speaker bridge. Before starting, grant microphone
/// permission and activate an AVAudioSession for playAndRecord and voiceChat.
public final class HandsFreeVoice: @unchecked Sendable {
    public enum VoiceError: Error { case closed, microphoneUnavailable }
    private let session: VoiceSession
    private let queue = DispatchQueue(label: "LocalIntelligence.Voice")
    private let engine = AVAudioEngine()
    private let capture = AVAudioMixerNode()
    private let player = AVAudioPlayerNode()
    private let output = AVAudioFormat(standardFormatWithSampleRate: 24_000, channels: 1)!
    private var timer: DispatchSourceTimer?
    private var closed = false
    private var paused = false
    private var scheduled = 0
    private var generation = 0
    private var installed = false
    private var error: Error?

    public init(modelRoot: String, voice: String = "af_heart", maxTokens: UInt32 = 48) throws {
        session = try VoiceSession(modelRoot: modelRoot, voice: voice, maxTokens: maxTokens)
    }

    /// Returns any capture failure. Inference failures appear in events().
    public var failure: Error? { queue.sync { error } }
    public func events() -> String { session.events() }

    /// Explicit one-frame request on a worker thread. The app supplies all paths.
    /// The image and answer are separate from conversation history.
    public func askImage(prompt: String, imagePath: String, modelPath: String,
                         projectorPath: String) throws -> String {
        guard !queue.sync(execute: { closed }) else { throw VoiceError.closed }
        interrupt()
        return try Client.call([
            "op": "vision.chat", "prompt": prompt, "imagePath": imagePath,
            "modelPath": modelPath, "projectorPath": projectorPath
        ], as: String.self)
    }

    public func start() throws {
        try queue.sync {
            guard !closed, timer == nil else { throw VoiceError.closed }
            do {
                let input = engine.inputNode
                try input.setVoiceProcessingEnabled(true)
                let hardware = input.outputFormat(forBus: 0)
                guard hardware.sampleRate > 0, hardware.channelCount > 0 else {
                    throw VoiceError.microphoneUnavailable
                }
                let mono = AVAudioFormat(standardFormatWithSampleRate: 16_000, channels: 1)!
                engine.attach(capture)
                engine.attach(player)
                engine.connect(input, to: capture, format: hardware)
                // The mixer resamples capture. Mute only its path to the speakers.
                let monitor = AVAudioMixerNode()
                engine.attach(monitor)
                monitor.outputVolume = 0
                engine.connect(capture, to: monitor, format: mono)
                engine.connect(monitor, to: engine.mainMixerNode, format: nil)
                engine.connect(player, to: engine.mainMixerNode, format: output)
                capture.installTap(onBus: 0, bufferSize: 320, format: mono) { [weak self] buffer, _ in
                    guard let self, let data = buffer.floatChannelData?[0] else { return }
                    var samples = Data(count: Int(buffer.frameLength) * 2)
                    samples.withUnsafeMutableBytes { raw in
                        let pcm = raw.bindMemory(to: Int16.self)
                        for i in pcm.indices {
                            pcm[i] = Int16(max(-1, min(1, data[i])) * 32767).littleEndian
                        }
                    }
                    let chunk = samples
                    self.queue.async { [weak self] in self?.feed(chunk) }
                }
                installed = true
                try engine.start()
                if !paused { player.play() }
                let timer = DispatchSource.makeTimerSource(queue: queue)
                timer.schedule(deadline: .now(), repeating: .milliseconds(20))
                timer.setEventHandler { [weak self] in self?.pump() }
                self.timer = timer
                timer.resume()
            } catch {
                shutdown()
                throw error
            }
        }
    }

    private func feed(_ data: Data) {
        guard !closed else { return }
        do {
            if try session.feed(pcm: data) { flush() }
        } catch {
            self.error = error
            shutdown()
        }
    }

    private func pump() {
        guard !paused, !closed else { return }
        while scheduled < 3 {
            let data = session.readAudio(frames: 480)
            guard !data.isEmpty,
                  let buffer = AVAudioPCMBuffer(pcmFormat: output, frameCapacity: 480),
                  let channel = buffer.floatChannelData?[0] else { return }
            buffer.frameLength = AVAudioFrameCount(data.count / 2)
            for i in 0..<Int(buffer.frameLength) {
                let value = UInt16(data[2*i]) | UInt16(data[2*i+1]) << 8
                channel[i] = Float(Int16(bitPattern: value)) / 32768
            }
            scheduled += 1
            let turn = generation
            player.scheduleBuffer(buffer, completionCallbackType: .dataConsumed) { [weak self] _ in
                self?.queue.async { [weak self] in
                    guard let self, turn == self.generation else { return }
                    self.scheduled -= 1
                }
            }
        }
    }

    private func flush() {
        generation += 1
        scheduled = 0
        player.stop()
        if !paused && engine.isRunning { player.play() }
    }

    public func pause() {
        queue.sync {
            guard !closed else { return }
            paused = true
            session.pause()
            if engine.isRunning { player.pause() }
        }
    }

    public func resume() {
        queue.sync {
            guard !closed else { return }
            paused = false
            session.resume()
            if engine.isRunning { player.play() }
        }
    }

    public func interrupt() {
        queue.sync {
            guard !closed else { return }
            session.interrupt()
            if engine.isRunning { flush() }
        }
    }

    private func shutdown() {
        guard !closed else { return }
        closed = true
        timer?.cancel()
        if installed { capture.removeTap(onBus: 0) }
        engine.stop()
        session.shutdown()
    }

    public func close() { queue.sync { shutdown() } }
    deinit { shutdown() }
}
