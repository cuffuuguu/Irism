// Run by build.sh on Apple Silicon using the same declarations as Studio.
import Foundation

func testBridge(_ source: String, _ destination: String) {
    precondition(!FileManager.default.fileExists(atPath: destination))
    guard let handle = source.withCString({ gw_open($0, false) }) else {
        fatalError("Cannot read the Windows fixture")
    }
    defer { gw_drop(handle) }
    let w = Int(gw_info(handle, 0)), h = Int(gw_info(handle, 1))
    precondition(w == 336 && h == 432 && gw_info(handle, 2) == 7)
    let n = w * h * 4
    func pixels(_ ref: UnsafeMutableRawPointer) -> Data {
        guard let bytes = gw_pixels(ref) else { fatalError("Missing RGBA data") }
        return Data(bytes: bytes, count: n)
    }
    let original = pixels(handle)
    precondition(gw_begin(handle, 15, 15, 0.25, 0, 16, 0x137560, 255))
    precondition(gw_snapshot(handle) == nil)
    for j in 1...80 { gw_move(handle, 15 + Float(j), 15, 0.2 + Float(j) * 0.01) }
    precondition(gw_action(handle, 0, 0))
    let changed = pixels(handle)
    precondition(changed != original)
    precondition(gw_action(handle, 2, 0) && pixels(handle) == original)
    precondition(gw_action(handle, 3, 0) && pixels(handle) == changed)
    guard let snapshot = gw_snapshot(handle) else { fatalError("Missing snapshot") }
    precondition(destination.withCString { gw_write_and_release(snapshot, $0, false) })
    guard let opened = destination.withCString({ gw_open($0, false) }) else {
        fatalError("Cannot reopen the return file")
    }
    defer { gw_drop(opened) }
    for k: UInt32 in [0, 1, 2, 3, 5] { precondition(gw_info(opened, k) == gw_info(handle, k)) }
    precondition(pixels(opened) == changed)
    print("PASS  Windows → Swift → IRSP, layers, pressure, undo, redo and RGBA comparison")
}

precondition(CommandLine.arguments.count == 3)
testBridge(CommandLine.arguments[1], CommandLine.arguments[2])
