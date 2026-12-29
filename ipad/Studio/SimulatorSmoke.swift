#if IRISM_SMOKE && targetEnvironment(simulator)
import UIKit

/// Compiled solely for the smoke bundle. No synthetic Pencil events are claimed.
@MainActor
enum SimulatorSmoke {
    private static var started = false
    private struct Failure: Error, CustomStringConvertible {
        let description: String
        init(_ message: String) { description = message }
    }
    private static func check(_ ok: Bool, _ reason: String) throws {
        if !ok { throw Failure(reason) }
    }

    static func start(_ doc: Drawing) {
        guard !started, let token = ProcessInfo.processInfo.environment["IRISM_RUN"],
              UUID(uuidString: token) != nil else { return }
        started = true
        let base = FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0]
        let folder = base.appendingPathComponent(token, isDirectory: true)
        let result = folder.appendingPathComponent("result.txt")
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.5) {
            do {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
                let detail = try run(doc, folder)
                doc.status = "驗證通過"
                try "PASS \(token)\n\(detail)\n".write(to: result, atomically: true, encoding: .utf8)
            } catch {
                doc.status = "驗證失敗"
                NSLog("Irism smoke failed: %@", String(describing: error))
                try? "FAIL \(token)\n\(error)\n".write(to: result, atomically: true, encoding: .utf8)
            }
        }
    }

    private static func pixels(_ core: UnsafeMutableRawPointer) throws -> Data {
        guard let ptr = gw_pixels(core) else { throw Failure("gw_pixels") }
        return Data(bytes: ptr, count: Int(gw_info(core, 0)) * Int(gw_info(core, 1)) * 4)
    }

    private static func write(_ core: UnsafeMutableRawPointer, _ url: URL, png: Bool = false) throws {
        guard let snapshot = gw_snapshot(core) else { throw Failure("snapshot") }
        try check(url.path.withCString { gw_write_and_release(snapshot, $0, png) }, "write \(url.lastPathComponent)")
    }

    private static func roundTrip(_ core: UnsafeMutableRawPointer, _ url: URL) throws {
        try write(core, url)
        guard let next = url.path.withCString({ gw_open($0, false) }) else { throw Failure("reopen \(url.lastPathComponent)") }
        defer { gw_drop(next) }
        for key: UInt32 in [0, 1, 2, 3, 5] {
            try check(gw_info(core, key) == gw_info(next, key), "metadata \(key)")
        }
        let before = try pixels(core)
        let after = try pixels(next)
        try check(before == after, "reopened pixels")
    }

    private static func run(_ doc: Drawing, _ folder: URL) throws -> String {
        guard let pad = doc.pad, pad.window != nil, !pad.bounds.isEmpty else { throw Failure("UIKit canvas not mounted") }
        try check(UIDevice.current.userInterfaceIdiom == .pad, "expected iPad")
        try check(doc.width == 192 && doc.height == 128 && doc.layers == 3, "canvas")
        let core = doc.core
        let blank = try pixels(core)
        doc.action(4, 1)
        try check(doc.active == 1, "layer selection")
        try check(gw_begin(core, 16, 64, 0.2, 0, 24, 0x18a25c, 255), "begin")
        for i in 1...150 {
            gw_move(core, Float(i + 16), 64, Float(i) / 200 + 0.2)
        }
        doc.action(0)
        let ink = try pixels(core)
        let offset = 4 * (64 * 192 + 154)
        try check(ink != blank && Array(ink[offset..<(offset + 4)]) == [24, 162, 92, 255], "ink")
        doc.action(2)
        try check(try pixels(core) == blank, "undo")
        doc.action(3)
        try check(try pixels(core) == ink, "redo")
        doc.action(5)
        try check(!doc.visible, "hide")
        try check(try pixels(core) == blank, "hidden composite")
        doc.action(5)
        try check(try pixels(core) == ink, "show")
        try roundTrip(core, folder.appendingPathComponent("作畫.irsp"))
        let png = folder.appendingPathComponent("試筆.png")
        try write(core, png, png: true)
        let image = UIImage(contentsOfFile: png.path)?.cgImage
        try check(image?.width == doc.width && image?.height == doc.height, "PNG dimensions")
        let view = UIGraphicsImageRenderer(bounds: pad.bounds).image { _ in pad.draw(pad.bounds) }
        guard let data = view.pngData() else { throw Failure("UIKit image") }
        try data.write(to: folder.appendingPathComponent("canvas.png"), options: .atomic)

        let input = folder.appendingPathComponent("input.irsp")
        if ProcessInfo.processInfo.environment["IRISM_CARD"] == "1" {
            guard let card = input.path.withCString({ gw_open($0, false) }) else { throw Failure("Windows test card") }
            defer { gw_drop(card) }
            try roundTrip(card, folder.appendingPathComponent("returned.irsp"))
            return "UIKit, ink, history, layers, IRSP, PNG, Windows card"
        }
        return "UIKit, ink, history, layers, IRSP, PNG; Windows card skipped"
    }
}
#endif
