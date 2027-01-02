import CryptoKit
import Foundation
import LocalIntelligence
import UIKit
import XCTest

private struct EnergyConfig: Decodable, Sendable {
    let target: String
    let baseline: Int
    let load: Int
    let policy: String?
    let modelSha256: String?
}

// Rust invokes the listener synchronously. A delta can span multiple tokens.
private final class EnergyListener: DeltaListener, @unchecked Sendable {
    private let start = DispatchTime.now().uptimeNanoseconds
    private var firstVisible: Double?
    private var text = ""
    private var elapsedMs: Double { Double(DispatchTime.now().uptimeNanoseconds - start) / 1e6 }

    func onDelta(delta: String) -> Bool {
        if firstVisible == nil && !delta.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            firstVisible = elapsedMs
        }
        text += delta
        return true
    }

    static func measure(_ run: (EnergyListener) throws -> String) throws -> EnergyChatCall {
        struct Reply: Decodable {
            let text: String
            let generatedTokens: Int
            let firstTokenMs, decodeMs: Double
        }
        let listener = EnergyListener()
        let raw = try run(listener)
        let elapsed = listener.elapsedMs
        let reply = try JSONDecoder().decode(Reply.self, from: Data(raw.utf8))
        guard let visible = listener.firstVisible, listener.text == reply.text,
              (1...EnergyBenchmark.maxTokens).contains(reply.generatedTokens),
              reply.firstTokenMs > 0, reply.firstTokenMs <= visible,
              (reply.generatedTokens == 1 ? reply.decodeMs == 0 : reply.decodeMs > 0),
              reply.firstTokenMs + reply.decodeMs <= elapsed else {
            throw EnergyBenchmark.Failure.noResponse
        }
        return EnergyChatCall(latencyMs: elapsed, outputBytes: reply.text.utf8.count,
            firstVisibleDeltaMs: visible, generatedTokens: reply.generatedTokens,
            firstTokenMs: reply.firstTokenMs, decodeMs: reply.decodeMs)
    }
}

private func digest(_ url: URL) throws -> String {
    let file = try FileHandle(forReadingFrom: url)
    defer { try? file.close() }
    var hash = SHA256()
    while let chunk = try file.read(upToCount: 1 << 20), !chunk.isEmpty {
        hash.update(data: chunk)
    }
    return hash.finalize().map { String(format: "%02x", $0) }.joined()
}

private func runEnergyTest(_ config: EnergyConfig, fixture: URL, environment: String) throws -> EnergyReport {
    let read = { DispatchQueue.main.sync { deviceReading() } }
    guard let policy = config.policy else {
        let request = try EnergyBenchmark.request(model: fixture.appendingPathComponent("minilm").path)
        return try EnergyBenchmark.run(environment: environment, hardware: hardwareName(),
            baseline: config.baseline, load: config.load, read: read) {
                try autoreleasepool { Data(try execute(request: request).utf8) }
            }
    }
    let file = fixture.appendingPathComponent("model.gguf")
    guard ["cpu", "metal", "auto"].contains(policy), try digest(file) == config.modelSha256 else {
        throw EnergyBenchmark.Failure.invalidArguments
    }
    var args: [String: Any] = ["op": "gguf.probe", "modelPath": file.path, "ggufAcceleration": policy]
    let probe = String(decoding: try JSONSerialization.data(withJSONObject: args), as: UTF8.self)
    args["op"] = "gguf.benchmark"
    args["maxTokens"] = EnergyBenchmark.maxTokens
    args["prompt"] = EnergyBenchmark.prompt
    let request = String(decoding: try JSONSerialization.data(withJSONObject: args), as: UTF8.self)
    // Keep model loading separate from generation, even on a repeated test invocation.
    _ = try execute(request: #"{"op":"unload"}"#)
    defer { _ = try? execute(request: #"{"op":"unload"}"#) }
    var report = try EnergyBenchmark.run(environment: environment, hardware: hardwareName(),
        baseline: config.baseline, load: config.load, ggufPolicy: policy,
        probe: { Data(try execute(request: probe).utf8) },
        streamChat: {
            try autoreleasepool {
                try EnergyListener.measure { try stream(request: request, listener: $0) }
            }
        }, read: read, infer: { throw EnergyBenchmark.Failure.invalidArguments })
    report.modelSha256 = config.modelSha256
    report.prompt = EnergyBenchmark.prompt
    report.loadMs = report.probeMs
    var usage = rusage()
    if getrusage(RUSAGE_SELF, &usage) == 0 && usage.ru_maxrss > 0 {
        report.peakResidentBytes = usage.ru_maxrss
    }
    return report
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
    @MainActor func testSustainedInference() async throws {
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

        // Keep inference and sleeps off the UI thread, sample UIKit exclusively on the main queue.
        let report = try await Task.detached {
            try runEnergyTest(config, fixture: configPath.deletingLastPathComponent(), environment: environment)
        }.value
        let json = try report.json()
        let attachment = XCTAttachment(data: Data(json.utf8), uniformTypeIdentifier: "public.json")
        attachment.name = "apple-energy.json"
        attachment.lifetime = .keepAlways
        add(attachment)
        // Long sustained runs can exceed the XCTest log line limit.
        let payload = Data(json.utf8)
        for offset in stride(from: 0, to: payload.count, by: 2048) {
            let part = payload[offset..<min(offset + 2048, payload.count)]
            print("LI_APPLE_ENERGY \(offset) \(part.base64EncodedString())")
        }
        XCTAssertEqual(report.status, "complete", "Run stopped for thermal or battery protection")
        XCTAssertGreaterThan(report.completed, 0)
        #if targetEnvironment(simulator)
        XCTAssertNil(report.phases.first?.samples.first?.reading.batteryPercent)
        XCTAssertNil(report.loadSystemWatts)
        #endif
    }

    func testVisibleTextAndNativeTokenCounts() throws {
        let call = try EnergyListener.measure { listener in
            _ = listener.onDelta(delta: " ")
            Thread.sleep(forTimeInterval: 0.001)
            _ = listener.onDelta(delta: "12")
            return #"{"text":" 12","generatedTokens":1,"firstTokenMs":0.001,"decodeMs":0}"#
        }
        XCTAssertEqual(call.generatedTokens, 1)
        XCTAssertEqual(call.outputBytes, 3)
        XCTAssertLessThanOrEqual(try XCTUnwrap(call.firstVisibleDeltaMs), call.latencyMs)
        XCTAssertThrowsError(try EnergyListener.measure { listener in
            _ = listener.onDelta(delta: " ")
            return #"{"text":" ","generatedTokens":1,"firstTokenMs":0.001,"decodeMs":0}"#
        })
    }

    func testPlacementAndStrictFallback() {
        let fallback = EnergyPlacement(provider: "cpu", offloadedLayers: 0, fallbackReason: "unavailable")
        XCTAssertTrue(fallback.matches("auto"))
        XCTAssertFalse(fallback.matches("cpu"))
        XCTAssertFalse(fallback.matches("metal"))
        XCTAssertTrue(EnergyPlacement(provider: "metal", offloadedLayers: 1, fallbackReason: nil).matches("metal"))
        XCTAssertFalse(EnergyPlacement(provider: "metal", offloadedLayers: 0, fallbackReason: nil).matches("auto"))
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
