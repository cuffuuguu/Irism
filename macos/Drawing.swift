import Foundation
import Darwin
import CoreGraphics

/// A live Rust session belongs to the main thread. Only a detached snapshot
/// may cross over to the serial writer, which consumes it exactly once.
final class Drawing {
    enum Tip: UInt32, CaseIterable {
        case ink, pencil, eraser, glaze, smudge, blur
        case gPen = 10, maru, rough, graphite, mechanical, fine, airbrush, wash, gouache, flat
        case bodyRound = 148, filbert, bristle, transparentWash, bloom, sediment
        var title: String {
            switch self {
            case .ink: return L10n.t("墨筆")
            case .pencil: return L10n.t("鉛筆")
            case .eraser: return L10n.t("橡皮擦")
            case .glaze: return L10n.t("藏色筆")
            case .smudge: return L10n.t("塗抹")
            case .blur: return L10n.t("模糊")
            case .gPen: return L10n.t("G 筆")
            case .maru: return L10n.t("圓筆")
            case .rough: return L10n.t("粗糙沾水筆")
            case .graphite: return L10n.t("2B 鉛筆")
            case .mechanical: return L10n.t("自動鉛筆")
            case .fine: return L10n.t("代針筆")
            case .airbrush: return L10n.t("柔邊噴槍")
            case .wash: return L10n.t("濕潤水彩")
            case .gouache: return L10n.t("乾筆不透明水彩")
            case .flat: return L10n.t("厚塗平筆")
            case .bodyRound: return L10n.t("圓頭筆")
            case .filbert: return L10n.t("榛形筆")
            case .bristle: return L10n.t("鬃毛筆")
            case .transparentWash: return L10n.t("透明水彩")
            case .bloom: return L10n.t("暈染水彩")
            case .sediment: return L10n.t("顆粒水彩")
            }
        }
    }
    enum Action: UInt32 { case end, cancel, undo, redo, select, toggle }
    enum Edit: UInt32 {
        case add = 10, duplicate, remove, up, down, opacity, lockAlpha, lock, reference, clip
        case deselect = 20, all, invert, expand, feather, fill, flipX, flipY, rotate, scale, blend
        case combine = 40, tolerance, sample, stabilizer, flow
    }
    struct Tool: RawRepresentable, Hashable {
        let rawValue: UInt32
        private init(_ id: UInt32) { rawValue = id }
        init?(rawValue: UInt32) {
            guard rawValue <= 30, rawValue != 26 else { return nil }
            self.rawValue = rawValue
        }
        static let smartCleanup = Tool(25)
        static let brush = Tool(0), rectangle = Tool(1), ellipse = Tool(2), lasso = Tool(3)
        static let wand = Tool(4), bucket = Tool(5), translate = Tool(6), dropper = Tool(7)
        static let allCases: [Tool] = [.brush, .rectangle, .ellipse, .lasso, .wand, .bucket, .translate, .dropper]
        var extended: Bool { rawValue >= 8 }
        var liquid: Bool {(16...19).contains(rawValue)}
        @MainActor var title: String {
            if extended { return MacTools.name(rawValue) }
            return [L10n.t("畫筆"), L10n.t("矩形選取"), L10n.t("橢圓選取"), L10n.t("套索"), L10n.t("魔術棒"), L10n.t("填色"), L10n.t("移動"), L10n.t("滴管")][Int(rawValue)]
        }
        var selects: Bool { self == .rectangle || self == .ellipse || self == .lasso || self == .wand }
    }
    enum Phase: UInt32 { case begin, move, commit, cancel }
    private let handle: UnsafeMutableRawPointer
    var paletteSession: UnsafeMutableRawPointer { handle }
    struct NativeDestination: Sendable {
        let url: URL
        let length: UInt64
        let checksum: UInt32
        let conflict: Bool
        init(_ url: URL, revision: IrismFileRevision = IrismFileRevision(), conflict: Bool = false) {
            self.url = url
            self.length = revision.length
            self.checksum = revision.checksum
            self.conflict = conflict
        }
    }
    private(set) var destination: NativeDestination?
    private var savedRevision: Int
    private var savedLayer: Int
    private var savedPage: Int
    private(set) var drawing = false
    private(set) var name: String
    var tip: Tip = .ink
    private(set) var extraTip: UInt32?
    var brushID: UInt32 { extraTip ?? tip.rawValue }
    func defaultDiameter(_ id: UInt32) -> Int {
        if id < 6 { return [16, 12, 32, 72, 48, 48][Int(id)] }
        return id >= 10 ? max(1, min(2048, info(id + 490))) : 16
    }
    func setBrush(_ id: UInt32) {
        if let native = Tip(rawValue: id) {
            extraTip = nil
            tip = native
        } else if id >= 20 && Int(id - 20) < info(17) {
            extraTip = id
            tip = .ink
        }
    }
    func loadBrushes(_ url: URL) -> Bool {
        guard !drawing, url.isFileURL, ["irbrush","irbrushset"].contains(url.pathExtension.lowercased()),
              url.path.withCString({ iw_load_brushes(handle, $0) }) else { return false }
        setBrush(20)
        return true
    }
    func extraName(_ id: UInt32) -> String {
        guard id >= 20 && id < 148 else { return Tip(rawValue: id)?.title ?? "" }
        return "\(id - 19)  " + brushName(id)
    }
    func brushName(_ id: UInt32) -> String {
        var bytes = [UInt8](repeating: 0, count: 1024)
        let count = bytes.withUnsafeMutableBufferPointer {
            iw_brush_name(handle, id, $0.baseAddress, .init($0.count))
        }
        return String(decoding: bytes.prefix(min(Int(count), bytes.count)), as: UTF8.self)
    }
    var size: Float = 16
    var opacity: UInt8 = 255
    // Slots retain display colours. rgb remains the working-space ink used by the engine.
    struct InkPair {
        var foreground: UInt32 = 0x203348
        var background: UInt32 = 0xffffff
        var secondary = false
        var transparent = false
        var display: UInt32 {
            get {secondary ? background : foreground}
            set {if secondary {background=newValue} else {foreground=newValue}}
        }
    }
    var colours = InkPair()
    var rgb: UInt32 = 0x203348
    var width: Int { Int(gw_info(handle, 0)) }
    var height: Int { Int(gw_info(handle, 1)) }
    var layers: Int { Int(gw_info(handle, 2)) }
    var active: Int { Int(gw_info(handle, 3)) }
    var revision: Int { Int(gw_info(handle, 4)) }
    var visible: Bool { gw_info(handle, 5) != 0 }
    var limitHit: Bool { gw_info(handle, 6) != 0 }
    var canUndo: Bool { gw_info(handle, 7) != 0 }
    var canRedo: Bool { gw_info(handle, 8) != 0 }
    var dirty: Bool { drawing || savedRevision != revision || savedLayer != active || savedPage != info(240) }
    func markImported() { savedRevision = -1; destination = nil }
    var hasSelection: Bool { info(16) != 0 }
    func info(_ field: UInt32) -> Int { Int(iw_info(handle, field)) }
    func layerName(_ index: Int) -> String {
        guard (0..<layers).contains(index) else { return "" }
        var bytes = [UInt8](repeating: 0, count: 1024)
        let count = bytes.withUnsafeMutableBufferPointer {
            iw_layer_name(handle, UInt32(index), $0.baseAddress, .init($0.count))
        }
        return String(decoding: bytes.prefix(min(Int(count), bytes.count)), as: UTF8.self)
    }
    func layerTitle(_ index: Int) -> String {
        let text = layerName(index)
        let flags = layerFlags(index)
        let prefix = (flags & 1 == 0 ? "◌ " : "") + (flags & 2 != 0 ? "🔒 " : "")
        return "\(index + 1)  " + prefix + (text.isEmpty ? L10n.t("圖層") : text)
    }
    func layerFlags(_ index: Int) -> UInt32 {
        guard (0..<layers).contains(index) else { return 0 }
        return iw_layer_state(handle, UInt32(index))
    }
    func thumbnail(_ index: Int, side: Int = 72) -> CGImage? {
        guard (0..<layers).contains(index), (16...128).contains(side) else { return nil }
        var data = Data(count: side * side * 4)
        let ok = data.withUnsafeMutableBytes { (p: UnsafeMutableRawBufferPointer) in
            iw_thumbnail(handle, UInt32(index), p.bindMemory(to: UInt8.self).baseAddress, .init(p.count), UInt32(side))
        }
        guard ok, let source = CGDataProvider(data: data as CFData),
              let rgb = CGColorSpace(name: CGColorSpace.sRGB) else { return nil }
        return CGImage(width: side, height: side, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: side * 4,
                       space: rgb, bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
                       provider: source, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
    }
    func edit(_ op: Edit, _ value: Int = 0) -> Bool {
        guard !drawing, let arg = Int32(exactly: value) else { return false }
        return iw_action(handle, op.rawValue, arg)
    }
    func gesture(_ tool: Tool, _ phase: Phase, _ p: CGPoint) -> Bool {
        guard !drawing, tool != .brush, p.x.isFinite, p.y.isFinite else { return false }
        return iw_gesture(handle, tool.rawValue, phase.rawValue, Float(p.x), Float(p.y))
    }
    func selectionMask() -> CGImage? {
        guard hasSelection else { return nil }
        var bytes = Data(count: width * height)
        let ok = bytes.withUnsafeMutableBytes { (buffer: UnsafeMutableRawBufferPointer) in
            iw_selection(handle, buffer.bindMemory(to: UInt8.self).baseAddress, .init(buffer.count))
        }
        guard ok, let provider = CGDataProvider(data: bytes as CFData) else { return nil }
        // Quartz masks paint where the sample is 0, dimming unselected pixels.
        return CGImage(maskWidth: width, height: height, bitsPerComponent: 8,
                       bitsPerPixel: 8, bytesPerRow: width, provider: provider,
                       decode: nil, shouldInterpolate: false)
    }

    init?(_ pointer: UnsafeMutableRawPointer?, name: String) {
        guard let pointer = pointer else { return nil }
        self.handle = pointer
        self.name = name
        self.savedRevision = Int(gw_info(pointer, 4))
        self.savedLayer = Int(gw_info(pointer, 3))
        self.savedPage = Int(iw_info(pointer, 240))
    }
    deinit { gw_drop(handle) }

    static func blank(_ w: Int, _ h: Int, _ layers: Int) -> Drawing? {
        guard (1...300000).contains(w), (1...300000).contains(h), w * h <= 96_000_000,
              (1...2048).contains(layers) else { return nil }
        return Drawing(gw_create(UInt32(w), UInt32(h), UInt32(layers)), name: L10n.t("未命名"))
    }

    static func load(_ url: URL, forEditing: Bool = false) -> Drawing? {
        guard url.isFileURL, ["irsp", "png", "jpg", "jpeg", "tif", "tiff", "webp"].contains(url.pathExtension.lowercased()) else { return nil }
        if forEditing, url.pathExtension.lowercased() == "irsp" {
            var stamp = IrismFileRevision()
            guard let doc = Drawing(url.path.withCString { iw_open_checked($0, &stamp) }, name: url.lastPathComponent) else { return nil }
            doc.destination = NativeDestination(url, revision: stamp)
            return doc
        }
        return Drawing(url.path.withCString { gw_open($0, false) }, name: url.lastPathComponent)
    }

    func begin(_ x: Float, _ y: Float, _ pressure: Float, inverted: Bool = false) -> Bool {
        guard !drawing, visible, pressure > 0, x >= 0, y >= 0,
              x < Float(width), y < Float(height) else { return false }
        let mask: UInt32 = colours.transparent && tip != .eraser ? 0x100 : 0
        let kind = inverted ? Tip.eraser.rawValue : (brushID | mask)
        drawing = gw_begin(handle, x, y, min(1, pressure), kind, size, rgb, opacity)
        return drawing
    }

    func move(_ x: Float, _ y: Float, _ pressure: Float) {
        if drawing { gw_move(handle, x, y, min(1, max(0, pressure))) }
    }

    @discardableResult
    func perform(_ action: Action, layer: Int = 0) -> Bool {
        if action == .end || action == .cancel {
            guard drawing else { return false }
            drawing = false
        } else if drawing || (action == .select && !(0..<layers).contains(layer)) {
            return false
        }
        return gw_action(handle, action.rawValue, .init(layer))
    }

    private var frame = Data()
    private var needsFullFrame = true
    private var frameStride = 0
    func releasePresentation() {
        frame = Data()
        resetPresentation()
    }
    func resetPresentation() {
        // New page and same-size crop operations can share a stride.
        // Make the next display consume a complete frame in either case.
        needsFullFrame = true
        frameStride = 0
        if frame.count != width * height * 4 { frame = Data() }
    }
    func displayPixels() -> Data? {
        let stride = width * 4
        let length = stride * height
        let full = needsFullFrame || frame.count != length || frameStride != stride
        if frame.count != length { frame = Data(count: length) }
        let session = handle
        let ok = frame.withUnsafeMutableBytes { (buffer: UnsafeMutableRawBufferPointer) in
            iw_render(session, buffer.bindMemory(to: UInt8.self).baseAddress, .init(length), .init(stride), full)
        }
        frameStride = stride
        needsFullFrame = !ok
        return ok ? frame : pixels()
    }

    func pixels() -> Data? {
        needsFullFrame = true
        guard let rgba = gw_pixels(handle) else { return nil }
        return Data(bytes: rgba, count: width * height * 4)
    }

    func snapshot() -> Copy? {
        guard !drawing, let pointer = gw_snapshot(handle) else { return nil }
        return Copy(address: UInt(bitPattern: pointer), revision: revision, layer: active, page: info(240))
    }

    func saved(_ copy: Copy, destination: NativeDestination) {
        saved(copy, at: destination.url)
        self.destination = destination
    }
    func saved(_ copy: Copy, at url: URL) {
        destination = nil
        savedRevision = copy.revision
        savedLayer = copy.layer
        savedPage = copy.page
        name = url.lastPathComponent
    }

    // Only the immutable metadata is shared. A writer takes sole ownership
    // of the detached Rust snapshot before calling the consuming C function.
    final class Copy: @unchecked Sendable {
        private let lock = NSLock()
        private var address: UInt
        fileprivate let revision: Int
        fileprivate let layer: Int
        fileprivate let page: Int

        fileprivate init(address: UInt, revision: Int, layer: Int, page: Int) {
            self.address = address
            self.revision = revision
            self.layer = layer
            self.page = page
        }

        func take() -> UnsafeMutableRawPointer? {
            lock.lock()
            defer { lock.unlock() }
            let pointer = UnsafeMutableRawPointer(bitPattern: address)
            address = 0
            return pointer
        }

        deinit {
            // The C ABI releases even when passed a null path.
            if let pointer = take() { _ = gw_write_and_release(pointer, nil, false) }
        }

        // Only a private recovery slot may replace its previous contents.
        // Normal Save As and Export still use RENAME_EXCL below.
        func checkpoint(in slot: Recovery) throws {
            let result = try writeRecovery(in: slot)
            if result != 1 { throw CocoaError(result == 2 ? .fileWriteOutOfSpace : .fileWriteUnknown) }
        }

        func writeRecovery(in slot: Recovery) throws -> UInt32 {
            try FileManager.default.createDirectory(at: slot.url.deletingLastPathComponent(),
                                                   withIntermediateDirectories: true,
                                                   attributes: [.posixPermissions: 0o700])
            guard let pointer = take() else { throw CocoaError(.fileWriteUnknown) }
            return slot.url.path.withCString { iw_recovery_write(pointer, $0) }
        }

        func writeChecked(_ target: NativeDestination) throws -> NativeDestination {
            let url = target.url
            guard url.isFileURL && url.pathExtension.lowercased() == "irsp" else {
                throw CocoaError(.fileWriteInvalidFileName)
            }
            var stamp = IrismFileRevision(length: target.length, checksum: target.checksum)
            var bytes = [UInt8](repeating: 0, count: url.path.utf8.count + 80)
            guard let pointer = take() else { throw CocoaError(.fileWriteUnknown) }
            let state = url.path.withCString { file in
                bytes.withUnsafeMutableBufferPointer { buf in
                    iw_save_checked(pointer, file, &stamp, buf.baseAddress, .init(buf.count))
                }
            }
            guard state == 1 || state == 2 else {
                throw CocoaError(state == 3 ? .fileWriteOutOfSpace : .fileWriteUnknown)
            }
            let path = String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self)
            return NativeDestination(URL(fileURLWithPath: path), revision: stamp, conflict: state == 2)
        }
        func write(to url: URL, png: Bool) throws {
            let fm = FileManager.default
            guard url.isFileURL, url.pathExtension.lowercased() == (png ? "png" : "irsp") else {
                throw CocoaError(.fileWriteInvalidFileName)
            }
            guard !fm.fileExists(atPath: url.path) else { throw CocoaError(.fileWriteFileExists) }
            let stage = url.deletingLastPathComponent().appendingPathComponent(".irism-" + UUID().uuidString)
            try fm.createDirectory(at: stage, withIntermediateDirectories: false,
                                   attributes: [.posixPermissions: 0o700])
            defer { try? fm.removeItem(at: stage) }
            let staged = stage.appendingPathComponent(png ? "image.png" : "work.irsp")
            guard let pointer = take() else { throw CocoaError(.fileWriteUnknown) }
            guard staged.path.withCString({ gw_write_and_release(pointer, $0, png) }) else {
                throw CocoaError(.fileWriteUnknown)
            }
            // Exclusive rename also rejects aliases or files created after the panel closed.
            let result = staged.withUnsafeFileSystemRepresentation { src in
                url.withUnsafeFileSystemRepresentation { dst -> Int32 in
                    guard let src = src, let dst = dst else { return -1 }
                    return renamex_np(src, dst, UInt32(RENAME_EXCL))
                }
            }
            guard result == 0 else {
                throw NSError(domain: NSPOSIXErrorDomain, code: Int(errno))
            }
        }
    }

    struct Recovery: Sendable {
        static var folder: URL? {
            FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)
                .first?.appendingPathComponent("Irism Mac Lab/Recovery", isDirectory: true)
        }
        let url: URL
        init?(in directory: URL? = Recovery.folder) {
            guard let directory = directory else { return nil }
            url = directory.appendingPathComponent(UUID().uuidString + ".irsp")
        }
        func discard() {
            // Never enumerate or alter a previous process's recovery files.
            for file in [url, url.appendingPathExtension("bak"), url.appendingPathExtension("pending")] {
                try? FileManager.default.removeItem(at: file)
            }
        }
    }
}

/// Main-thread state for one open canvas. The immutable Drawing.Copy is the
/// only object carrying pixels across to the serial writer.
final class OpenDrawing {
    let drawing: Drawing
    let id = UUID().uuidString
    var slot: Drawing.Recovery?
    var recovery: UnsafeMutableRawPointer?
    var lastWrite: UInt32 = 1
    var tool = Drawing.Tool.brush
    var tipSizes: [UInt32: Double] = [:]
    var previousPen: UInt32 = 0
    var viewport: (CGFloat, CGPoint, CGFloat, Bool) = (1, .zero, 0, false)
    var display: UInt32

    init(_ drawing: Drawing, recover: Bool) {
        self.drawing = drawing
        self.display = drawing.rgb
        if recover { enableRecovery() }
    }

    func enableRecovery(in directory: URL? = Drawing.Recovery.folder) {
        if let old = recovery { iw_recovery_drop(old) }
        slot = Drawing.Recovery(in: directory)
        recovery = iw_recovery_new(drawing.paletteSession, !drawing.dirty)
        lastWrite = slot == nil || recovery == nil ? 0 : 1
    }

    deinit {
        if let handle = recovery { iw_recovery_drop(handle) }
    }
}
