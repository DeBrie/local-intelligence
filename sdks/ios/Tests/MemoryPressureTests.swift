import XCTest
@testable import LocalIntelligence

final class MemoryPressureTests: XCTestCase {
    private let center = NotificationCenter()
    private let warning = Notification.Name("memoryWarning")
    private let queue = DispatchQueue(label: "memory.test")

    func testBurstCoalescesAndLaterWarningsRunAgain() {
        let releases = expectation(description: "one release per burst")
        releases.expectedFulfillmentCount = 2
        releases.assertForOverFulfill = true
        let worker = queue
        let monitor = MemoryPressureMonitor(center: center, warning: warning, queue: worker) {
            dispatchPrecondition(condition: .onQueue(worker))
            releases.fulfill()
        }
        worker.suspend()
        for _ in 0..<20 { center.post(name: warning, object: nil) }
        worker.resume()
        worker.sync {}
        center.post(name: warning, object: nil)
        worker.sync {}
        monitor.stop()
        wait(for: [releases], timeout: 1)
    }

    func testStopCancelsPendingWorkAndRemovesRegistration() {
        let monitor = MemoryPressureMonitor(center: center, warning: warning, queue: queue) {
            XCTFail("Unloaded after stop")
        }
        center.post(name: Notification.Name("other"), object: nil)
        queue.sync {}
        queue.suspend()
        center.post(name: warning, object: nil)
        monitor.stop()
        monitor.stop()
        queue.resume()
        center.post(name: warning, object: nil)
        queue.sync {}
    }

    func testDroppingMonitorStopsObservation() {
        weak var observed: MemoryPressureMonitor?
        do {
            let monitor = MemoryPressureMonitor(center: center, warning: warning, queue: queue) {
                XCTFail("Unloaded after deinit")
            }
            observed = monitor
        }
        XCTAssertNil(observed)
        center.post(name: warning, object: nil)
        queue.sync {}
    }
}
