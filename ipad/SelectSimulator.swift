// Host-only utility. Parse simctl JSON, avoiding assumptions about model names or display locale.
import Foundation

struct Inventory: Decodable {
    struct Device: Decodable {
        let udid, name, state: String
        let deviceTypeIdentifier: String?
        let isAvailable: Bool?
    }
    let devices: [String: [Device]]
}

do {
    let inventory = try JSONDecoder().decode(Inventory.self, from: FileHandle.standardInput.readDataToEndOfFile())
    let requested = ProcessInfo.processInfo.environment["IRISM_IPAD_UDID"] ?? ""
    var options: [(Int, String, Inventory.Device)] = []
    for (runtime, devices) in inventory.devices {
        guard let suffix = runtime.components(separatedBy: ".iOS-").last, suffix != runtime,
              let major = Int(suffix.prefix { $0 != "-" }), major >= 16 else { continue }
        for device in devices {
            let isPad = device.deviceTypeIdentifier?.contains(".iPad") ?? device.name.hasPrefix("iPad")
            guard isPad, device.isAvailable != false, device.state == "Booted" || device.state == "Shutdown",
                  requested.isEmpty || device.udid.caseInsensitiveCompare(requested) == .orderedSame else { continue }
            options.append((device.state == "Booted" ? 1 : 0, suffix, device))
        }
    }
    options.sort { lhs, rhs in
        if lhs.0 != rhs.0 { return lhs.0 > rhs.0 }
        if lhs.1 != rhs.1 { return lhs.1.compare(rhs.1, options: .numeric) == .orderedDescending }
        return lhs.2.udid < rhs.2.udid
    }
    guard let (_, version, chosen) = options.first else {
        fputs("No matching iPad simulator (iOS 16+). Check IRISM_IPAD_UDID or create one in Xcode > Devices and Simulators.\n", stderr)
        exit(1)
    }
    fputs("iPad Simulator: \(chosen.name), iOS \(version), \(chosen.state)\n", stderr)
    print(chosen.udid)
} catch {
    fputs("Cannot read simctl device inventory: \(error)\n", stderr)
    exit(1)
}
