import Foundation
#if HAS_CHAT
final class Listener: DeltaListener, @unchecked Sendable {
    var text = ""
    func onDelta(delta: String) -> Bool {
        text += delta
        return true
    }
}
#endif

while let request = readLine() {
    #if HAS_CHAT
    if request.contains("\"modelPath\"") {
        let listener = Listener()
        let response = try stream(request: request, listener: listener)
        let object = try JSONSerialization.jsonObject(with: Data(response.utf8)) as? [String: Any]
        precondition(object?["answer"] as? String == listener.text)
        print(response)
        continue
    }
    #endif
    print(try execute(request: request))
}
