import Foundation
import UIKit

/// A serial queue owns the Rust session and the feature's configuration and cache.
/// Status polling stays responsive while the graph is loading or running.
public final class LocalBertModel {
    public let id: String
    public let queue: DispatchQueue
    private var session: BertSession?
    private var requestedThreads: UInt32?
    private var lastAccess = Date()
    private var warningObserver: NSObjectProtocol?

    private let lock = NSLock()
    private var generation = 0
    private var loading = false
    private var ready = false
    private var loadedThreads: UInt32?
    private var loadError: String?

    public init(id: String) {
        self.id = id
        queue = DispatchQueue(label: "com.localintelligence.\(id)", qos: .userInitiated)
        warningObserver = NotificationCenter.default.addObserver(
            forName: UIApplication.didReceiveMemoryWarningNotification, object: nil, queue: nil
        ) { [weak self] _ in
            self?.queue.async { [weak self] in
                guard let self = self, Date().timeIntervalSince(self.lastAccess) > 30 else { return }
                self.session = nil
                self.lock.lock()
                self.ready = false
                self.lock.unlock()
            }
        }
    }

    deinit {
        if let observer = warningObserver { NotificationCenter.default.removeObserver(observer) }
    }

    public func configureThreads(_ value: Any?) throws {
        dispatchPrecondition(condition: .onQueue(queue))
        var threads: UInt32?
        if let value = value {
            guard let number = value as? NSNumber,
                  CFGetTypeID(number) != CFBooleanGetTypeID(),
                  let count = UInt32(exactly: number.doubleValue), (1...256).contains(count) else {
                throw NSError(domain: "LocalIntelligence", code: 1, userInfo: [
                    NSLocalizedDescriptionKey: "intraOpNumThreads must be an integer from 1 to 256."
                ])
            }
            threads = count
        }
        guard threads != requestedThreads else { return }
        requestedThreads = threads
        // ORT fixes the thread pool at session creation. Any queued load will
        // read the new value here on the same serial queue.
        lock.lock()
        ready = false
        loadError = nil
        lock.unlock()
        session = nil
    }

    public func load(path: String, onReady: (() -> Void)? = nil) {
        lock.lock()
        defer { lock.unlock() }
        generation += 1
        let request = generation
        loading = true
        ready = false
        loadError = nil

        queue.async { [self] in
            lock.lock()
            let current = request == generation
            lock.unlock()
            guard current else { return }
            session = nil
            let graph = URL(fileURLWithPath: path)
            let vocab = graph.deletingLastPathComponent()
                .appendingPathComponent(graph.lastPathComponent == "model.onnx" ? "vocab.txt" : "\(id).vocab.txt")
            let result = Result {
                try BertSession.loadWithThreads(modelPath: path, vocabPath: vocab.path,
                                                intraOpNumThreads: requestedThreads)
            }
            lock.lock()
            guard request == generation else { lock.unlock(); return }
            loading = false
            switch result {
            case .success(let loaded):
                session = loaded
                loadedThreads = loaded.intraOpNumThreads()
                lastAccess = Date()
                ready = true
                lock.unlock()
                onReady?()
            case .failure(let error):
                if case MobileError.Failure(let detail) = error {
                    loadError = detail
                } else {
                    loadError = error.localizedDescription
                }
                lock.unlock()
            }
        }
    }

    /// Release on the inference queue, after any in-flight use of the session.
    public func unload() -> Bool {
        dispatchPrecondition(condition: .onQueue(queue))
        lock.lock()
        defer { lock.unlock() }
        let released = ready || loading
        generation += 1
        ready = false
        loading = false
        loadError = nil
        session = nil
        return released
    }

    public func currentSession() -> BertSession? {
        dispatchPrecondition(condition: .onQueue(queue))
        lastAccess = Date()
        return session
    }

    public func statusJSON() throws -> String {
        lock.lock()
        var status: [String: Any] = [
            "modelId": id,
            "status": ready ? "ready" : "not_ready",
            "isModelReady": ready,
            "isModelLoading": loading
        ]
        status["error"] = loadError
        if ready { status["intraOpNumThreads"] = loadedThreads }
        lock.unlock()
        return String(decoding: try JSONSerialization.data(withJSONObject: status), as: UTF8.self)
    }
}
