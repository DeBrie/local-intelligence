import Foundation

/// Create in Swift with an app-owned model, then pass the client to a native
/// binding. Only the chat request crosses the bridge, never a model location.
@MainActor
@objc(LILocalMLXClient)
public final class LocalMLXClient: NSObject {
    private let model: LocalMLXModel
    private var pending: Task<Void, Never>?

    public init(model: LocalMLXModel) {
        self.model = model
    }

    /// The completion runs on the main actor. A second request while generating
    /// fails without cancelling or replacing the first request.
    @objc(execute:completion:)
    public func execute(_ request: String, completion: @escaping (String?, NSError?) -> Void) {
        guard pending == nil else {
            completion(nil, LocalMLXModel.Failure.busy as NSError)
            return
        }
        pending = Task { [model] in
            do {
                let response = try await model.execute(request)
                try Task.checkCancellation()
                pending = nil
                completion(response, nil)
            } catch {
                pending = nil
                completion(nil, error as NSError)
            }
        }
    }

    /// Wait for the previous completion before sending another request.
    @objc public func cancel() {
        pending?.cancel()
    }
}
