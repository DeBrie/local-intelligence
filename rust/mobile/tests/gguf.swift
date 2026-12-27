// Run with the iOS simulator bridge built with LI_MOBILE_GGUF=1.
import Foundation

private final class Stream: MobileDeltaListener, @unchecked Sendable {
    private let lock = NSLock()
    private var fragments = ""
    var text: String { lock.withLock { fragments } }

    let cancel: Bool
    init(cancel: Bool = false) { self.cancel = cancel }
    func onDelta(delta: String) -> Bool {
        lock.withLock { fragments += delta }
        return !cancel
    }
}

@main
struct GGUFSmoke {
    static func main() throws {
        let device = try executeLocal(request: #"{"op":"device"}"#, listener: nil)
        let info = try JSONSerialization.jsonObject(with: Data(device.utf8)) as? [String: Any]
        precondition(info?["gguf"] as? Bool == true, "Build with LI_MOBILE_GGUF=1")
        let probe: [String: Any] = ["op": "gguf.probe", "modelPath": CommandLine.arguments[1],
                                    "ggufAcceleration": "auto"]
        let encoded = try JSONSerialization.data(withJSONObject: probe)
        let raw = try executeLocal(request: String(decoding: encoded, as: UTF8.self), listener: nil)
        let placement = try JSONSerialization.jsonObject(with: Data(raw.utf8)) as? [String: Any]
        precondition(placement?["provider"] as? String == "cpu")
        precondition(placement?["fallbackReason"] as? String == "metal-unavailable")
        var request: [String: Any] = [
            "ggufAcceleration": "auto",
            "op": "chat", "modelPath": CommandLine.arguments[1],
            "prompt": "What is the capital of France?", "maxTokens": 16,
        ]
        if CommandLine.arguments.count > 2, !CommandLine.arguments[2].isEmpty {
            request["chatTemplate"] = CommandLine.arguments[2]
        }
        let json = String(decoding: try JSONSerialization.data(withJSONObject: request), as: UTF8.self)
        let stream = Stream()
        let reply = try executeLocal(request: json, listener: stream)
        let answer = try JSONDecoder().decode(String.self, from: Data(reply.utf8))
        precondition(!answer.isEmpty && answer == stream.text)
        do {
            _ = try executeLocal(request: json, listener: Stream(cancel: true))
            fatalError("Generation did not cancel")
        } catch MobileError.Failure(let detail) {
            precondition(detail.contains("cancelled"))
        }
        let released = try executeLocal(request: #"{"op":"unload"}"#, listener: nil)
        precondition(released == "true")
        print("GGUF streaming, cancellation and unload passed.")
        #if INTEGRATED
        try IntegratedSmoke.run(chat: request, fixtures: CommandLine.arguments[3], reranker: CommandLine.arguments[4])
        #endif
    }
}
