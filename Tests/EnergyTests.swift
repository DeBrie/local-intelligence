import Foundation
import LocalIntelligence
import UIKit
import XCTest

private struct EnergyConfig: Decodable, Sendable {
    let target: String
    let baseline: Int
    let load: Int
}

private func hardwareName() -> String {
    var info = utsname()
    guard uname(&info) == 0 else { return "unknown" }
    return withUnsafeBytes(of: &info.machine) { String(decoding: $0.prefix { $0 != 0 }, as: UTF8.self) }
}

@MainActor private func deviceReading() -> EnergyReading {
    #if targetEnvironment(simulator)
    return EnergyReading(thermal: "unavailable", lowPowerMode: nil)
    #else
    var reading = EnergyReading.system()
    let device = UIDevice.current
    if device.batteryLevel >= 0 {
        reading.batteryPercent = Int((device.batteryLevel * 100).rounded())
    }
    switch device.batteryState {
    case .charging: reading.batteryState = "charging"
    case .full: reading.batteryState = "full"
    case .unplugged: reading.batteryState = "unplugged"
    default: reading.batteryState = "unknown"
    }
    return reading
    #endif
}

final class EnergyTests: XCTestCase {
    @MainActor func testSustainedEmbedding() async throws {
        guard let configPath = Bundle.module.url(forResource: "run", withExtension: "json",
                                                  subdirectory: "EnergyFixture") else {
            throw XCTSkip("Opt in with benchmarks/energy/apple/ios.sh")
        }
        let config = try JSONDecoder().decode(EnergyConfig.self, from: Data(contentsOf: configPath))
        #if targetEnvironment(simulator)
        guard config.target == "simulator" else { return XCTFail("Physical device run requested on a simulator") }
        let environment = "iOS-simulator"
        #else
        guard config.target == "device" else { return XCTFail("Physical device run requires explicit opt-in") }
        let environment = "iOS-device"
        let previous = UIDevice.current.isBatteryMonitoringEnabled
        UIDevice.current.isBatteryMonitoringEnabled = true
        defer { UIDevice.current.isBatteryMonitoringEnabled = previous }
        #endif

        let model = configPath.deletingLastPathComponent().appendingPathComponent("minilm").path
        let request = try EnergyBenchmark.request(model: model)
        // Keep inference and sleeps off the UI thread, sample UIKit exclusively on the main queue.
        let report = try await Task.detached {
            try EnergyBenchmark.run(environment: environment, hardware: hardwareName(),
                                    baseline: config.baseline, load: config.load,
                                    read: { DispatchQueue.main.sync { deviceReading() } }) {
                try autoreleasepool { Data(try execute(request: request).utf8) }
            }
        }.value
        let json = try report.json()
        let attachment = XCTAttachment(data: Data(json.utf8), uniformTypeIdentifier: "public.json")
        attachment.name = "apple-energy.json"
        attachment.lifetime = .keepAlways
        add(attachment)
        print("LI_APPLE_ENERGY " + json)
        XCTAssertEqual(report.status, "complete", "Run stopped for thermal or battery protection")
        XCTAssertGreaterThan(report.completed, 0)
        #if targetEnvironment(simulator)
        XCTAssertNil(report.phases.first?.samples.first?.reading.batteryPercent)
        XCTAssertNil(report.loadSystemWatts)
        #endif
    }

    func testThermalStopPreventsInference() throws {
        let report = try EnergyBenchmark.run(environment: "fixture", hardware: "test",
            baseline: 1, load: 1, read: { EnergyReading(thermal: "serious", lowPowerMode: false) }) {
                XCTFail("Should stop before inference")
                return Data()
            }
        XCTAssertEqual(report.status, "thermal-serious")
        XCTAssertEqual(report.completed, 0)
        XCTAssertNil(report.loadSystemWh)
        XCTAssertNil(report.p95Ms)
        XCTAssertEqual(EnergyReading(thermal: "nominal", lowPowerMode: false, batteryPercent: 10).stopReason,
                       "low-battery")
        XCTAssertEqual(EnergyBenchmark.percentile([1, 2, 3], 0.95), 3)
    }

    func testPowerRequiresContinuousDischarge() throws {
        let normal = EnergyReading(thermal: "nominal", lowPowerMode: false, batteryPercent: 80,
                                   batteryState: "unplugged", externalPower: false,
                                   voltageMillivolts: 12_000, currentMilliamps: -2_000)
        var updated = normal
        updated.currentMilliamps = -1_000
        var plugged = updated
        plugged.externalPower = true
        func phase(_ last: EnergyReading) -> EnergyPhase {
            EnergyPhase(name: "load", requestedSeconds: 30, samples: [
                EnergySample(seconds: 0, completed: 0, reading: normal),
                EnergySample(seconds: 30, completed: 42, reading: last)
            ])
        }
        XCTAssertEqual(try XCTUnwrap(phase(updated).dischargeWh), 0.15, accuracy: 1e-8)
        XCTAssertNil(phase(normal).dischargeWh)
        XCTAssertNil(phase(plugged).dischargeWh)
    }
}
