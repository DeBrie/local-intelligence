// Shared by iOS XCTest and benchmarks/energy/apple/main.swift.
import Foundation

struct EnergyReading: Codable {
    let thermal: String
    let lowPowerMode: Bool?
    var batteryPercent: Int?
    var batteryState: String?
    var externalPower: Bool?
    var voltageMillivolts: Int?
    var currentMilliamps: Int?
    var rawCapacity: Int?

    static func system() -> EnergyReading {
        let info = ProcessInfo.processInfo
        let thermal: String
        switch info.thermalState {
        case .nominal: thermal = "nominal"
        case .fair: thermal = "fair"
        case .serious: thermal = "serious"
        case .critical: thermal = "critical"
        @unknown default: thermal = "unknown"
        }
        return EnergyReading(thermal: thermal, lowPowerMode: info.isLowPowerModeEnabled)
    }

    var stopReason: String? {
        if thermal == "critical" || thermal == "serious" { return "thermal-" + thermal }
        if let level = batteryPercent, level <= 10 { return "low-battery" }
        return nil
    }

    // Only meaningful during discharge. IOKit readings cover the entire Mac.
    var dischargeWatts: Double? {
        guard externalPower == false, batteryState == "unplugged",
              let mv = voltageMillivolts, let ma = currentMilliamps,
              (1...100_000).contains(mv), (-100_000 ..< 0).contains(ma) else { return nil }
        return -Double(ma) * Double(mv) / 1_000_000
    }
}

struct EnergySample: Codable {
    let seconds: Double
    let completed: Int
    let reading: EnergyReading
}

struct EnergyPhase: Codable {
    let name: String
    let requestedSeconds: Int
    let samples: [EnergySample]
    var durationSeconds: Double { samples.last?.seconds ?? 0 }
    var stopReason: String? { samples.last?.reading.stopReason }

    // Trapezoidal integral over a single uninterrupted discharging phase.
    var dischargeWh: Double? {
        // The battery gauge can repeat one snapshot for an entire short run.
        guard durationSeconds >= 30, stopReason == nil, let first = samples.first?.reading,
              samples.dropFirst().contains(where: {
                  $0.reading.voltageMillivolts != first.voltageMillivolts ||
                  $0.reading.currentMilliamps != first.currentMilliamps ||
                  $0.reading.rawCapacity != first.rawCapacity
              }) else { return nil }
        var result = 0.0
        for (start, end) in zip(samples, samples.dropFirst()) {
            guard let a = start.reading.dischargeWatts, let b = end.reading.dischargeWatts else { return nil }
            result += (end.seconds - start.seconds) * (a + b) / 7200
        }
        return result
    }
}

struct EnergyPlacement: Codable {
    let provider: String
    let offloadedLayers: Int
    let fallbackReason: String?

    func matches(_ policy: String) -> Bool {
        guard policy == "auto" || (provider == policy && fallbackReason == nil) else { return false }
        switch provider {
        case "cpu": return offloadedLayers == 0
        case "metal": return offloadedLayers > 0
        default: return false
        }
    }
}

struct EnergyChatCall: Codable {
    let latencyMs: Double
    let outputBytes: Int
    // The Mac JSONL driver only reports the complete response.
    var firstVisibleDeltaMs: Double?
    var generatedTokens: Int?
    var firstTokenMs: Double?
    var decodeMs: Double?
}

struct EnergyReport: Codable {
    let environment: String
    let hardware: String
    let os: String
    let started: String
    let workload: String
    let policy: String?
    let placement: EnergyPlacement?
    let probeMs: Double?
    let maxTokens: Int?
    let warmup: EnergyChatCall?
    let requests: [EnergyChatCall]?
    let phases: [EnergyPhase]
    let status: String
    let completed: Int
    let loadSeconds: Double
    let coldMs: Double?
    let p50Ms: Double?
    let p95Ms: Double?
    let callsPerSecond: Double?
    let baselineSystemWatts: Double?
    let loadSystemWatts: Double?
    let loadSystemWh: Double?
    var modelSha256: String?
    var prompt: String?
    var loadMs: Double?
    var peakResidentBytes: Int?

    func json() throws -> String {
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        return String(decoding: try encoder.encode(self), as: UTF8.self)
    }
}

enum EnergyBenchmark {
    enum Failure: Error {
        case invalidDuration, invalidEmbedding, noResponse, invalidArguments, unexpectedPlacement, emptyReply
    }
    static let maxTokens = 64
    static let prompt = "List all the integers from 1 through 100 in order, one per line."

    static func request(model: String) throws -> String {
        let payload: [String: Any] = [
            "op": "embed", "modelPath": model, "intraOpNumThreads": 2, "acceleration": "cpu",
            "text": "The local train departs from platform four at half past six. Bicycles travel free on Sundays."
        ]
        return String(decoding: try JSONSerialization.data(withJSONObject: payload), as: UTF8.self)
    }

    static func percentile(_ sorted: [Double], _ p: Double) -> Double? {
        sorted.isEmpty ? nil : sorted[Int(ceil(Double(sorted.count) * p)) - 1]
    }

    static func run(environment: String, hardware: String, baseline: Int, load: Int,
                    ggufPolicy: String? = nil, probe: (() throws -> Data)? = nil,
                    streamChat: (() throws -> EnergyChatCall)? = nil,
                    read: () -> EnergyReading, infer: () throws -> Data) throws -> EnergyReport {
        guard (1...120).contains(baseline), (1...600).contains(load) else { throw Failure.invalidDuration }
        let started = ISO8601DateFormatter().string(from: Date())
        var timings = [Double]()
        var coldMs: Double?
        var placement: EnergyPlacement?
        var probeMs: Double?
        var warmup: EnergyChatCall?
        var requests = [EnergyChatCall]()
        func clock() -> Double { Double(DispatchTime.now().uptimeNanoseconds) / 1e9 }
        func call(warming: Bool = false) throws -> Double {
            if let streamChat {
                guard ggufPolicy != nil else { throw Failure.invalidArguments }
                let call = try streamChat()
                if warming { warmup = call } else { requests.append(call) }
                return call.latencyMs
            }
            let start = clock()
            let output = try infer()
            let elapsed = (clock() - start) * 1000
            if ggufPolicy != nil {
                let text = try JSONDecoder().decode(String.self, from: output)
                guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { throw Failure.emptyReply }
                let call = EnergyChatCall(latencyMs: elapsed, outputBytes: text.utf8.count)
                if warming { warmup = call } else { requests.append(call) }
            } else {
                let values = try JSONDecoder().decode([Float].self, from: output)
                guard values.count == 384, values.allSatisfy(\.isFinite) else { throw Failure.invalidEmbedding }
            }
            return elapsed
        }
        func measure(_ name: String, _ seconds: Int, active: Bool) throws -> EnergyPhase {
            let start = clock()
            var samples = [EnergySample]()
            while true {
                let elapsed = clock() - start
                samples.append(EnergySample(seconds: elapsed, completed: timings.count, reading: read()))
                if elapsed >= Double(seconds) || samples.last?.reading.stopReason != nil { break }
                let boundary = min(Double(seconds), elapsed + 1)
                if active {
                    while clock() - start < boundary {
                        timings.append(try call())
                    }
                } else {
                    Thread.sleep(forTimeInterval: max(0, start + boundary - clock()))
                }
            }
            return EnergyPhase(name: name, requestedSeconds: seconds, samples: samples)
        }
        let idle = try measure("baseline", baseline, active: false)
        var phases = [idle]
        if idle.stopReason == nil {
            if let policy = ggufPolicy {
                guard let probe else { throw Failure.invalidArguments }
                let start = clock()
                let result = try probe()
                probeMs = (clock() - start) * 1000
                let actual = try JSONDecoder().decode(EnergyPlacement.self, from: result)
                guard actual.matches(policy) else { throw Failure.unexpectedPlacement }
                placement = actual
                let afterProbe = read()
                if afterProbe.stopReason != nil {
                    phases.append(EnergyPhase(name: "load", requestedSeconds: load,
                        samples: [EnergySample(seconds: 0, completed: 0, reading: afterProbe)]))
                } else {
                    _ = try call(warming: true)
                }
            } else {
                coldMs = try call()
            }
            if phases.last?.stopReason == nil {
                phases.append(try measure("load", load, active: true))
            }
        }
        let active = phases.first { $0.name == "load" }
        let duration = active?.durationSeconds ?? 0
        timings.sort()
        func systemWatts(_ phase: EnergyPhase?) -> Double? {
            guard let phase, let wh = phase.dischargeWh, phase.durationSeconds > 0 else { return nil }
            return wh * 3600 / phase.durationSeconds
        }
        return EnergyReport(
            environment: environment, hardware: hardware, os: ProcessInfo.processInfo.operatingSystemVersionString,
            started: started, workload: streamChat != nil ? "gguf" :
                (ggufPolicy == nil ? "MiniLM embed CPU, 2 intra-op threads, serial" : "GGUF chat, serial"),
            policy: ggufPolicy, placement: placement, probeMs: probeMs, maxTokens: ggufPolicy == nil ? nil : maxTokens,
            warmup: warmup, requests: ggufPolicy == nil ? nil : requests, phases: phases,
            status: phases.last?.stopReason ?? "complete", completed: timings.count,
            loadSeconds: duration, coldMs: coldMs, p50Ms: percentile(timings, 0.5), p95Ms: percentile(timings, 0.95),
            callsPerSecond: timings.isEmpty ? nil : Double(timings.count) / duration,
            baselineSystemWatts: systemWatts(idle), loadSystemWatts: systemWatts(active), loadSystemWh: active?.dischargeWh)
    }
}
