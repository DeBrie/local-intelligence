import Foundation
#if canImport(UIKit)
import UIKit
#endif

/// Keep one registration alive while your application wants automatic unloading.
/// Idle sessions are shared across clients in the process.
public final class MemoryPressureMonitor: @unchecked Sendable {
    private let lock = NSLock()
    private let center: NotificationCenter
    private let queue: DispatchQueue
    private let unload: @Sendable () -> Void
    private var observer: NSObjectProtocol?
    private var scheduled = false
    private var stopped = false

    #if canImport(UIKit)
    /// Start observing iOS memory warnings. No model is unloaded during registration.
    @MainActor public convenience init() {
        self.init(center: .default, warning: UIApplication.didReceiveMemoryWarningNotification,
                  queue: DispatchQueue(label: "LocalIntelligence.memory", qos: .utility)) {
            _ = try? Client.call(["op": "unload"], as: Bool.self)
        }
    }
    #endif

    init(center: NotificationCenter, warning: Notification.Name, queue: DispatchQueue,
         unload: @escaping @Sendable () -> Void) {
        self.center = center
        self.queue = queue
        self.unload = unload
        observer = center.addObserver(forName: warning, object: nil, queue: nil) { [weak self] _ in
            self?.schedule()
        }
    }

    private func schedule() {
        lock.lock()
        defer { lock.unlock() }
        guard !stopped && !scheduled else { return }
        scheduled = true
        queue.async { [weak self] in self?.drain() }
    }

    private func drain() {
        lock.lock()
        let active = !stopped
        lock.unlock()
        if active { unload() }
        lock.lock()
        scheduled = false
        lock.unlock()
    }

    /// Discard queued warnings. An unload already in progress may finish.
    public func stop() {
        lock.lock()
        stopped = true
        let token = observer
        observer = nil
        lock.unlock()
        if let token { center.removeObserver(token) }
    }

    deinit { stop() }
}
