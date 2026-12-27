import Foundation
import IOKit

func sample() -> EnergyReading {
    var reading = EnergyReading.system()
    let service = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("AppleSmartBattery"))
    guard service != 0 else { return reading }
    defer { IOObjectRelease(service) }
    func property(_ name: String) -> NSNumber? {
        IORegistryEntryCreateCFProperty(service, name as CFString, kCFAllocatorDefault, 0)?
            .takeRetainedValue() as? NSNumber
    }
    reading.voltageMillivolts = property("Voltage")?.intValue
    reading.currentMilliamps = property("Amperage")?.intValue
    reading.rawCapacity = property("AppleRawCurrentCapacity")?.intValue
    reading.batteryPercent = property("CurrentCapacity")?.intValue
    reading.externalPower = property("ExternalConnected")?.boolValue
    if property("IsCharging")?.boolValue == true { reading.batteryState = "charging" }
    else if let external = reading.externalPower { reading.batteryState = external ? "external" : "unplugged" }
    return reading
}

func benchmark() throws {
    let args = CommandLine.arguments
    guard (5...6).contains(args.count), let baseline = Int(args[3]), let load = Int(args[4]) else {
        throw EnergyBenchmark.Failure.invalidArguments
    }
    let input = Pipe(), output = Pipe()
    let process = Process()
    process.executableURL = URL(fileURLWithPath: args[1])
    process.standardInput = input
    process.standardOutput = output
    let policy = args.count == 6 ? args[5] : nil
    let request: Data
    var probe: (() throws -> Data)?
    if let policy {
        process.arguments = ["--single-pass"]
        guard ["cpu", "metal"].contains(policy) else { throw EnergyBenchmark.Failure.invalidArguments }
        var config: [String: Any] = ["op": "gguf.probe", "modelPath": args[2], "ggufAcceleration": policy]
        let payload = try JSONSerialization.data(withJSONObject: config) + Data([10])
        probe = { try send(payload) }
        config["op"] = "chat"
        config["maxTokens"] = EnergyBenchmark.maxTokens
        config["prompt"] = "List all the integers from 1 through 100 in order, one per line."
        request = try JSONSerialization.data(withJSONObject: config) + Data([10])
    } else {
        request = Data((try EnergyBenchmark.request(model: args[2]) + "\n").utf8)
    }
    try process.run()
    defer {
        if process.isRunning {
            input.fileHandleForWriting.closeFile()
            process.waitUntilExit()
        }
    }
    var chip = [CChar](repeating: 0, count: 128)
    var length = chip.count
    let hardware = sysctlbyname("machdep.cpu.brand_string", &chip, &length, nil, 0) == 0
        ? String(cString: chip) : "unknown"
    func send(_ request: Data) throws -> Data {
        try autoreleasepool {
            try input.fileHandleForWriting.write(contentsOf: request)
            var line = Data()
            while line.last != 10 {
                let chunk = output.fileHandleForReading.availableData
                guard !chunk.isEmpty, line.count < 65536 else { throw EnergyBenchmark.Failure.noResponse }
                line.append(chunk)
            }
            return line
        }
    }
    let report = try EnergyBenchmark.run(environment: "macOS-host", hardware: hardware,
        baseline: baseline, load: load, ggufPolicy: policy, probe: probe, read: sample) {
            try send(request)
        }
    input.fileHandleForWriting.closeFile()
    process.waitUntilExit()
    guard process.terminationStatus == 0 else { throw EnergyBenchmark.Failure.noResponse }
    print(try report.json())
}

do {
    try benchmark()
} catch {
    FileHandle.standardError.write(Data("Energy benchmark failed: \(error)\n".utf8))
    exit(1)
}
