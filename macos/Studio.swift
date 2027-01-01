import AppKit
import SwiftUI
import UniformTypeIdentifiers


private enum InkDesk {
    static func rgb(_ rgb: Int) -> NSColor {
        NSColor(srgbRed: CGFloat((rgb >> 16) & 255) / 255,
                green: CGFloat((rgb >> 8) & 255) / 255, blue: CGFloat(rgb & 255) / 255, alpha: 1)
    }
    static let panel = rgb(0x323437), header = rgb(0x282a2d), field = rgb(0x232528)
    static let ink = rgb(0xe0e5eb), hint = rgb(0xb3b9c0), accent = rgb(0x8cdedc)
    static let active = rgb(0x39535e), seam = rgb(0x191c20)
    static func text(_ title: String, in rect: NSRect, align: NSTextAlignment = .left,
                     color: NSColor = ink, bold: Bool = false) {
        let format = NSMutableParagraphStyle()
        format.alignment = align
        format.lineBreakMode = .byTruncatingTail
        let weight: NSFont.Weight = bold ? .semibold : .regular
        let regular = NSFont.systemFont(ofSize: 12, weight: weight)
        let measured = (title as NSString).size(withAttributes: [.font: regular]).width
        let font = measured > rect.width ? NSFont.systemFont(ofSize: max(10, 12 * rect.width / measured), weight: weight) : regular
        (title as NSString).draw(in: NSRect(x: rect.minX, y: rect.midY-8, width: rect.width, height: 17),
            withAttributes: [.font: font, .foregroundColor: color, .paragraphStyle: format])
    }
}

private final class DeskSurface: NSView {
    var tone = InkDesk.panel
    override var isOpaque: Bool { true }
    override func draw(_ dirtyRect: NSRect) {
        tone.setFill()
        NSBezierPath(rect: bounds).fill()
        InkDesk.seam.setStroke()
        NSBezierPath(rect: bounds.insetBy(dx: 0.5, dy: 0.5)).stroke()
    }
}

private final class DeskButton: NSButton {
    override func draw(_ dirtyRect: NSRect) {
        if image != nil { super.draw(dirtyRect); return }
        let active = state == .on || cell?.isHighlighted == true
        (active ? InkDesk.active : InkDesk.field).setFill()
        NSBezierPath(roundedRect: bounds.insetBy(dx: 1, dy: 1), xRadius: 3, yRadius: 3).fill()
        InkDesk.text(title, in: bounds.insetBy(dx: 3, dy: 0), align: .center,
                     color: !isEnabled ? .gray : (active ? InkDesk.accent : InkDesk.ink))
    }
}

private final class DeskPicker: NSPopUpButton {
    override func draw(_ dirtyRect: NSRect) {
        InkDesk.field.setFill()
        NSBezierPath(rect: bounds).fill()
        InkDesk.text(titleOfSelectedItem ?? "", in: NSRect(x: 7, y: 0, width: max(0, bounds.width - 24), height: bounds.height))
        InkDesk.text("⌄", in: NSRect(x: bounds.width - 16, y: -1, width: 14, height: bounds.height), color: InkDesk.hint)
    }
}

private final class DeskRow: NSTableRowView {
    override func drawSelection(in dirtyRect: NSRect) {
        InkDesk.active.setFill()
        NSBezierPath(rect: bounds).fill()
        InkDesk.accent.setFill()
        NSBezierPath(rect: NSRect(x: 0, y: 0, width: 3, height: bounds.height)).fill()
    }
}


// A miniature of the composited document, independent of zoom, selection
// handles and the active layer. Output storage is limited to 384 × 384 RGBA.
@MainActor
private final class NavigatorMiniature: NSView {
    weak var canvas: Canvas?
    private var image: CGImage?
    private var nextUpdate: TimeInterval = 0
    private var pending: DispatchWorkItem?
    private var dragDelta = CGPoint.zero
    private var dragging = false
    override var isFlipped: Bool { true }
    override var isOpaque: Bool { true }

    func reset() {
        pending?.cancel()
        pending = nil
        nextUpdate = 0
        image = nil
        dragging = false
        needsDisplay = true
    }
    func accept(_ frame: CGImage) {
        guard !isHiddenOrHasHiddenAncestor else { return }
        let time = ProcessInfo.processInfo.systemUptime
        if time < nextUpdate {
            if pending == nil {
                // Only retain a request, never an old full-size artwork.
                let work = DispatchWorkItem { [weak self] in
                    self?.pending = nil
                    self?.canvas?.requestPreview()
                }
                pending = work
                DispatchQueue.main.asyncAfter(deadline: .now() + (nextUpdate - time), execute: work)
            }
            return
        }
        pending?.cancel()
        pending = nil
        nextUpdate = time + 0.16
        let ratio = min(1.0, 384.0 / Double(max(frame.width, frame.height)))
        let width = max(1, Int((Double(frame.width) * ratio).rounded()))
        let height = max(1, Int((Double(frame.height) * ratio).rounded()))
        guard let space = CGColorSpace(name: CGColorSpace.sRGB),
              let context = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
                                      bytesPerRow: width * 4, space: space,
                                      bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue) else { return }
        context.interpolationQuality = .low
        context.draw(frame, in: CGRect(x: 0, y: 0, width: CGFloat(width), height: CGFloat(height)))
        image = context.makeImage()
        needsDisplay = true
    }
    private var area: CGRect {
        guard let canvas else { return .zero }
        let width = CGFloat(canvas.document.width), height = CGFloat(canvas.document.height)
        let k = min((bounds.width - 12) / width, (bounds.height - 12) / height)
        guard k > 0 else { return .zero }
        return CGRect(x: bounds.midX - k * width / 2, y: bounds.midY - k * height / 2,
                      width: k * width, height: k * height)
    }
    private var viewport: CGRect {
        guard let canvas else { return .zero }
        let page = canvas.paper
        let rect = area
        let sx = rect.width / page.width, sy = rect.height / page.height
        return CGRect(x: rect.minX + (canvas.bounds.minX - page.minX) * sx,
                      y: rect.minY + (canvas.bounds.minY - page.minY) * sy,
                      width: canvas.bounds.width * sx, height: canvas.bounds.height * sy)
    }
    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.setFillColor(InkDesk.rgb(0x484a4c).cgColor)
        ctx.fill(bounds)
        let rect = area
        guard !rect.isEmpty, let image else { return }
        ctx.saveGState()
        ctx.translateBy(x: rect.minX, y: rect.maxY)
        ctx.scaleBy(x: 1, y: -1)
        ctx.interpolationQuality = .medium
        ctx.draw(image, in: CGRect(origin: .zero, size: rect.size))
        ctx.restoreGState()
        let viewport = self.viewport
        if viewport.contains(rect) { return }
        ctx.saveGState()
        ctx.clip(to: rect)
        ctx.addRect(rect)
        ctx.addRect(viewport)
        ctx.setFillColor(NSColor.black.withAlphaComponent(0.32).cgColor)
        ctx.fillPath(using: .evenOdd)
        ctx.setStrokeColor(InkDesk.accent.cgColor)
        ctx.stroke(viewport, width: 1.5)
        ctx.restoreGState()
    }
    private func locate(_ event: NSEvent) {
        let rect = area, p = convert(event.locationInWindow, from: nil)
        guard !rect.isEmpty else { return }
        canvas?.centerOnPaper(CGPoint(x: (p.x - rect.minX - dragDelta.x) / rect.width,
                                     y: (p.y - rect.minY - dragDelta.y) / rect.height))
    }
    override func mouseDown(with event: NSEvent) {
        guard let canvas, !canvas.interacting else { return }
        if event.clickCount > 1 { canvas.fit(); canvas.report(""); return }
        let p = convert(event.locationInWindow, from: nil)
        guard area.contains(p) else { return }
        window?.makeFirstResponder(canvas)
        let v = viewport
        dragDelta = v.contains(p) && !v.contains(area)
            ? CGPoint(x: p.x - v.midX, y: p.y - v.midY) : .zero
        dragging = true
        locate(event)
    }
    override func mouseDragged(with event: NSEvent) { if dragging { locate(event) } }
    override func mouseUp(with event: NSEvent) { dragging = false }
    override func scrollWheel(with event: NSEvent) {
        guard let canvas, !canvas.interacting else { return }
        let d = -event.scrollingDeltaY * (event.hasPreciseScrollingDeltas ? 0.01 : 0.11)
        canvas.zoom(by: 1 + max(-0.45, min(0.45, d)), at: CGPoint(x: canvas.bounds.midX, y: canvas.bounds.midY))
    }
}

// Match the desktop standard set's 16-column layout and HSV landmarks.
// The last row holds colours explicitly pinned by the artist in this window.
@MainActor
private final class SwatchGrid: NSView {
    var onSelect: ((UInt32) -> Void)?
    var current: UInt32 = 0x203348 { didSet { if current != oldValue { needsDisplay = true } } }
    private var pinned: [UInt32] = []
    private let standard = (0..<128).map { index -> UInt32 in
        let row = index / 16, col = index % 16
        if row == 0 { return UInt32(col * 17) * 0x010101 }
        let hues: [Double] = [0,19,37,51,71,112,150,174,197,213,232,256,284,319,24,340]
        let saturation: [Double] = [0,0.98,0.26,0.49,0.7,0.85,0.87,0.83]
        let brightness: [Double] = [0,1,1,0.99,0.91,0.74,0.51,0.31]
        let s = col < 14 ? saturation[row] : 0.12 + 0.062 * Double(row)
        let v = col < 14 ? brightness[row] : 1.03 - 0.082 * Double(row)
        let h = hues[col] / 60
        func byte(_ k: Double) -> UInt32 {
            let offset = (k + h).truncatingRemainder(dividingBy: 6)
            let weight = max(0, min(1, min(offset, 4 - offset)))
            return UInt32((255 * v * (1 - s * weight)).rounded())
        }
        return byte(5) << 16 | byte(3) << 8 | byte(1)
    }
    override var isFlipped: Bool { true }
    override var isOpaque: Bool { true }

    private var edge: CGFloat { max(1, floor(min((bounds.width - 8) / 16, (bounds.height - 10) / 9))) }
    private func cell(_ index: Int) -> CGRect {
        let x = floor(bounds.midX - edge * 8) + CGFloat(index % 16) * edge
        let y = floor(bounds.midY - (edge * 9 + 6) / 2) + CGFloat(index / 16) * edge
        return CGRect(x: x, y: index < 128 ? y : y + 6, width: edge, height: edge)
    }
    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.setFillColor(InkDesk.panel.cgColor)
        ctx.fill(bounds)
        let entries = standard + pinned
        for index in 0..<144 {
            let rect = cell(index)
            let color = index < entries.count ? InkDesk.rgb(Int(entries[index])) : InkDesk.field
            ctx.setFillColor(color.cgColor)
            ctx.fill(rect)
            if index >= 128 {
                ctx.setStrokeColor(InkDesk.panel.cgColor)
                ctx.stroke(rect, width: 1)
            }
            if index < entries.count && current == entries[index] {
                ctx.setStrokeColor(NSColor.black.cgColor)
                ctx.stroke(rect.insetBy(dx: 1, dy: 1), width: 2)
                ctx.setStrokeColor(NSColor.white.cgColor)
                ctx.stroke(rect.insetBy(dx: 1.5, dy: 1.5), width: 1)
            }
        }
    }
    func pin() {
        pinned.removeAll { $0 == current }
        pinned.insert(current, at: 0)
        if pinned.count > 16 { pinned.removeLast() }
        needsDisplay = true
    }
    private func sample(_ event: NSEvent) {
        let p = convert(event.locationInWindow, from: nil)
        guard let hit = (0..<144).first(where: { cell($0).contains(p) }) else { return }
        if hit < 128 { onSelect?(standard[hit]) }
        else if hit - 128 < pinned.count { onSelect?(pinned[hit - 128]) }
    }
    override func mouseDown(with event: NSEvent) { sample(event) }
    override func mouseDragged(with event: NSEvent) { sample(event) }
}

@MainActor
final class Studio: NSObject, NSApplicationDelegate, NSWindowDelegate, NSTableViewDataSource, NSTableViewDelegate, NSSearchFieldDelegate, NSMenuItemValidation {
    let canvas: Canvas
    private var doc: Drawing { canvas.document }
    var activeDrawing: Drawing { doc }
    var openDrawings: [Drawing] { documents.map(\.drawing) }
    private let openMenu = NSMenu(title: L10n.t("開啟中的文件"))
    private var menuRows: [String] = []
    private var documents: [OpenDrawing]
    private var recoveryEnabled = false
    private var currentRecord: OpenDrawing? { documents.first { $0.drawing === doc } }
    private var recoveryError: Bool { documents.contains { $0.lastWrite != 1 } }
    var editorWindow: NSWindow { window }
    func applyEditedBrush(_ id: UInt32, size: Int, opacityPercent: Int, rebuild: Bool) {
        if rebuild { rebuildBrushes() }
        useBrush(id)
        let pixels = min(2048, max(1, size))
        brushSize.maxValue = Double(max(256, pixels))
        brushSize.integerValue = pixels
        opacity.integerValue = max(1, min(100, opacityPercent))
        settings()
        saveBrushPreferences()
        saveStagePreferences()
        refreshWorkspace()
    }

    func refreshWorkspace() {
        canvas.invalidateImage(selection: true)
        canvas.window?.invalidateCursorRects(for: canvas)
        window.makeFirstResponder(canvas)
        refresh()
    }
    func chooseWorkspaceTool(_ id: UInt32) {
        guard let next = Drawing.Tool(rawValue: id) else { return }
        activate(next)
    }
    @discardableResult
    func installImported(_ next: Drawing) -> Bool {
        guard canOpenDocument() else { return false }
        next.markImported()
        install(next)
        return true
    }
    func reloadImportedBrushes(starting: Int) {
        brushSearch.stringValue=""
        rebuildBrushes()
        guard doc.info(17) > 0 else { return }
        doc.setBrush(0)
        brushSize.doubleValue = tipSizes[0] ?? 16
        useBrush(UInt32(20 + starting))
        saveBrushPreferences()
    }
    @discardableResult
    func exportExtra(_ action: @escaping @Sendable () -> Bool) -> Bool {
        guard !writing else {
            alert(L10n.t("正在另存副本"), L10n.t("請等寫入完成後再試。"))
            return false
        }
        writing = true
        refresh()
        writer.async {
            let ok = action()
            DispatchQueue.main.async {
                self.writing = false
                self.refresh(ok ? L10n.t("已匯出副本") : L10n.t("匯出失敗，畫布仍保留"))
                if !ok { self.alert(L10n.t("無法匯出"), L10n.t("請確認檔名、目的資料夾權限與剩餘空間。")) }
            }
        }
        return true
    }
    private let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1100, height: 750),
                                  styleMask: [.titled, .closable, .miniaturizable, .resizable],
                                  backing: .buffered, defer: false)
    private let layers = DeskPicker(frame: .zero, pullsDown: false)
    private let status = NSTextField(labelWithString: "")
    private let sizeLabel = NSTextField(labelWithString: "")
    private let opacityLabel = NSTextField(labelWithString: "")
    private let brushSize = NSSlider(value: 16, minValue: 1, maxValue: 256, target: nil, action: nil)
    private let opacity = NSSlider(value: 100, minValue: 1, maxValue: 100, target: nil, action: nil)
    private let color = NSColorWell()
    private lazy var palette = NSHostingView(rootView: SpectrumPanel(model: canvas.spectrum))
    private var paletteWidth: NSLayoutConstraint?
    private let colourDock = DeskSurface()
    private let overview = DeskSurface()
    private let navigator = NavigatorMiniature()
    private let swatches = SwatchGrid()
    private let navigationScale = NSTextField(labelWithString: "100%")
    private lazy var compactTab = button(L10n.t("導航與色板"), #selector(switchInspector))
    private let wheelTitle = NSTextField(labelWithString: L10n.t("◎  色環"))
    private lazy var dockTitle = bar([wheelTitle, NSView(), compactTab])
    private var dockConstraints = [NSLayoutConstraint]()
    private var compactOverview = false
    private var overviewRows: [NSView] = []
    private var overviewLayout = [NSLayoutConstraint]()
    private var shelfRows: [(key: String, view: NSView, gap: CGFloat)] = []
    private var shelfLayout = [NSLayoutConstraint]()
    private var chrome = [String: (view: NSView, anchor: NSLayoutConstraint, off: CGFloat)]()
    private var canvasRight: NSLayoutConstraint?
    private lazy var documentPicker = picker([], #selector(documentChanged))
    private lazy var closeButton = icon("xmark", L10n.t("關閉文件"), #selector(closeTab), width: 21)
    private var titles = [String]()
    private let inspector = DeskSurface()
    private let shelf = DeskSurface()
    private let options = DeskSurface()
    private let brushList = NSTableView()
    private let brushSearch = NSSearchField()
    private var presetRows: [Int] = []
    private let sheetTitle = NSTextField(labelWithString: "")
    private var shelfWidth: NSLayoutConstraint?
    private var shelfLeading: NSLayoutConstraint?
    private var collapsed = false
    private let layerList = NSTableView()
    private var shownLayer = -1
    private var shownRevision = -1
    private var displayedPage: (w: Int, h: Int, page: Int)?
    private var syncingLayer = false
    private var railButtons: [NSButton] = []
    private let extendedLabel = NSTextField(labelWithString: "")
    private lazy var workspaceMenu = NSMenu(title: L10n.t("工作室"))
    private lazy var brushes = picker(Drawing.Tip.allCases.map { $0.title }, #selector(tool))
    private lazy var mode = picker(Drawing.Tool.allCases.map { $0.title }, #selector(modeChanged))
    private lazy var combine = NSSegmentedControl(labels: [L10n.t("重選"), L10n.t("加選"), L10n.t("減選"), L10n.t("交集")],
                                                   trackingMode: .selectOne, target: self, action: #selector(combineChanged))
    private lazy var sample = picker(WorkspacePanel.labels(42), #selector(sampleChanged))
    private lazy var blend = picker(WorkspacePanel.labels(30), #selector(blendChanged))
    private lazy var layerOpacity = NSSlider(value: 255, minValue: 0, maxValue: 255, target: self, action: #selector(layerOpacityChanged))
    private let layerPercent = NSTextField(labelWithString: "100%")
    private lazy var lock = button(L10n.t("鎖定"), #selector(lockLayer))
    private lazy var alpha = button(L10n.t("鎖透明"), #selector(lockAlpha))
    private lazy var reference = button(L10n.t("參照"), #selector(referenceLayer))
    private lazy var clip = button(L10n.t("剪裁"), #selector(clipLayer))
    private lazy var tolerance = NSSlider(value: 16, minValue: 0, maxValue: 255, target: self, action: #selector(toleranceChanged))
    private let toleranceLabel = NSTextField(labelWithString: L10n.t("色差 16"))
    private lazy var flow = NSSlider(value: -1, minValue: -1, maxValue: 100, target: self, action: #selector(feelChanged))
    private lazy var stabilizer = NSSlider(value: -1, minValue: -1, maxValue: 100, target: self, action: #selector(feelChanged))
    private let flowLabel = NSTextField(labelWithString: L10n.t("流量 自動"))
    private let stableLabel = NSTextField(labelWithString: L10n.t("修正 自動"))
    private let movement = NSTextField(labelWithString: "")
    private lazy var sampling = bar([toleranceLabel, tolerance])
    private lazy var selection = bar([button(L10n.t("取消選取"), #selector(deselect)), button(L10n.t("填滿"), #selector(fillSelected))])
    private lazy var transforms = bar([movement, button(L10n.t("水平翻轉"), #selector(flipX)), button(L10n.t("垂直翻轉"), #selector(flipY)),
                                      button(L10n.t("旋轉…"), #selector(rotate)), button(L10n.t("縮放…"), #selector(resample))])
    private var previousPen: UInt32 = 0
    private var tipSizes: [UInt32: Double] = [:]
    // Keys and slot numbers originate in the shared workspace. Persisting the
    // key rather than the localized title keeps preference files portable.
    private struct DeskSpec: Decodable {
        struct Stage: Decodable {
            let id: Int
            let key, title: String
            let slot: Int
            let tool, brush: UInt32
            let prev, next: Int
        }
        struct Workflow: Decodable {
            let id: Int
            let key, title: String
            let stages: [Stage]
        }
        struct Pane: Decodable {
            let id: Int
            let key, title: String
            let visible: Bool
            let column, weight, minHeight: Int
        }
        let version: Int
        let workflows: [Workflow]
        let panes: [Pane]
        let columns: [Int]
        let tools, commands, tabs: Bool
        static func load() -> DeskSpec? {
            let language = UInt32(L10n.current)
            let n = Int(iw_workflow(language, nil, 0))
            guard (1...1048576).contains(n) else { return nil }
            var data = Data(count: n + 1)
            let count = data.withUnsafeMutableBytes { (buffer: UnsafeMutableRawBufferPointer) in
                iw_workflow(language, buffer.bindMemory(to: UInt8.self).baseAddress, .init(buffer.count))
            }
            guard Int(count) == n else { return nil }
            data.count = n
            guard let spec = try? JSONDecoder().decode(DeskSpec.self, from: data),
                  spec.version == 1, !spec.workflows.isEmpty, spec.columns.count == 4,
                  Set(spec.workflows.map { $0.key }).count == spec.workflows.count else { return nil }
            for flow in spec.workflows {
                guard !flow.stages.isEmpty, !flow.key.isEmpty,
                      Set(flow.stages.map { $0.key }).count == flow.stages.count,
                      flow.stages.allSatisfy({ !$0.key.isEmpty && (0...7).contains($0.slot) }) else { return nil }
            }
            return spec
        }
    }
    private static let deskSpec: DeskSpec = {
        if let schema = DeskSpec.load() { return schema }
        let blank = DeskSpec.Stage(id: 0, key: "blank", title: L10n.t("自由繪圖"),
                                   slot: 0, tool: 0, brush: 0, prev: 0, next: 0)
        let flow = DeskSpec.Workflow(id: 0, key: "blank", title: blank.title, stages: [blank])
        return DeskSpec(version: 1, workflows: [flow], panes: [], columns: [178,178,247,228],
                        tools: true, commands: true, tabs: true)
    }()
    private struct StageControls: Codable {
        let tip, tool: UInt32
        let diameter, opacity: Int
        let combine, tolerance, sample, stabilization, flow: Int
        var valid: Bool {
            Drawing.Tip(rawValue: tip) != nil && Drawing.Tool(rawValue: tool) != nil &&
                (1...2048).contains(diameter) && (1...100).contains(opacity) &&
                (0...3).contains(combine) && (0...255).contains(tolerance) &&
                (0...4).contains(sample) && (0...101).contains(stabilization) && (0...101).contains(flow)
        }
    }
    private struct DeskPrefs: Codable {
        var kind = "blank"
        var stages = [String: String]()
        var controls = [String: StageControls]()
        var visibility = [String: Bool]()
        var compactOverview = false
        var layout = 0
        var shelfWidth = 0
    }
    private static let steps = deskSpec.workflows.map { $0.stages.map { $0.title } }
    private lazy var workflow = picker(Self.deskSpec.workflows.map { $0.title }, #selector(workflowChanged))
    private lazy var phase = picker([L10n.t("工作階段")], #selector(phaseChanged))
    private var phaseIndex = 0
    private var workflowIndex = 0
    private var prefs = DeskPrefs()
    private var preferencesReady = false
    private var restoringStage = false
    private static let stagesKey = "IrismLab.Stages.v1"
    private static let deskKey = "IrismLab.Desk.v2"
    private var settingsDirectory: URL?
    private var currentWorkflow: DeskSpec.Workflow { Self.deskSpec.workflows[workflowIndex] }
    private var currentStage: DeskSpec.Stage { currentWorkflow.stages[phaseIndex] }
    private var currentStageSlot: Int { currentStage.slot }
    private var stageKey: String { currentWorkflow.key + "/" + currentStage.key }
    private weak var stagedDocument: Drawing?
    private var documentPhases = [ObjectIdentifier: (String,String)]()
    private var extrasByStage = [String: StageControls]()
    private var delayedPreferences: DispatchWorkItem?
    private lazy var visibility = button(L10n.t("隱藏此層"), #selector(toggle))
    private lazy var undoButton = icon("arrow.uturn.backward", L10n.t("復原 ⌘Z"), #selector(undoStroke))
    private lazy var redoButton = icon("arrow.uturn.forward", L10n.t("重做 ⇧⌘Z"), #selector(redoStroke))
    private let writer = DispatchQueue(label: "studio.irism.macos.copy", qos: .userInitiated)
    private var writing = false
    private var queued: DispatchWorkItem?
    private var deadline: DispatchTime?

    init(document: Drawing) {
        documents = [OpenDrawing(document, recover: false)]
        canvas = Canvas(document: document)
        super.init()
    }

    private func button(_ title: String, _ action: Selector) -> NSButton {
        let control = DeskButton(frame: .zero)
        control.title = title
        control.target = self
        control.action = action
        control.bezelStyle = .texturedRounded
        control.controlSize = .small
        control.font = .systemFont(ofSize: 12)
        return control
    }
    private func icon(_ name: String, _ title: String, _ action: Selector, width: CGFloat = 28) -> NSButton {
        let control = button(title, action)
        control.toolTip = title
        control.setAccessibilityLabel(title)
        control.bezelStyle = .texturedRounded
        control.isBordered = false
        control.imageScaling = .scaleProportionallyDown
        if let image = NSImage(systemSymbolName: name, accessibilityDescription: title) {
            control.image = image
            control.imagePosition = .imageOnly
        } else {
            control.title = String(title.prefix(1))
        }
        control.widthAnchor.constraint(equalToConstant: width).isActive = true
        control.heightAnchor.constraint(equalToConstant: width).isActive = true
        return control
    }
    private func makeRail() -> NSStackView {
        let definitions: [(String, String, Selector)] = [
            ("paintbrush", L10n.t("墨筆 P"), #selector(ink)), ("pencil", L10n.t("鉛筆 N"), #selector(pencil)),
            ("eraser", L10n.t("橡皮擦 E"), #selector(erase)), ("rectangle.dashed", L10n.t("矩形 M"), #selector(rectangle)),
            ("circle.dashed", L10n.t("橢圓"), #selector(ellipse)), ("lasso", L10n.t("套索 L"), #selector(lasso)),
            ("wand.and.stars", L10n.t("魔術棒 W"), #selector(wand)), ("drop.fill", L10n.t("填色 G"), #selector(bucket)),
            ("arrow.up.and.down.and.arrow.left.and.right", L10n.t("移動 V"), #selector(translate)),
            ("eyedropper", L10n.t("滴管 I"), #selector(pick))
        ]
        railButtons = definitions.map { icon($0.0, $0.1, $0.2, width: 33) }
        for button in railButtons {
            button.wantsLayer = true
            button.layer?.cornerRadius = 2
        }
        let divider = NSBox()
        divider.boxType = .separator
        divider.widthAnchor.constraint(equalToConstant: 27).isActive = true
        var controls: [NSView] = railButtons
        controls.append(divider)
        controls.append(icon("person", L10n.t("3D 人偶編輯器"), #selector(editFigure), width: 32))
        controls.append(icon("slider.horizontal.3", L10n.t("筆刷編輯器"), #selector(editBrush), width: 32))
        let rail = NSStackView(views: controls)
        rail.orientation = .vertical
        rail.alignment = .centerX
        rail.spacing = 3
        rail.translatesAutoresizingMaskIntoConstraints = false
        return rail
    }
    private func picker(_ names: [String], _ action: Selector) -> NSPopUpButton {
        let p = DeskPicker(frame: .zero, pullsDown: false)
        p.addItems(withTitles: names)
        p.target = self
        p.action = action
        return p
    }
    private func menu(_ title: String, _ items: [(String, String, Selector)]) -> NSMenuItem {
        let top = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        let list = NSMenu(title: title)
        for (text, key, action) in items {
            let item = list.addItem(withTitle: text, action: action, keyEquivalent: key.lowercased())
            item.target = self
            if ["Z","D","C","N"].contains(key) { item.keyEquivalentModifierMask = [.command, .shift] }
            if title == L10n.t("工具") { item.keyEquivalentModifierMask = [] }
            let id = NSStringFromSelector(action)
            if !menuActions.contains(where: { $0.id == id }) {
                menuActions.append(ShortcutAction(id: id, title: title + "  /  " + text, item: item,
                                                  original: Shortcut(item)))
            }
        }
        top.submenu = list
        return top
    }
    private struct Shortcut: Codable, Hashable {
        let key: String
        let mods: UInt
        var flags: NSEvent.ModifierFlags { NSEvent.ModifierFlags(rawValue: mods) }
        static let allowed: NSEvent.ModifierFlags = [.command,.control,.option,.shift]
        init(_ item: NSMenuItem) {
            key = item.keyEquivalent
            mods = key.isEmpty ? 0 : item.keyEquivalentModifierMask.intersection(Self.allowed).rawValue
        }
        init(_ key: String, _ flags: NSEvent.ModifierFlags) {
            self.key = key.lowercased()
            mods = key.isEmpty ? 0 : flags.intersection(Self.allowed).rawValue
        }
        var valid: Bool {
            if key.isEmpty { return mods == 0 }
            guard flags.isSubset(of: Self.allowed), key.utf8.count == 1, let k = key.utf8.first,
                  (33...126).contains(k), key == key.lowercased() else { return false }
            // Keep standard application and system navigation reachable.
            if flags == .command && ["q",",","h","m","w"," "].contains(key) { return false }
            return true
        }
        func assign(_ item: NSMenuItem) {
            item.keyEquivalent = key
            item.keyEquivalentModifierMask = flags
        }
    }
    private struct ShortcutAction {
        let id: String
        let title: String
        let item: NSMenuItem
        let original: Shortcut
    }
    private static let shortcutsKey = "IrismLab.MenuShortcuts.v1"
    private var menuActions = [ShortcutAction]()
    private var shortcutEditor: (menu:NSPopUpButton, key:NSTextField, buttons:[NSButton])?
    private let modChoices: [NSEvent.ModifierFlags] = [.command,.option,.shift,.control]

    private func installShortcuts() {
        defer { updateShortcutHints() }
        guard let data = UserDefaults.standard.data(forKey: Self.shortcutsKey),
              let count = try? JSONDecoder().decode([String: Shortcut].self, from: data) else { return }
        // A newly reserved key or stale entry must not disable the rest of a
        // customised set. Revert only conflicts, including cascaded conflicts
        // with a restored default. A cycle of intentional swaps is valid.
        var ordered = menuActions.map { row -> Shortcut in
            guard let value = count[row.id], value.valid else { return row.original }
            return value
        }
        for _ in menuActions.indices {
            var seen = Set<Shortcut>(), duplicate = Set<Shortcut>()
            for value in ordered where !value.key.isEmpty {
                if !seen.insert(value).inserted { duplicate.insert(value) }
            }
            guard !duplicate.isEmpty else { break }
            for i in ordered.indices where duplicate.contains(ordered[i]) { ordered[i] = menuActions[i].original }
        }
        for (shortcut, action) in zip(ordered,menuActions) { shortcut.assign(action.item) }
    }

    private func updateShortcutHints() {
        func update(_ view: NSView) {
            if let button = view as? NSButton, button.image != nil, let selector = button.action,
               let row = menuActions.first(where: { $0.id == NSStringFromSelector(selector) }) {
                let shortcut = Shortcut(row.item)
                let flags = shortcut.flags
                var text = row.item.title
                if !shortcut.key.isEmpty {
                    text += "  "
                    if flags.contains(.control) { text += "⌃" }
                    if flags.contains(.option) { text += "⌥" }
                    if flags.contains(.shift) { text += "⇧" }
                    if flags.contains(.command) { text += "⌘" }
                    text += shortcut.key.uppercased()
                }
                button.toolTip = text
                button.setAccessibilityLabel(text)
            }
            for child in view.subviews { update(child) }
        }
        if let root = window.contentView { update(root) }
    }

    @objc private func selectedShortcut() {
        guard let e = shortcutEditor, menuActions.indices.contains(e.menu.indexOfSelectedItem) else { return }
        let shortcut = Shortcut(menuActions[e.menu.indexOfSelectedItem].item)
        e.key.stringValue = shortcut.key.uppercased()
        for (button, flag) in zip(e.buttons, modChoices) {
            button.state = shortcut.flags.contains(flag) ? .on : .off
        }
    }
    @objc private func editShortcuts() {
        guard !menuActions.isEmpty else { return }
        canvas.finish()
        let panel = NSAlert()
        panel.messageText = L10n.t("快捷鍵設定")
        panel.informativeText = L10n.t("選擇指令，輸入一個英數鍵或符號。留空可解除綁定。")
        let form = NSView(frame: NSRect(x: 0, y: 0, width: 350, height: 81))
        let actions = NSPopUpButton(frame: NSRect(x: 0, y: 45, width: 348, height: 28), pullsDown: false)
        actions.addItems(withTitles: menuActions.map { $0.title })
        actions.target = self
        actions.action = #selector(selectedShortcut)
        form.addSubview(actions)
        let key = NSTextField(frame: NSRect(x: 273, y: 6, width: 65, height: 25))
        key.alignment = .center
        form.addSubview(key)
        var buttons = [NSButton]()
        for (i, label) in ["⌘","⌥","⇧","⌃"].enumerated() {
            let box = NSButton(checkboxWithTitle: label, target: nil, action: nil)
            box.frame = NSRect(x: CGFloat(i * 66), y: 5, width: 62, height: 26)
            buttons.append(box)
            form.addSubview(box)
        }
        shortcutEditor = (actions,key,buttons)
        defer { shortcutEditor = nil; updateShortcutHints() }
        selectedShortcut()
        panel.accessoryView = form
        panel.window.initialFirstResponder = key
        panel.addButton(withTitle: L10n.t("套用"))
        panel.addButton(withTitle: L10n.t("取消"))
        panel.addButton(withTitle: L10n.t("全部還原預設"))
        let choice = panel.runModal()
        if choice == .alertThirdButtonReturn {
            for action in menuActions { action.original.assign(action.item) }
            UserDefaults.standard.removeObject(forKey: Self.shortcutsKey)
            return
        }
        guard choice == .alertFirstButtonReturn, menuActions.indices.contains(actions.indexOfSelectedItem) else { return }
        let selected = menuActions[actions.indexOfSelectedItem]
        var flags = NSEvent.ModifierFlags()
        for (button, flag) in zip(buttons, modChoices) where button.state == .on { flags.insert(flag) }
        let value = Shortcut(key.stringValue.trimmingCharacters(in: .whitespacesAndNewlines), flags)
        guard value.valid else {
            alert(L10n.t("無法使用此快捷鍵"), L10n.t("請選擇其他鍵位，並保留系統快捷鍵。"))
            return
        }
        if !value.key.isEmpty, let conflict = menuActions.first(where: { $0.id != selected.id && Shortcut($0.item) == value }) {
            alert(L10n.t("快捷鍵衝突"), conflict.title)
            return
        }
        value.assign(selected.item)
        var changes = [String: Shortcut]()
        for action in menuActions where Shortcut(action.item) != action.original {
            changes[action.id] = Shortcut(action.item)
        }
        if let data = try? JSONEncoder().encode(changes) {
            UserDefaults.standard.set(data, forKey: Self.shortcutsKey)
        }
        window.makeFirstResponder(canvas)
    }

    func validateMenuItem(_ item: NSMenuItem) -> Bool {
        if item.action == #selector(togglePanel), let key = item.representedObject as? String {
            item.state = visible(key) ? .on : .off
        }
        if item.action == #selector(chooseStage), let key = item.representedObject as? String {
            item.state = key == stageKey ? .on : .off
        }
        if item.action == #selector(previousPhase) && currentStage.prev == currentStage.id { return false }
        if item.action == #selector(nextPhase) && currentStage.next == currentStage.id { return false }
        // Let search and text fields consume printable characters even
        // when the artist has configured single-key tool shortcuts.
        if editingText != nil && !item.keyEquivalent.isEmpty &&
           item.keyEquivalentModifierMask.intersection([.command,.control]).isEmpty {
            return false
        }
        return true
    }

    // Always reachable through the menu, including with the command bar hidden.
    private func addStageMenu(to tools: NSMenu) {
        tools.addItem(.separator())
        for flow in Self.deskSpec.workflows {
            let parent = tools.addItem(withTitle: flow.title, action: nil, keyEquivalent: "")
            let list = NSMenu(title: flow.title)
            parent.submenu = list
            for stage in flow.stages {
                let key = flow.key + "/" + stage.key
                let item = list.addItem(withTitle: stage.title, action: #selector(chooseStage), keyEquivalent: "")
                item.target = self
                item.representedObject = key
                menuActions.append(ShortcutAction(id: "stage." + key, title: flow.title + "  /  " + stage.title,
                                                  item: item, original: Shortcut(item)))
            }
        }
    }
    @objc private func chooseStage(_ item: NSMenuItem) {
        guard let key = item.representedObject as? String else { return }
        for (index, flow) in Self.deskSpec.workflows.enumerated() {
            if let step = flow.stages.firstIndex(where: { flow.key + "/" + $0.key == key }) {
                switchPhase(index, step)
                return
            }
        }
    }
    private let panelKeys = ["tools","commands","tabs","status","Brush","Properties","Sizes",
                             "Navigator","Swatches","Wheel","Layers"]
    private func addPanelMenu(to main: NSMenu) {
        let title = L10n.t("面板")
        let parent = NSMenuItem(title: title, action: nil, keyEquivalent: "")
        let list = NSMenu(title: title)
        parent.submenu = list
        main.addItem(parent)
        let labels = [L10n.t("工具"),L10n.t("命令列"),L10n.t("畫布索引標籤"),L10n.t("狀態列"),
                      L10n.t("輔助工具"),L10n.t("工具屬性"),L10n.t("筆刷尺寸"),
                      L10n.t("導航器"),L10n.t("色板"),L10n.t("色環"),L10n.t("圖層")]
        for (index,key) in panelKeys.enumerated() {
            if index == 4 || index == 7 { list.addItem(.separator()) }
            let label = Self.deskSpec.panes.first(where: { $0.key == key })?.title ?? labels[index]
            let item = list.addItem(withTitle: label, action: #selector(togglePanel), keyEquivalent: "")
            item.target = self
            item.representedObject = key
            menuActions.append(ShortcutAction(id: "panel." + key, title: title + "  /  " + label,
                                              item: item, original: Shortcut(item)))
        }
        list.addItem(.separator())
        let adjust = list.addItem(withTitle: L10n.t("面板配置…"), action: #selector(editLayout), keyEquivalent: "")
        adjust.target = self
        let reset = list.addItem(withTitle: L10n.t("還原面板配置"), action: #selector(resetLayout), keyEquivalent: "")
        reset.target = self
    }
    @objc private func togglePanel(_ item: NSMenuItem) {
        guard let key = item.representedObject as? String, panelKeys.contains(key) else { return }
        let enabled = !visible(key)
        prefs.visibility[key] = enabled
        if enabled && (key == "Navigator" || key == "Swatches") { compactOverview = true }
        if enabled && key == "Wheel" { compactOverview = false }
        commitLayout()
    }
    @objc private func editLayout() {
        let panel = NSAlert()
        panel.messageText = L10n.t("面板配置")
        let control = NSPopUpButton(frame: NSRect(x: 0, y: 40, width: 312, height: 28), pullsDown: false)
        control.addItems(withTitles: [L10n.t("依視窗寬度調整"),L10n.t("單欄"),L10n.t("雙欄")])
        control.selectItem(at: (0...2).contains(prefs.layout) ? prefs.layout : 0)
        let width = NSTextField(string: String(prefs.shelfWidth))
        width.frame = NSRect(x: 226, y: 4, width: 80, height: 24)
        let text = NSTextField(labelWithString: L10n.t("左欄寬度（0 自動）"))
        text.frame = NSRect(x: 4,y: 4,width: 214,height: 22)
        let content = NSView(frame: NSRect(x: 0, y: 0, width: 320, height: 72))
        for v in [width, text, control] as [NSView] { content.addSubview(v) }
        panel.accessoryView = content
        panel.informativeText = L10n.t("窄視窗會優先保留畫布空間。")
        panel.addButton(withTitle: L10n.t("套用"))
        panel.addButton(withTitle: L10n.t("取消"))
        guard panel.runModal() == .alertFirstButtonReturn else { return }
        guard let n = Int(width.stringValue), n == 0 || (178...285).contains(n) else {
            alert(L10n.t("數值超出範圍"), "0, 178 – 285"); return
        }
        prefs.shelfWidth = n
        prefs.layout = control.indexOfSelectedItem
        commitLayout()
    }
    @objc private func resetLayout() {
        prefs.visibility.removeAll()
        prefs.shelfWidth = 0
        prefs.layout = 0
        compactOverview = false
        commitLayout()
    }
    private func commitLayout() {
        collapsed = false
        canvas.finish()
        updateLayout()
        window.makeFirstResponder(canvas)
        refresh("", rebuildLayers: false)
        saveStagePreferences()
    }

    @objc private func closeTab() { closeDocument() }
    @objc private func documentChanged() {
        let i = documentPicker.indexOfSelectedItem
        guard openDrawings.indices.contains(i) else { return }
        focusDocument(openDrawings[i])
        syncDocumentMenu()
    }
    private func syncDocumentMenu() {
        let docs = openDrawings
        let multiple = docs.count > 1
        if multiple {
            let labels = docs.enumerated().map { index, item in
                "\(index + 1)  " + item.name + (item.dirty ? " •" : "")
            }
            if titles != labels {
                titles = labels
                documentPicker.removeAllItems()
                documentPicker.addItems(withTitles: titles)
            }
            if let i = docs.firstIndex(where: { $0 === doc }) {
                documentPicker.selectItem(at: i)
                documentPicker.toolTip = titles[i]
            }
        }
        documentPicker.isHidden = !multiple
        closeButton.isHidden = !multiple
        guard stagedDocument !== doc else { return }
        stagedDocument = doc
        let ids = Set(docs.map { ObjectIdentifier($0) })
        documentPhases = documentPhases.filter { ids.contains($0.key) }
        if let saved = documentPhases[ObjectIdentifier(doc)],
           let kind = Self.deskSpec.workflows.firstIndex(where: { $0.key == saved.0 }),
           let step = Self.deskSpec.workflows[kind].stages.firstIndex(where: { $0.key == saved.1 }) {
            selectPhase(kind, step)
        } else {
            selectPhase(workflowIndex, phaseIndex)
        }
    }

    private func buildMenu() {
        let main = NSMenu()
        let app = NSMenuItem()
        app.submenu = NSMenu(title: "Irism")
        let settingsItem = NSMenuItem(title: L10n.t("語言設定…"), action: #selector(languageSettings), keyEquivalent: ",")
        settingsItem.target = self
        app.submenu?.addItem(settingsItem)
        let bindings = NSMenuItem(title: L10n.t("快捷鍵設定…"), action: #selector(editShortcuts), keyEquivalent: "")
        bindings.target = self
        app.submenu?.addItem(bindings)
        app.submenu?.addItem(.separator())
        app.submenu?.addItem(withTitle: L10n.t("結束 Irism"), action: #selector(NSApplication.terminate(_:)),
                             keyEquivalent: "q")
        main.addItem(app)
        main.addItem(menu(L10n.t("檔案"), [
            (L10n.t("新增畫布…"),"n",#selector(newDocument)), (L10n.t("開啟…"),"o",#selector(openDocument)),
            (L10n.t("開啟復原草稿…"),"",#selector(recoverDocument)),
            (L10n.t("載入 Irism 筆刷…"),"",#selector(loadBrushes)),
            (L10n.t("另存原生副本…"),"s",#selector(saveDocument)), (L10n.t("匯出白底 PNG…"),"",#selector(exportPNG))
        ]))
        main.addItem(menu(L10n.t("編輯"), [
            (L10n.t("復原"),"z",#selector(undoStroke)), (L10n.t("重做"),"Z",#selector(redoStroke)),
            (L10n.t("剪下"),"x",#selector(cutPixels)), (L10n.t("複製"),"c",#selector(copyPixels)),
            (L10n.t("合併複製"),"C",#selector(copyMerged)), (L10n.t("貼至新圖層"),"v",#selector(pastePixels)),
            (L10n.t("清除選取內容"),"",#selector(clearSelected))
        ]))
        main.addItem(menu(L10n.t("工具"), [
            (L10n.t("返回畫筆"),"b",#selector(brushMode)),
            (L10n.t("墨筆"),"p",#selector(ink)), (L10n.t("鉛筆"),"n",#selector(pencil)), (L10n.t("橡皮擦"),"e",#selector(erase)),
            (L10n.t("縮小筆徑"),"[",#selector(smaller)), (L10n.t("放大筆徑"),"]",#selector(bigger)),
            (L10n.t("矩形選取"),"m",#selector(rectangle)), (L10n.t("橢圓選取"),"",#selector(ellipse)),
            (L10n.t("套索"),"l",#selector(lasso)), (L10n.t("魔術棒"),"w",#selector(wand)),
            (L10n.t("填色"),"g",#selector(bucket)), (L10n.t("移動"),"v",#selector(translate)),
            (L10n.t("滴管"),"i",#selector(pick))
        ]))
        main.addItem(menu(L10n.t("輔助"), [
            (L10n.t("3D 人偶編輯器…"),"",#selector(editFigure)),
            (L10n.t("筆刷編輯器…"),"",#selector(editBrush)),
            (L10n.t("重設與復原"),"",#selector(manageBrushes)),
            (L10n.t("上一階段"),"",#selector(previousPhase)),
            (L10n.t("下一階段"),"",#selector(nextPhase))
        ]))
        if let tools = main.items.last?.submenu { addStageMenu(to: tools) }
        main.addItem(menu(L10n.t("圖層"), [
            (L10n.t("新增點陣圖層"),"N",#selector(newLayer)), (L10n.t("複製圖層"),"j",#selector(duplicate)),
            (L10n.t("刪除圖層…"),"",#selector(deleteLayer)), (L10n.t("上移一層"),"",#selector(raiseLayer)),
            (L10n.t("下移一層"),"",#selector(lowerLayer)), (L10n.t("切換顯示"),"",#selector(toggle)),
            (L10n.t("鎖定透明度"),"",#selector(lockAlpha)), (L10n.t("鎖定圖層"),"",#selector(lockLayer)),
            (L10n.t("設為參照圖層"),"",#selector(referenceLayer)), (L10n.t("剪裁至下層"),"",#selector(clipLayer))
        ]))
        main.addItem(menu(L10n.t("選取範圍"), [
            (L10n.t("全選"),"a",#selector(selectAllPixels)), (L10n.t("取消選取"),"d",#selector(deselect)),
            (L10n.t("重新選取"),"D",#selector(reselectPixels)),
            (L10n.t("反轉選取"),"",#selector(invert)), (L10n.t("擴張／收縮…"),"",#selector(expand)),
            (L10n.t("羽化…"),"",#selector(feather)), (L10n.t("填滿選取範圍"),"",#selector(fillSelected))
        ]))
        main.addItem(menu(L10n.t("變形"), [
            (L10n.t("移動選取區或圖層"),"",#selector(translate)),
            (L10n.t("水平翻轉"),"",#selector(flipX)), (L10n.t("垂直翻轉"),"",#selector(flipY)),
            (L10n.t("旋轉…"),"",#selector(rotate)), (L10n.t("縮放…"),"",#selector(resample))
        ]))
        main.addItem(menu(L10n.t("顯示"), [
            (L10n.t("工作區面板…"),"k",#selector(showPanel)),
            (L10n.t("置中"),"0",#selector(fit)), (L10n.t("放大"),"=",#selector(zoomIn)), (L10n.t("縮小"),"-",#selector(zoomOut)),
            (L10n.t("顯示或隱藏側邊面板"),"",#selector(togglePalette))
        ]))
        addPanelMenu(to: main)
        let workspace = NSMenu(title: L10n.t("工作室"))
        let entry = NSMenuItem(title: workspace.title, action: nil, keyEquivalent: "")
        entry.submenu = workspace
        main.addItem(entry)
        for list in [workspace,workspaceMenu] {
            let item = NSMenuItem(title: L10n.t("工作區面板…"), action: #selector(showPanel), keyEquivalent: "")
            item.target = self
            list.addItem(item)
            list.addItem(.separator())
            MacTools.install(on: self, menu: list)
        }
        if let files = main.item(withTitle: L10n.t("檔案"))?.submenu {
            MacFiles.install(on: self, menu: files)
            files.addItem(.separator())
            let list = NSMenuItem(title: openMenu.title, action: nil, keyEquivalent: "")
            list.submenu = openMenu
            files.addItem(list)
            let next = files.addItem(withTitle: L10n.t("下一份文件"), action: #selector(nextDocument), keyEquivalent: "\t")
            next.target = self
            next.keyEquivalentModifierMask = [.control]
            let previous = files.addItem(withTitle: L10n.t("上一份文件"), action: #selector(previousDocument), keyEquivalent: "\t")
            previous.target = self
            previous.keyEquivalentModifierMask = [.control, .shift]
            let close = files.addItem(withTitle: L10n.t("關閉目前文件"), action: #selector(closeDocument), keyEquivalent: "w")
            close.target = self
            close.keyEquivalentModifierMask = [.command]
        }
        NSApp.mainMenu = main
    }
    @objc private func popWorkspace(_ sender: NSButton) {
        canvas.finish()
        workspaceMenu.popUp(positioning: nil, at: CGPoint(x: 0, y: sender.bounds.maxY), in: sender)
    }
    @objc private func editFigure() {
        canvas.finish()
        FigureEditor.show(self)
    }
    @objc private func showPanel() {
        canvas.finish()
        WorkspacePanel.show(self)
    }
    @objc private func manageBrushes() {
        canvas.finish()
        let menu = NSMenu()
        for (i,label) in ["重設目前筆刷","還原所有內建筆刷","移除所有匯入筆刷","筆刷庫恢復原廠設定","復原上次筆刷庫變更"].enumerated() {
            if i >= 3 { menu.addItem(.separator()) }
            let item = menu.addItem(withTitle: L10n.t(label), action: #selector(resetLibrary(_:)), keyEquivalent: "")
            item.target = self
            item.tag = i+1312
        }
        menu.popUp(positioning:nil, at:NSEvent.mouseLocation, in:nil)
    }

    @objc private func resetLibrary(_ sender: NSMenuItem) {
        guard let folder=settingsDirectory, !canvas.interacting else { return }
        let op=sender.tag
        let panel=NSAlert()
        panel.messageText=sender.title
        let warn = op == 1315 ? L10n.t("將移除自製、匯入筆刷及所有筆刷收藏。") + "\n" : ""
        panel.informativeText = warn + L10n.t(op == 1316 ? "交換目前筆刷庫與上次備份。" : "會先備份筆刷庫和收藏，僅保留上一份。")
        panel.addButton(withTitle:L10n.t("取消"))
        panel.addButton(withTitle:L10n.t("套用"))
        guard panel.runModal() == .alertSecondButtonReturn else {return}
        let saved = Int(doc.brushID) | (max(1,Int(doc.size.rounded())) << 8) | (Int(doc.opacity) << 20)
        guard brushCommand(UInt32(op),saved,folder.path) else {
            let message = op == 1316 ? "沒有可復原的備份，或筆刷庫已變更。" : "無法套用筆刷設定"
            alert(sender.title,L10n.t(message))
            return
        }
        let packed=doc.info(1317)
        let id=UInt32(packed & 255)
        let diameter=(packed >> 8) & 4095
        let alpha=(packed >> 20) & 255
        if op == 1313 || op == 1315 {
            tipSizes.removeAll()
        }
        doc.setBrush(id)
        _ = brushCommand(1300, currentStageSlot)
        applyEditedBrush(id,size:diameter,opacityPercent:max(1,(alpha*100+127)/255),rebuild:true)
        canvas.report(sender.title)
    }

    private static let brushActions = [
        ("plus","新增自訂筆刷…"), ("plus.square.on.square","複製筆刷…"),
        ("square.and.arrow.down","匯入筆刷…"), ("square.and.arrow.up","匯出筆刷…"),
        ("slider.horizontal.3","筆刷編輯器…"), ("trash","刪除筆刷…")
    ]
    private func brushActionsBar() -> NSStackView {
        let items = Self.brushActions.enumerated().map { i, def -> NSView in
            let b=icon(def.0,L10n.t(def.1),#selector(brushButton(_:)),width:23)
            b.tag=i
            return b
        }
        let line=bar(items)
        line.spacing=1
        line.distribution = .equalSpacing
        return line
    }
    @objc private func brushButton(_ sender:NSButton) { runBrushAction(sender.tag) }
    @objc private func brushMenuAction(_ item:NSMenuItem) {
        let row = brushList.clickedRow
        if presetRows.indices.contains(row) {
            let index=presetRows[row]
            if index != brushes.indexOfSelectedItem { brushes.selectItem(at:index); tool() }
        }
        runBrushAction(item.tag)
    }
    private func runBrushAction(_ tag:Int) {
        canvas.finish()
        let id=doc.brushID
        switch tag {
        case 0,1:
            let create = tag == 0
            let panel=NSAlert()
            panel.messageText=L10n.t(Self.brushActions[tag].1)
            let field=NSTextField(string: create ? L10n.t("新筆刷") : tipName(id)+" "+L10n.t("副本"))
            let choices=NSPopUpButton(frame:.zero, pullsDown:false)
            let accessory=NSView(frame:NSRect(x:0,y:0,width:320,height:create ? 64 : 26))
            if create {
                choices.addItems(withTitles:[L10n.t("圓形"),L10n.t("扁頭"),L10n.t("榛形"),L10n.t("斜切"),L10n.t("自動"),L10n.t("透明度"),L10n.t("深色"),L10n.t("彩色")])
                choices.frame=NSRect(x:0,y:0,width:320,height:26)
                accessory.addSubview(choices)
                panel.informativeText=L10n.t("筆尖形狀")+" / "+L10n.t("從圖層建立筆尖")
            }
            field.frame=NSRect(x:0,y:create ? 36 : 0,width:320,height:26)
            accessory.addSubview(field)
            panel.accessoryView=accessory
            panel.addButton(withTitle:L10n.t("建立"))
            panel.addButton(withTitle:L10n.t("取消"))
            panel.window.initialFirstResponder=field
            guard panel.runModal() == .alertFirstButtonReturn else{return}
            let name=field.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
            let packed=Int(id) | (Int(doc.size.rounded()) << 8) | (Int(doc.opacity) << 20)
            guard !name.isEmpty, name.utf8.count <= 180, !name.utf8.contains(0),
                brushCommand(create ? 944 : 949,create ? (choices.indexOfSelectedItem + 4) % 8 : packed,name) else {
                alert(panel.messageText,L10n.t(create ? "請先選取有圖案的點陣圖層。" : "無法加入筆刷，請確認檔案、名稱或可用空間。"))
                return
            }
            let size=Int(doc.size.rounded()), opacityPercent=opacity.integerValue
            let next=UInt32(19+doc.info(17))
            brushSearch.stringValue=""
            applyEditedBrush(next,size:create ? doc.defaultDiameter(next) : size,
                             opacityPercent:create ? 100 : opacityPercent,rebuild:true)
            if create { editBrush() }
        case 2: loadBrushes()
        case 3:
            guard id>=10, doc.info(940 + id) & 4 != 0 else {
                alert(L10n.t("匯出筆刷…"),L10n.t("這支筆刷無法匯出。")); return
            }
            let panel=NSSavePanel()
            panel.allowedContentTypes=[UTType(filenameExtension:"irbrush") ?? .data]
            panel.nameFieldStringValue=tipName(id).replacingOccurrences(of:"/",with:"-")+".irbrush"
            panel.message=L10n.t("僅限內建或自製筆刷，不包含尺寸與不透明度")
            guard panel.runModal() == .OK, let url=panel.url else{return}
            if !brushCommand(947,Int(id),url.path){alert(L10n.t("匯出筆刷…"),L10n.t("無法匯出筆刷，請確認素材與檔名"))}
        case 4: editBrush()
        case 5:
            guard doc.extraTip != nil else {
                alert(L10n.t("刪除筆刷…"),L10n.t("內建筆刷請先複製再編輯副本。")); return
            }
            let item=NSMenuItem(title:L10n.t("移除目前筆刷…"),action:nil,keyEquivalent:"")
            item.tag=130700
            favouriteAction(item)
        default:break
        }
    }
    private func droppedBrushURLs(_ info:NSDraggingInfo) -> [URL] {
        let paths=info.draggingPasteboard.readObjects(forClasses:[NSURL.self],options:[.urlReadingFileURLsOnly:true]) as? [URL] ?? []
        guard paths.count<=32, paths.allSatisfy({ ["irbrush","irbrushset","sut","abr","brush","brushset","png"].contains($0.pathExtension.lowercased()) }) else{return []}
        return paths
    }
    func tableView(_ tableView:NSTableView,validateDrop info:NSDraggingInfo,proposedRow row:Int,
                   proposedDropOperation dropOperation:NSTableView.DropOperation) -> NSDragOperation {
        guard tableView === brushList, !droppedBrushURLs(info).isEmpty, !canvas.interacting else{return []}
        tableView.setDropRow(-1,dropOperation:.on)
        return .copy
    }
    func tableView(_ tableView:NSTableView,acceptDrop info:NSDraggingInfo,row:Int,
                   dropOperation:NSTableView.DropOperation) -> Bool {
        guard tableView === brushList, !canvas.interacting else{return false}
        let before=doc.info(17)
        for url in droppedBrushURLs(info) { MacFiles.loadBrushFile(self,url) }
        return doc.info(17)>before
    }


    @objc private func editBrush() {
        canvas.finish()
        BrushEditor.show(self)
    }
    @objc private func languageSettings() {
        canvas.finish()
        L10n.choose()
    }
    private func brushCommand(_ op: UInt32, _ index: Int = 0, _ text: String = "") -> Bool {
        guard let arg = Int32(exactly: index), !canvas.interacting else { return false }
        return text.withCString { iw_command(doc.paletteSession, op, arg, $0) }
    }

    private func saveBrushPreferences() {
        guard preferencesReady, let folder = settingsDirectory else { return }
        if !brushCommand(1311, 0, folder.path) {
            canvas.report(L10n.t("未能儲存筆刷偏好"))
        }
    }
    private func loadBrushPreferences() {
        if let folder = settingsDirectory, brushCommand(1310, 0, folder.path) { rebuildBrushes() }
        _ = brushCommand(1300, currentStageSlot)
    }

    // Runs only on a hidden, isolated AppKit window before preferences are enabled.
    func deskSmoke() -> Bool {
        guard !preferencesReady, !window.isVisible, !canvas.interacting,
              workflowIndex == 0, phaseIndex == 0, currentWorkflow.key == "blank",
              let art = Self.deskSpec.workflows.firstIndex(where: { $0.key == "art" }),
              let comic = Self.deskSpec.workflows.firstIndex(where: { $0.key == "comic" }),
              let draft = Self.deskSpec.workflows[art].stages.firstIndex(where: { $0.key == "art.draft" }),
              let frames = Self.deskSpec.workflows[comic].stages.firstIndex(where: { $0.key == "comic.frames" })
        else { return false }
        let original = prefs, originalTips = tipSizes, originalPen = previousPen
        let oldSize = canvas.bounds.width, revision = doc.revision
        rememberStage()
        defer {
            switchPhase(0, 0)
            previousPen = originalPen
            tipSizes = originalTips
            prefs = original
            documentPhases.removeAll()
            collapsed = false
            updateLayout()
        }
        switchPhase(art, draft)
        guard doc.brushID == 13, doc.info(1300) == 1 else { return false }
        brushSize.integerValue = 37
        opacity.integerValue = 72
        settings()
        rememberStage()
        switchPhase(comic, frames)
        guard canvas.tool.rawValue == 20, doc.info(1300) == 5 else { return false }
        switchPhase(art, preferredPhase(art))
        guard doc.size == 37, opacity.integerValue == 72, doc.brushID == 13 else { return false }
        prefs.visibility["Brush"] = false
        prefs.visibility["Layers"] = false
        updateLayout()
        guard inspector.isHidden, !shelf.isHidden, canvas.bounds.width >= oldSize else { return false }
        togglePalette()
        guard shelf.isHidden, colourDock.isHidden, canvas.bounds.width > oldSize else { return false }
        togglePalette()
        guard inspector.isHidden, !shelf.isHidden, !colourDock.isHidden else { return false }
        print("PASS  Mac workflow stages, brush preferences and panel visibility")
        return doc.revision == revision
    }

    private func restoreDesk() {
        // The hidden AppKit smoke window never calls this entry point.
        installShortcuts()
        if let folder = Drawing.Recovery.folder?.deletingLastPathComponent().appendingPathComponent("Brushes") {
            do {
                try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true,
                                                       attributes: [.posixPermissions: 0o700])
                settingsDirectory = folder
            } catch {
                canvas.report(L10n.t("未能儲存筆刷偏好"))
            }
        }
        loadBrushPreferences()
        let defaults = UserDefaults.standard
        if let data = defaults.data(forKey: Self.deskKey), data.count <= 256 * 1024,
           let saved = try? JSONDecoder().decode(DeskPrefs.self, from: data) {
            prefs = saved
            prefs.controls = prefs.controls.filter { $0.value.valid }
        } else if let old = defaults.dictionary(forKey: Self.stagesKey) {
            migrateDesk(old)
        }
        compactOverview = prefs.compactOverview
        let index = Self.deskSpec.workflows.firstIndex(where: { $0.key == prefs.kind }) ?? 0
        stagedDocument = doc
        switchPhase(index, preferredPhase(index))
        preferencesReady = true
        updateLayout()
    }

    private func migrateDesk(_ old: [String: Any]) {
        let flows = Self.deskSpec.workflows
        if let kind = old["kind"] as? Int, let flow = flows.first(where: { $0.id == kind }) {
            prefs.kind = flow.key
        }
        for (kind, number) in ((old["steps"] as? [Int]) ?? []).enumerated() {
            guard let flow = flows.first(where: { $0.id == kind }),
                  let stage = flow.stages.first(where: { $0.id == number }) else { continue }
            prefs.stages[flow.key] = stage.key
        }
        for row in (old["tools"] as? [[Int]] ?? []) where row.count == 4 {
            guard let flow = flows.first(where: { $0.id == row[0] / 10 }),
                  let stage = flow.stages.first(where: { $0.id == row[0] % 10 }),
                  let tip = UInt32(exactly: row[1]), let tool = UInt32(exactly: row[2]) else { continue }
            let setting = StageControls(tip: tip, tool: tool, diameter: row[3], opacity: 100,
                                        combine: 0, tolerance: 16, sample: 1, stabilization: 101, flow: 101)
            if setting.valid { prefs.controls[flow.key + "/" + stage.key] = setting }
        }
    }

    private func preferredPhase(_ index: Int) -> Int {
        let flow = Self.deskSpec.workflows[index]
        return flow.stages.firstIndex(where: { $0.key == prefs.stages[flow.key] }) ?? 0
    }

    // Only stable preset IDs can be applied across files. Imported tips have
    // session-local handles and are invalidated whenever the shelf is replaced.
    private func rememberStage() {
        let item = StageControls(tip: doc.brushID, tool: canvas.tool.rawValue,
                                 diameter: max(1, Int(doc.size.rounded())),
                                 opacity: max(1, Int((Double(doc.opacity) / 2.55).rounded())),
                                 combine: doc.info(40), tolerance: doc.info(41), sample: doc.info(42),
                                 stabilization: doc.info(43), flow: doc.info(44))
        prefs.kind = currentWorkflow.key
        prefs.stages[currentWorkflow.key] = currentStage.key
        documentPhases[ObjectIdentifier(doc)] = (currentWorkflow.key, currentStage.key)
        if item.tip >= 20 && item.tip < 148 {
            extrasByStage[stageKey] = item
        } else if item.valid {
            extrasByStage[stageKey] = nil
            prefs.controls[stageKey] = item
        }
    }
    private func saveStagePreferences() {
        guard preferencesReady, !restoringStage, stagedDocument === doc else { return }
        delayedPreferences?.cancel()
        delayedPreferences = nil
        rememberStage()
        prefs.compactOverview = compactOverview
        if let data = try? JSONEncoder().encode(prefs) {
            UserDefaults.standard.set(data, forKey: Self.deskKey)
        }
    }
    private func queueStagePreferences() {
        guard preferencesReady, !restoringStage, stagedDocument === doc else { return }
        delayedPreferences?.cancel()
        let work = DispatchWorkItem { [weak self] in self?.saveStagePreferences() }
        delayedPreferences = work
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.35, execute: work)
    }

    private func selectPhase(_ kind: Int, _ step: Int) {
        workflowIndex = kind
        phaseIndex = step
        _ = brushCommand(1300, currentStageSlot)
        phase.removeAllItems()
        phase.addItems(withTitles: Self.steps[kind])
        workflow.selectItem(at: kind)
        phase.selectItem(at: step)
        phase.isEnabled = currentWorkflow.stages.count > 1
        phase.isHidden = !phase.isEnabled
    }

    private func switchPhase(_ kind: Int, _ step: Int) {
        guard Self.steps.indices.contains(kind), Self.steps[kind].indices.contains(step) else { return }
        canvas.finish()
        if preferencesReady { rememberStage() }
        restoringStage = true
        selectPhase(kind, step)
        let saved = extrasByStage[stageKey] ?? prefs.controls[stageKey]
        let tip = saved?.tip ?? currentStage.brush
        let tool = Drawing.Tool(rawValue: saved?.tool ?? currentStage.tool) ?? .brush
        // No document edits, layer changes or modal tools on stage entry.
        useBrush(tip)
        if let saved {
            brushSize.maxValue = Double(max(256, saved.diameter))
            brushSize.integerValue = saved.diameter
            opacity.integerValue = saved.opacity
            settings()
            _ = doc.edit(.combine, saved.combine)
            _ = doc.edit(.tolerance, saved.tolerance)
            _ = doc.edit(.sample, saved.sample)
            _ = doc.edit(.stabilizer, saved.stabilization == 101 ? -1 : saved.stabilization)
            _ = doc.edit(.flow, saved.flow == 101 ? -1 : saved.flow)
        }
        activate(tool)
        restoringStage = false
        saveStagePreferences()
    }
    @objc private func workflowChanged() {
        let index = workflow.indexOfSelectedItem
        guard Self.steps.indices.contains(index) else { return }
        switchPhase(index, preferredPhase(index))
    }
    @objc private func phaseChanged() { switchPhase(workflowIndex, phase.indexOfSelectedItem) }
    private func navigateStage(_ id: Int) {
        guard let step = currentWorkflow.stages.firstIndex(where: { $0.id == id }),
              step != phaseIndex else { return }
        switchPhase(workflowIndex, step)
    }
    @objc private func previousPhase() { navigateStage(currentStage.prev) }
    @objc private func nextPhase() { navigateStage(currentStage.next) }
    private func bar(_ items: [NSView]) -> NSStackView {
        let row = NSStackView(views: items)
        row.orientation = .horizontal
        row.alignment = .centerY
        row.spacing = 5
        row.translatesAutoresizingMaskIntoConstraints = false
        return row
    }

    private func heading(_ text: String) -> NSTextField {
        let field = NSTextField(labelWithString: "   " + text)
        field.font = .systemFont(ofSize: 12, weight: .semibold)
        field.textColor = InkDesk.ink
        field.drawsBackground = true
        field.backgroundColor = InkDesk.header
        field.translatesAutoresizingMaskIntoConstraints = false
        field.heightAnchor.constraint(equalToConstant: 23).isActive = true
        return field
    }

    private lazy var favourites = button(L10n.t("☆ 常用筆刷"), #selector(openFavourites))
    private func tipName(_ id: UInt32) -> String {
        if let tip = Drawing.Tip(rawValue: id) { return tip.title }
        if id >= 20 && Int(id - 20) < doc.info(17) { return doc.extraName(id) }
        return L10n.t("筆刷")
    }
    @objc private func openFavourites() {
        canvas.finish()
        let menu = NSMenu()
        menu.autoenablesItems = false
        func entry(_ parent: NSMenu, _ text: String, _ op: Int, _ row: Int = 0, _ enabled: Bool = true) {
            let item = parent.addItem(withTitle: text, action: #selector(favouriteAction), keyEquivalent: "")
            item.tag = op * 100 + row
            item.isEnabled = enabled
            item.target = self
        }
        let count = min(16, doc.info(1301))
        entry(menu, L10n.t("收藏目前筆刷") + "  ·  " + Self.steps[workflowIndex][phaseIndex], 1301, 0, count < 16)
        if count > 0 {
            menu.addItem(.separator())
            let manage = NSMenu()
            for i in 0..<count {
                let id = UInt32(doc.info(UInt32(1320 + i)))
                let title = "\(i+1)   " + tipName(id) + "   \(doc.info(UInt32(1340 + i))) px"
                entry(menu, title, 1302, i)
                let node = manage.addItem(withTitle: title, action: nil, keyEquivalent: "")
                let actions = NSMenu()
                actions.autoenablesItems = false
                node.submenu = actions
                entry(actions, L10n.t("上移"), 1304, i, i > 0)
                entry(actions, L10n.t("下移"), 1305, i, i + 1 < count)
                entry(actions, L10n.t("取消收藏"), 1303, i)
            }
            menu.addItem(.separator())
            menu.addItem(withTitle: L10n.t("整理收藏"), action: nil, keyEquivalent: "").submenu = manage
            entry(menu, L10n.t("匯出收藏筆刷組…"), 1308)
        }
        if doc.extraTip != nil {
            menu.addItem(.separator())
            entry(menu, L10n.t("重新命名目前筆刷…"), 1306)
            entry(menu, L10n.t("移除目前筆刷…"), 1307)
        }
        menu.addItem(.separator())
        menu.addItem(withTitle:L10n.t("筆刷編輯器…"),action:#selector(editBrush),keyEquivalent:"").target=self
        menu.addItem(withTitle:L10n.t("重設與復原"),action:#selector(manageBrushes),keyEquivalent:"").target=self
        menu.popUp(positioning: nil, at: CGPoint(x: 0, y: favourites.bounds.height), in: favourites)
    }

    @objc private func favouriteAction(_ sender: NSMenuItem) {
        let op = UInt32(sender.tag / 100), row = sender.tag % 100
        var arg = row, text = ""
        switch op {
        case 1301:
            arg = Int(doc.brushID)
            text = "\(brushSize.integerValue) \(doc.opacity)"
        case 1306, 1307:
            guard let id = doc.extraTip else { return }
            arg = Int(id)
            let panel = NSAlert()
            panel.messageText = sender.title
            let field = NSTextField(string: doc.brushName(id))
            if op == 1306 {
                field.frame = NSRect(x: 0, y: 0, width: 285, height: 26)
                panel.accessoryView = field
                panel.window.initialFirstResponder = field
            } else {
                panel.informativeText = tipName(id)
            }
            panel.addButton(withTitle: L10n.t("取消"))
            panel.addButton(withTitle: op == 1306 ? L10n.t("套用") : L10n.t("移除"))
            guard panel.runModal() == .alertSecondButtonReturn else { return }
            if op == 1306 { text = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines) }
        case 1308:
            let panel = NSSavePanel()
            panel.allowedContentTypes = [UTType(filenameExtension: "irbrushset") ?? .data]
            panel.nameFieldStringValue = "Irism-" + Self.steps[workflowIndex][phaseIndex] + ".irbrushset"
            guard panel.runModal() == .OK, let url = panel.url else { return }
            guard url.pathExtension.lowercased() == "irbrushset", !FileManager.default.fileExists(atPath: url.path) else {
                alert(L10n.t("目標已存在"), L10n.t("請另選新的檔名。"))
                return
            }
            text = url.path
        default: break
        }
        guard brushCommand(op, arg, text) else {
            alert(sender.title, op == 1308 ? L10n.t("只能匯出允許再散布的內建或自製筆刷。") : L10n.t("無法套用筆刷設定"))
            return
        }
        switch op {
        case 1302:
            let id = UInt32(doc.info(UInt32(1320 + row)))
            let size = doc.info(UInt32(1340 + row))
            let percent = (doc.info(UInt32(1360 + row)) * 100 + 127) / 255
            applyEditedBrush(id, size: size, opacityPercent: percent, rebuild: false)
        case 1306: rebuildBrushes()
        case 1307:
            doc.setBrush(0)
            rebuildBrushes()
            useBrush(0)
        case 1308: canvas.report(L10n.t("已匯出副本"))
        default: break
        }
        saveBrushPreferences()
        refreshWorkspace()
    }

    private func setupShelf() {
        sample.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        sample.widthAnchor.constraint(lessThanOrEqualToConstant: 159).isActive = true
        shelf.translatesAutoresizingMaskIntoConstraints = false
        let title = heading(L10n.t("✎  輔助工具"))
        let props = heading(L10n.t("☷  工具屬性"))
        let sizes = heading(L10n.t("●  筆刷尺寸"))
        let find = brushSearch
        find.placeholderString = L10n.t("搜尋筆刷")
        find.font = .systemFont(ofSize: 12)
        find.delegate = self
        find.bezelStyle = .roundedBezel
        find.drawsBackground = true
        find.backgroundColor = InkDesk.field
        find.textColor = InkDesk.ink
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.borderType = .noBorder
        let col = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("presets"))
        col.width = 164
        brushList.addTableColumn(col)
        brushList.headerView = nil
        brushList.rowHeight = 28
        brushList.style = .plain
        brushList.intercellSpacing = NSSize(width: 0, height: 1)
        brushList.backgroundColor = InkDesk.panel
        brushList.dataSource = self
        brushList.delegate = self
        brushList.target = self
        brushList.action = #selector(choosePreset)
        brushList.registerForDraggedTypes([.fileURL])
        let commands = NSMenu()
        for (i,item) in Self.brushActions.enumerated() {
            let action = commands.addItem(withTitle:L10n.t(item.1), action:#selector(brushMenuAction(_:)), keyEquivalent:"")
            action.target=self
            action.tag=i
        }
        brushList.menu=commands
        brushList.doubleAction = #selector(editBrush)
        scroll.documentView = brushList
        func setting(_ name: String, _ value: NSTextField, _ slider: NSSlider) -> NSStackView {
            let caption = NSTextField(labelWithString: name)
            caption.font = .systemFont(ofSize: 12)
            caption.textColor = InkDesk.hint
            value.alignment = .right
            value.font = .monospacedDigitSystemFont(ofSize: 11, weight: .medium)
            value.textColor = InkDesk.ink
            value.backgroundColor = InkDesk.field
            value.drawsBackground = true
            value.widthAnchor.constraint(equalToConstant: 50).isActive = true
            let label = bar([caption, NSView(), value])
            slider.controlSize = .small
            slider.trackFillColor = InkDesk.accent
            let group = NSStackView(views: [label, slider])
            group.orientation = .vertical
            group.alignment = .leading
            group.spacing = 1
            label.widthAnchor.constraint(equalTo: group.widthAnchor).isActive = true
            slider.widthAnchor.constraint(equalTo: group.widthAnchor).isActive = true
            return group
        }
        let reset = button(L10n.t("還原預設"), #selector(defaultFeel))
        let base = bar([color, icon("slider.horizontal.3",L10n.t("筆刷編輯器"),#selector(editBrush),width: 23),
                        NSView(), reset])
        let controls = [setting(L10n.t("筆刷尺寸"), sizeLabel, brushSize), setting(L10n.t("不透明度"), opacityLabel, opacity),
                        setting(L10n.t("流量"), flowLabel, flow), setting(L10n.t("手震修正"), stableLabel, stabilizer)]
        func sizeRow(_ values: [Int]) -> NSStackView {
            let row = bar(values.map { n -> NSView in
                let b = button(String(n), #selector(pickDiameter))
                b.tag = n
                b.toolTip = "\(n) px"
                b.controlSize = .small
                return b
            })
            row.distribution = .fillEqually
            row.spacing = 1
            return row
        }
        let small = sizeRow([1,2,3,5,8]), medium = sizeRow([10,15,20,30,50])

        var group = "Brush"
        func add(_ v: NSView, _ h: CGFloat, inset: CGFloat = 8, gap: CGFloat = 4) {
            shelf.addSubview(v)
            v.translatesAutoresizingMaskIntoConstraints = false
            v.leadingAnchor.constraint(equalTo: shelf.leadingAnchor, constant: inset).isActive = true
            v.trailingAnchor.constraint(equalTo: shelf.trailingAnchor, constant: -inset).isActive = true
            shelfRows.append((group,v,gap))
            if h > 0 { v.heightAnchor.constraint(equalToConstant: h).isActive = true }
        }
        add(title, 0, inset: 1, gap: 1)
        add(brushes, 23)
        add(find, 23)
        add(scroll, 0, inset: 4)
        add(brushActionsBar(), 23, inset: 4)
        add(favourites, 22)
        group = "Properties"
        add(props, 0, inset: 1)
        add(base, 25)
        for group in controls { add(group, 35) }
        group = "Sizes"
        add(sizes, 0, inset: 1)
        add(small, 23)
        add(medium, 23, gap: 1)
        // Selection and fill have their own properties. Reuse the space
        // below the header so the wand never needs a wide horizontal strip.
        options.translatesAutoresizingMaskIntoConstraints = false
        shelf.addSubview(options)
        combine.controlSize = .small
        for i in 0..<4 { combine.setWidth(37, forSegment: i) }
        let optionRows = NSStackView(views: [combine, sample, sampling, selection])
        optionRows.orientation = .vertical
        optionRows.spacing = 10
        optionRows.alignment = .leading
        optionRows.translatesAutoresizingMaskIntoConstraints = false
        options.addSubview(optionRows)
        NSLayoutConstraint.activate([
            options.leadingAnchor.constraint(equalTo: shelf.leadingAnchor),
            options.trailingAnchor.constraint(equalTo: shelf.trailingAnchor),
            options.topAnchor.constraint(equalTo: props.bottomAnchor),
            options.bottomAnchor.constraint(equalTo: shelf.bottomAnchor),
            optionRows.leadingAnchor.constraint(equalTo: options.leadingAnchor, constant: 9),
            optionRows.topAnchor.constraint(equalTo: options.topAnchor, constant: 12),
            optionRows.trailingAnchor.constraint(lessThanOrEqualTo: options.trailingAnchor, constant: -8)
        ])
        filterPresets()
    }

    private func filterPresets() {
        let query = brushSearch.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        presetRows = brushes.itemArray.indices.filter {
            query.isEmpty || brushes.itemArray[$0].title.localizedCaseInsensitiveContains(query)
        }
        brushList.reloadData()
        syncPreset()
    }
    private func syncPreset() {
        if let row = presetRows.firstIndex(of: brushes.indexOfSelectedItem) {
            if brushList.selectedRow != row {
                brushList.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
                brushList.scrollRowToVisible(row)
            }
        } else { brushList.deselectAll(nil) }
    }
    func controlTextDidChange(_ obj: Notification) { filterPresets() }
    @objc private func choosePreset() {
        let row = brushList.selectedRow
        guard presetRows.indices.contains(row) else { return }
        brushes.selectItem(at: presetRows[row])
        tool()
    }
    @objc private func pickDiameter(_ sender: NSButton) {
        brushSize.integerValue = sender.tag
        settings()
        brushMode()
    }
    private func brushView(_ row: Int) -> NSView? {
        guard presetRows.indices.contains(row) else { return nil }
        let index = presetRows[row]
        let name = brushes.itemArray[index].title
        let label = NSTextField(labelWithString: name)
        label.lineBreakMode = .byTruncatingTail
        label.textColor = InkDesk.ink
        label.font = .systemFont(ofSize: 12)
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let glyphs = ["pencil.tip","pencil","eraser","paintbrush","hand.draw","drop","pencil.tip","pencil.tip","scribble","pencil",
                      "pencil","pencil.tip","wind","drop","drop.fill","paintbrush.fill"]
        let glyph = NSImageView()
        glyph.image = NSImage(systemSymbolName: index < glyphs.count ? glyphs[index] : "paintbrush",
                              accessibilityDescription: name)
        glyph.contentTintColor = InkDesk.hint
        glyph.widthAnchor.constraint(equalToConstant: 27).isActive = true
        let r = bar([glyph,label,NSView()])
        r.translatesAutoresizingMaskIntoConstraints = true
        r.spacing = 4
        r.toolTip = name
        return r
    }
    func tableView(_ tableView: NSTableView, rowViewForRow row: Int) -> NSTableRowView? {
        DeskRow()
    }

    private func setupOverview() {
        colourDock.translatesAutoresizingMaskIntoConstraints = false
        overview.translatesAutoresizingMaskIntoConstraints = false
        navigator.translatesAutoresizingMaskIntoConstraints = false
        swatches.translatesAutoresizingMaskIntoConstraints = false
        navigator.canvas = canvas
        navigator.toolTip = L10n.t("拖曳定位 · 滾輪縮放 · 雙擊置中")
        navigationScale.font = .monospacedDigitSystemFont(ofSize: 11, weight: .medium)
        navigationScale.textColor = InkDesk.accent
        navigationScale.alignment = .center
        let moveBar = bar([icon("minus", L10n.t("縮小"), #selector(zoomOut), width: 21),
                           icon("plus", L10n.t("放大"), #selector(zoomIn), width: 21),
                           icon("viewfinder", L10n.t("置中"), #selector(fit), width: 21),
                           button("1:1", #selector(actualPixels)), NSView(), navigationScale])
        moveBar.spacing = 5
        let navHeader = heading(L10n.t("▣  導航器"))
        let swatchHeader = bar([NSTextField(labelWithString: L10n.t("▦  標準色板")), NSView(),
                                icon("plus", L10n.t("＋ 加入色板"), #selector(pinColour), width: 24)])
        swatchHeader.spacing = 3
        swatches.toolTip = L10n.t("點選取色 · 最下排保留最近加入的 16 色")
        swatches.onSelect = { [weak self] rgb in
            guard let self, !self.canvas.interacting else { return }
            if self.canvas.spectrum.supported { self.canvas.spectrum.choose(rgb) }
            else {
                self.doc.rgb = rgb
                self.swatches.current = rgb
                self.color.color = InkDesk.rgb(Int(rgb))
            }
            self.window.makeFirstResponder(self.canvas)
        }
        canvas.previewChanged = { [weak self] image in self?.navigator.accept(image) }
        canvas.viewportChanged = { [weak self] in self?.navigator.needsDisplay = true }
        overviewRows = [navHeader,navigator,moveBar,swatchHeader,swatches]
        for v in overviewRows { overview.addSubview(v) }
        for row in [moveBar,swatchHeader] {
            row.leadingAnchor.constraint(equalTo: overview.leadingAnchor, constant: 9).isActive = true
            row.trailingAnchor.constraint(equalTo: overview.trailingAnchor, constant: -9).isActive = true
            row.heightAnchor.constraint(equalToConstant: 25).isActive = true
        }
        wheelTitle.font = .systemFont(ofSize: 12, weight: .semibold)
        wheelTitle.textColor = InkDesk.ink
        dockTitle.spacing = 4
        for v in [dockTitle,palette,overview] as [NSView] { colourDock.addSubview(v) }
        for v in [navHeader, navigator, swatches] as [NSView] {
            v.leadingAnchor.constraint(equalTo: overview.leadingAnchor, constant: 1).isActive = true
            v.trailingAnchor.constraint(equalTo: overview.trailingAnchor, constant: -1).isActive = true
        }
        for v in [palette,overview] as [NSView] {
            v.leadingAnchor.constraint(equalTo: colourDock.leadingAnchor, constant: 1).isActive = true
            v.trailingAnchor.constraint(equalTo: colourDock.trailingAnchor, constant: -1).isActive = true
        }
        NSLayoutConstraint.activate([
            navHeader.topAnchor.constraint(equalTo: overview.topAnchor),
            navigator.topAnchor.constraint(equalTo: navHeader.bottomAnchor),
            moveBar.topAnchor.constraint(equalTo: navigator.bottomAnchor),
            swatches.topAnchor.constraint(equalTo: swatchHeader.bottomAnchor),
            swatches.bottomAnchor.constraint(equalTo: overview.bottomAnchor, constant: -4),
            dockTitle.leadingAnchor.constraint(equalTo: colourDock.leadingAnchor, constant: 9),
            dockTitle.trailingAnchor.constraint(equalTo: colourDock.trailingAnchor, constant: -8),
            dockTitle.heightAnchor.constraint(equalToConstant: 26),
            palette.topAnchor.constraint(equalTo: dockTitle.bottomAnchor),
            palette.bottomAnchor.constraint(equalTo: colourDock.bottomAnchor)
        ])
    }

    private func visible(_ key: String) -> Bool {
        if let value = prefs.visibility[key] { return value }
        let spec = Self.deskSpec
        switch key {
        case "commands": return spec.commands
        case "tabs": return spec.tabs
        case "tools": return spec.tools
        default: return spec.panes.first(where: { $0.key == key })?.visible ?? true
        }
    }

    private func arrangeShelf() {
        NSLayoutConstraint.deactivate(shelfLayout)
        shelfLayout.removeAll(keepingCapacity: true)
        var last: NSView?
        for (key, item, gap) in shelfRows {
            item.isHidden = !visible(key)
            if item.isHidden {
                shelfLayout.append(item.topAnchor.constraint(equalTo: shelf.topAnchor))
                if item is NSScrollView { shelfLayout.append(item.heightAnchor.constraint(equalToConstant: 1)) }
            } else {
                shelfLayout.append(item.topAnchor.constraint(equalTo: last?.bottomAnchor ?? shelf.topAnchor, constant: gap))
                last = item
            }
        }
        if visible("Brush"), let last {
            shelfLayout.append(last.bottomAnchor.constraint(equalTo: shelf.bottomAnchor, constant: -7))
        }
        NSLayoutConstraint.activate(shelfLayout)
        shelf.isHidden = collapsed || last == nil
        shelfLeading?.constant = shelf.isHidden ? -(shelfWidth?.constant ?? 178) : 0
    }

    private func arrangeOverview() {
        let nav = visible("Navigator"), colors = visible("Swatches")
        // Keep the unused group well constrained but let the other use all available space.
        NSLayoutConstraint.deactivate(overviewLayout)
        for (i, v) in overviewRows.enumerated() { v.isHidden = i < 3 ? !nav : !colors }
        let move = overviewRows[2], title = overviewRows[3]
        if nav && colors {
            overviewLayout = [
                title.topAnchor.constraint(equalTo: move.bottomAnchor, constant: 3),
                swatches.heightAnchor.constraint(equalTo: overview.heightAnchor, multiplier: 0.38)
            ]
        } else {
            overviewLayout = [
                move.bottomAnchor.constraint(equalTo: overview.bottomAnchor),
                title.topAnchor.constraint(equalTo: overview.topAnchor)
            ]
        }
        NSLayoutConstraint.activate(overviewLayout)
    }

    private func arrangeDock() {
        guard let trailing = paletteWidth else { return }
        let body = window.contentLayoutRect
        let overviewOn = visible("Navigator") || visible("Swatches")
        let wheelOn = visible("Wheel")
        let layersOn = visible("Layers")
        let coloursOn = overviewOn || wheelOn
        let limit: CGFloat = prefs.layout == 2 ? 1150 : 1240
        let left = shelf.isHidden ? 0 : (shelfWidth?.constant ?? 178)
        let widths = Self.deskSpec.columns
        let first = CGFloat(min(286, max(247, widths[2])))
        let second = CGFloat(min(256, max(228, widths[3])))
        let wide = prefs.layout != 1 && body.width >= limit && body.height >= 640 &&
                   body.width - left - 44 - first - second >= 410
        let stacked = !wide && layersOn && coloursOn
        let combined = wide && overviewOn && wheelOn
        let coloursWidth: CGFloat = stacked ? 272 : first
        let layersWidth: CGFloat = stacked ? 272 : second
        NSLayoutConstraint.deactivate(dockConstraints)
        dockConstraints = [
            inspector.widthAnchor.constraint(equalToConstant: layersWidth),
            colourDock.widthAnchor.constraint(equalToConstant: coloursWidth)
        ]
        if stacked {
            dockConstraints += [
                colourDock.trailingAnchor.constraint(equalTo: inspector.trailingAnchor),
                colourDock.heightAnchor.constraint(equalTo: inspector.heightAnchor, multiplier: 1.35),
                inspector.topAnchor.constraint(equalTo: colourDock.bottomAnchor)
            ]
        } else {
            dockConstraints += [
                colourDock.trailingAnchor.constraint(equalTo: inspector.leadingAnchor),
                colourDock.bottomAnchor.constraint(equalTo: inspector.bottomAnchor),
                inspector.topAnchor.constraint(equalTo: colourDock.topAnchor)
            ]
        }
        if combined {
            let panes = Self.deskSpec.panes.filter { $0.column == 2 && visible($0.key) }
            let total = panes.reduce(0) { $0 + $1.weight }
            let light = panes.first(where: { $0.key == "Wheel" })?.weight ?? 0
            let proportion = CGFloat(total - light) / CGFloat(max(1, total))
            dockConstraints += [
                overview.topAnchor.constraint(equalTo: colourDock.topAnchor),
                overview.heightAnchor.constraint(equalTo: colourDock.heightAnchor, multiplier: min(0.52, max(0.31, proportion))),
                dockTitle.topAnchor.constraint(equalTo: overview.bottomAnchor)
            ]
        } else {
            dockConstraints += [
                dockTitle.topAnchor.constraint(equalTo: colourDock.topAnchor),
                overview.topAnchor.constraint(equalTo: dockTitle.bottomAnchor),
                overview.bottomAnchor.constraint(equalTo: colourDock.bottomAnchor)
            ]
        }
        NSLayoutConstraint.activate(dockConstraints)
        let showOverview = overviewOn && (combined || compactOverview || !wheelOn)
        compactTab.isHidden = combined || !overviewOn || !wheelOn
        compactTab.title = compactOverview ? L10n.t("色環與光影") : L10n.t("導航與色板")
        overview.isHidden = !showOverview
        palette.isHidden = !wheelOn || (showOverview && !combined)
        wheelTitle.stringValue = palette.isHidden ? L10n.t("導航與色板") : L10n.t("◎  色環與光影")
        colourDock.isHidden = collapsed || !coloursOn
        inspector.isHidden = collapsed || !layersOn
        trailing.constant = inspector.isHidden ? layersWidth : 0
        canvasRight?.constant = colourDock.isHidden && !stacked ? coloursWidth : 0
        navigator.needsDisplay = true
        if !colourDock.isHidden && showOverview { canvas.requestPreview() }
    }

    private func updateLayout() {
        guard let width = shelfWidth, paletteWidth?.isActive == true else { return }
        let preferred = prefs.shelfWidth > 0 ? prefs.shelfWidth : Self.deskSpec.columns[0]
        let limit = min(285, Int(window.contentLayoutRect.width) - 725)
        width.constant = CGFloat(max(178, min(limit, preferred)))
        for (key, element) in chrome {
            let hide = !visible(key) || (collapsed && key == "tools")
            element.view.isHidden = hide
            element.anchor.constant = hide ? element.off : 0
        }
        arrangeShelf()
        arrangeOverview()
        arrangeDock()
        syncOptions()
        window.contentView?.layoutSubtreeIfNeeded()
        window.invalidateCursorRects(for: canvas)
    }

    @objc private func switchInspector() {
        compactOverview.toggle()
        arrangeDock()
        saveStagePreferences()
        window.makeFirstResponder(canvas)
    }
    @objc private func pinColour() {
        swatches.pin()
        window.makeFirstResponder(canvas)
    }
    @objc private func actualPixels() {
        let factor = window.backingScaleFactor * canvas.paper.width / CGFloat(doc.width)
        if factor > 0 { zoom(1 / factor) }
    }

    private func setupInspector() {
        // Installing the data source may choose the first row. Do not let
        // that provisional selection change the active layer in the file.
        syncingLayer = true
        defer { syncingLayer = false }
        inspector.translatesAutoresizingMaskIntoConstraints = false
        inspector.wantsLayer = true
        inspector.layer?.backgroundColor = InkDesk.panel.cgColor
        inspector.layer?.masksToBounds = true
        let title = NSTextField(labelWithString: L10n.t("圖層"))
        title.font = .systemFont(ofSize: 12, weight: .semibold)
        title.textColor = InkDesk.accent
        let strip = bar([title, NSView(), icon("plus", L10n.t("新增圖層"), #selector(newLayer)),
                         icon("square.on.square", L10n.t("複製圖層 ⌘J"), #selector(duplicate)),
                         icon("arrow.up", L10n.t("上移一層"), #selector(raiseLayer)),
                         icon("arrow.down", L10n.t("下移一層"), #selector(lowerLayer)),
                         icon("trash", L10n.t("刪除圖層"), #selector(deleteLayer))])
        strip.spacing = 3
        let strip2 = bar([blend])
        let opacityTag = NSTextField(labelWithString: L10n.t("不透明度"))
        opacityTag.font = .systemFont(ofSize: 11)
        let amountRow = bar([opacityTag, layerOpacity, layerPercent])
        let strip3 = bar([lock,alpha])
        let strip4 = bar([reference,clip])
        strip2.spacing = 4
        strip3.spacing = 3
        strip4.spacing = 3
        strip4.distribution = .fillEqually
        lock.widthAnchor.constraint(equalToConstant: 72).isActive = true
        layerOpacity.controlSize = .small
        layerOpacity.trackFillColor = InkDesk.accent
        for b in [lock, alpha, reference, clip] {
            b.controlSize = .small
            b.font = .systemFont(ofSize: 11)
            b.toolTip = b.title
            b.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        }
        let scroll = NSScrollView()
        scroll.translatesAutoresizingMaskIntoConstraints = false
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("strata"))
        column.width = 205
        column.resizingMask = .autoresizingMask
        layerList.addTableColumn(column)
        layerList.style = .plain
        layerList.columnAutoresizingStyle = .lastColumnOnlyAutoresizingStyle
        layerList.headerView = nil
        layerList.rowHeight = 38
        layerList.intercellSpacing = NSSize(width: 0, height: 1)
        layerList.allowsMultipleSelection = false
        layerList.allowsEmptySelection = false
        layerList.backgroundColor = InkDesk.panel
        layerList.dataSource = self
        layerList.delegate = self
        layerList.target = self
        layerList.doubleAction = #selector(renameRow)
        scroll.documentView = layerList
        for view in [strip,strip2,amountRow,strip3,strip4,scroll] as [NSView] { inspector.addSubview(view) }
        for row in [strip,strip2,amountRow,strip3,strip4] {
            row.leadingAnchor.constraint(equalTo: inspector.leadingAnchor, constant: 9).isActive = true
            row.trailingAnchor.constraint(equalTo: inspector.trailingAnchor, constant: -8).isActive = true
            row.heightAnchor.constraint(equalToConstant: row === strip ? 29 : 23).isActive = true
        }
        palette.setContentCompressionResistancePriority(.defaultLow, for: .vertical)
        palette.setContentHuggingPriority(.defaultLow, for: .vertical)
        NSLayoutConstraint.activate([
            strip.topAnchor.constraint(equalTo: inspector.topAnchor),
            strip2.topAnchor.constraint(equalTo: strip.bottomAnchor),
            amountRow.topAnchor.constraint(equalTo: strip2.bottomAnchor),
            strip3.topAnchor.constraint(equalTo: amountRow.bottomAnchor),
            strip4.topAnchor.constraint(equalTo: strip3.bottomAnchor),
            scroll.leadingAnchor.constraint(equalTo: inspector.leadingAnchor),
            scroll.trailingAnchor.constraint(equalTo: inspector.trailingAnchor),
            scroll.topAnchor.constraint(equalTo: strip4.bottomAnchor, constant: 3),
            scroll.bottomAnchor.constraint(equalTo: inspector.bottomAnchor)
        ])
    }
    func numberOfRows(in tableView: NSTableView) -> Int { tableView === brushList ? presetRows.count : doc.layers }
    func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
        if tableView === brushList { return brushView(row) }
        let number = doc.layers - row - 1
        guard (0..<doc.layers).contains(number) else { return nil }
        let flags = doc.layerFlags(number)
        let visible = flags & 1 != 0
        let eye = icon(visible ? "eye" : "eye.slash", visible ? L10n.t("隱藏") : L10n.t("顯示"), #selector(toggleRow))
        eye.tag = number
        let thumb = NSImageView()
        thumb.imageScaling = .scaleProportionallyUpOrDown
        if let image = doc.thumbnail(number) {
            thumb.image = NSImage(cgImage: image, size: NSSize(width: 36, height: 36))
        } else {
            thumb.image = NSImage(systemSymbolName: "square.stack", accessibilityDescription: L10n.t("圖層"))
        }
        thumb.widthAnchor.constraint(equalToConstant: 36).isActive = true
        thumb.heightAnchor.constraint(equalToConstant: 36).isActive = true
        let title = NSTextField(labelWithString: doc.layerTitle(number))
        title.lineBreakMode = .byTruncatingTail
        title.font = .systemFont(ofSize: 12, weight: .medium)
        title.toolTip = title.stringValue
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let percent = Int(((flags >> 8) & 255) * 100 + 127) / 255
        var values = ["\(percent)%"]
        if flags & 4 != 0 { values.append(L10n.t("鎖透明")) }
        if flags & 8 != 0 { values.append(L10n.t("參照")) }
        if flags & 16 != 0 { values.append(L10n.t("剪裁")) }
        let note = NSTextField(labelWithString: values.joined(separator: " · "))
        note.textColor = .secondaryLabelColor
        note.font = .systemFont(ofSize: 10)
        let detail = NSStackView(views: [title, note])
        detail.orientation = .vertical
        detail.alignment = .leading
        detail.spacing = 1
        detail.alphaValue = visible ? 1 : 0.6
        let view = bar([eye,thumb,detail,NSView()])
        view.spacing = 7
        view.translatesAutoresizingMaskIntoConstraints = true
        return view
    }
    func tableViewSelectionDidChange(_ notification: Notification) {
        guard (notification.object as? NSTableView) === layerList else { return }
        let row = layerList.selectedRow
        guard !syncingLayer, (0..<doc.layers).contains(row), doc.layers - row - 1 != doc.active else { return }
        perform(.select, layer: doc.layers - row - 1)
    }
    @objc private func toggleRow(_ sender: NSButton) {
        let number = sender.tag
        canvas.finish()
        guard doc.perform(.select, layer: number) else { return }
        toggle()
    }
    @objc private func renameRow() {
        guard layerList.clickedRow >= 0,
              doc.active == doc.layers - 1 - layerList.clickedRow else { return }
        canvas.finish()
        let field = NSTextField(string: doc.layerName(doc.active))
        field.frame = NSRect(x: 0, y: 0, width: 260, height: 24)
        let panel = NSAlert()
        panel.messageText = L10n.t("圖層重新命名")
        panel.accessoryView = field
        panel.window.initialFirstResponder = field
        panel.addButton(withTitle: L10n.t("套用"))
        panel.addButton(withTitle: L10n.t("取消"))
        guard panel.runModal() == .alertFirstButtonReturn else { return }
        let name = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !name.isEmpty && name != doc.layerName(doc.active) else { return }
        if name.withCString({ iw_command(doc.paletteSession, 200, 0, $0) }) { refreshWorkspace() }
        else { refresh(L10n.t("無法更改圖層名稱，請檢查鎖定與名稱長度。"), rebuildLayers: false) }
    }
    private func syncList(_ rebuild: Bool) {
        guard layerList.dataSource != nil else { return }
        let row = doc.layers - 1 - doc.active
        guard (0..<doc.layers).contains(row) else { return }
        syncingLayer = true
        defer { syncingLayer = false }
        if rebuild || layerList.numberOfRows != doc.layers {
            layerList.reloadData()
        } else if shownRevision != doc.revision {
            layerList.reloadData(forRowIndexes: IndexSet(integer: row), columnIndexes: IndexSet(integer: 0))
        }
        if layerList.selectedRow != row || shownLayer != row {
            layerList.selectRowIndexes(IndexSet(integer: row), byExtendingSelection: false)
            layerList.scrollRowToVisible(row)
        }
        shownRevision = doc.revision
        shownLayer = row
    }
    func applicationDidFinishLaunching(_ notification: Notification) {
        recoveryEnabled = true
        currentRecord?.enableRecovery()
        prepareWindow()
        restoreDesk()
        window.center()
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(canvas)
        NSApp.activate(ignoringOtherApps: true)
        let previous = Drawing.Recovery.folder.flatMap {
            try? FileManager.default.contentsOfDirectory(atPath: $0.path)
        }?.contains(where: { $0.hasSuffix(".irsp") || $0.hasSuffix(".irsp.bak") || $0.hasSuffix(".irsp.pending") }) == true
        refresh(previous ? L10n.t("有復原草稿 · 檔案 → 開啟復原草稿") : L10n.t("空白鍵拖曳移動 · 雙指捏合縮放 · ⌘S 另存副本"))
    }

    // Same controls, layout and drawing surface for the interactive app and
    // the optional, non-activating AppKit test in Tests/WindowSmoke.swift.
    func prepareWindow() {
        buildMenu()
        window.isReleasedWhenClosed = false
        window.isRestorable = false
        window.appearance = NSAppearance(named: .darkAqua)
        window.backgroundColor = NSColor(calibratedWhite: 0.145, alpha: 1)
        window.delegate = self
        window.contentMinSize = NSSize(width: 940, height: 560)
        let body = DeskSurface()
        body.tone = InkDesk.header
        body.frame = window.contentView?.bounds ?? window.contentLayoutRect
        body.autoresizingMask = [.width,.height]
        window.contentView = body
        brushes.selectItem(at: 0)
        mode.selectItem(at: 0)
        brushes.toolTip = L10n.t("筆刷")
        mode.toolTip = L10n.t("工具")
        layerOpacity.toolTip = L10n.t("圖層不透明度")
        layerOpacity.isContinuous = false
        opacity.toolTip = L10n.t("畫筆不透明度")
        brushSize.toolTip = L10n.t("筆徑")
        combine.toolTip = L10n.t("Shift 加選 · ⌥ 減選 · Shift + ⌥ 交集")
        sample.toolTip = L10n.t("填色和魔術棒參照來源")
        for button in [lock, alpha, reference, clip] {
            button.setButtonType(.toggle)
        }
        blend.menu?.autoenablesItems = false
        color.color = NSColor(srgbRed: 32/255, green: 51/255, blue: 72/255, alpha: 1)
        color.target = self
        color.action = #selector(colorChanged)
        brushSize.target = self
        brushSize.action = #selector(settings)
        opacity.target = self
        opacity.action = #selector(settings)
        layers.target = self
        layers.action = #selector(layerChanged)
        status.lineBreakMode = .byTruncatingTail
        status.font = .systemFont(ofSize: 12)
        status.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        workflow.selectItem(at: 0)
        workflow.toolTip = L10n.t("工作流程")
        phase.toolTip = L10n.t("工作階段")
        phase.isHidden = true
        let portrait = button(L10n.t("3D 人偶"), #selector(editFigure))
        portrait.toolTip = L10n.t("3D 人偶編輯器")
        let top = bar([icon("doc.badge.plus",L10n.t("新增 ⌘N"),#selector(newDocument)),
                       icon("folder",L10n.t("開啟 ⌘O"),#selector(openDocument)),
                       icon("square.and.arrow.down",L10n.t("另存 ⌘S"),#selector(saveDocument)),
                       icon("square.and.arrow.up",L10n.t("匯出 PNG"),#selector(exportPNG)),
                       undoButton,redoButton,icon("scissors",L10n.t("剪下"),#selector(cutPixels)),
                       icon("doc.on.doc",L10n.t("複製"),#selector(copyPixels)),
                       icon("doc.on.clipboard",L10n.t("貼上"),#selector(pastePixels)),
                       icon("selection.pin.in.out",L10n.t("全選"),#selector(selectAllPixels)),
                       icon("xmark.square",L10n.t("取消選取"),#selector(deselect)),
                       icon("square.stack",L10n.t("新增圖層"),#selector(newLayer)), mode, portrait, NSView(),
                       workflow, phase, icon("sidebar.left", L10n.t("工作區面板…"), #selector(showPanel)),
                       button(L10n.t("工作室 ▾"), #selector(popWorkspace))])
        top.spacing = 4
        extendedLabel.textColor = .systemTeal
        extendedLabel.font = .systemFont(ofSize: 13, weight: .semibold)
        sheetTitle.font = .systemFont(ofSize: 12, weight: .medium)
        sheetTitle.textColor = InkDesk.accent
        sheetTitle.lineBreakMode = .byTruncatingMiddle
        sheetTitle.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let properties = bar([documentPicker, closeButton, sheetTitle, transforms, extendedLabel, NSView()])
        documentPicker.isHidden = true
        closeButton.isHidden = true
        documentPicker.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let bottom = bar([layers,visibility,status,
                          icon("minus.magnifyingglass",L10n.t("縮小"),#selector(zoomOut)),
                          icon("plus.magnifyingglass",L10n.t("放大"),#selector(zoomIn)),
                          button(L10n.t("置中"),#selector(fit)),
                          icon("sidebar.right",L10n.t("顯示或隱藏面板"),#selector(togglePalette))])
        let rail = makeRail()
        setupInspector()
        setupShelf()
        setupOverview()
        canvas.translatesAutoresizingMaskIntoConstraints = false
        palette.translatesAutoresizingMaskIntoConstraints = false
        palette.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        paletteWidth = inspector.trailingAnchor.constraint(equalTo: body.trailingAnchor)
        shelfWidth = shelf.widthAnchor.constraint(equalToConstant: 178)
        shelfLeading = shelf.leadingAnchor.constraint(equalTo: rail.trailingAnchor)
        canvasRight = canvas.trailingAnchor.constraint(equalTo: colourDock.leadingAnchor)
        chrome = [
            "tools": (rail, rail.leadingAnchor.constraint(equalTo: body.leadingAnchor), -44),
            "commands": (top, top.topAnchor.constraint(equalTo: body.topAnchor), -32),
            "status": (bottom, bottom.bottomAnchor.constraint(equalTo: body.bottomAnchor), 32),
            "tabs": (properties, properties.topAnchor.constraint(equalTo: top.bottomAnchor), -31)
        ]
        let commandBackground = DeskSurface()
        commandBackground.tone = InkDesk.panel
        commandBackground.translatesAutoresizingMaskIntoConstraints = false
        for v in [commandBackground,canvas,top,properties,shelf,rail,colourDock,inspector,bottom] as [NSView] { body.addSubview(v) }
        for r in [top,bottom] {
            r.leadingAnchor.constraint(equalTo: body.leadingAnchor, constant: 10).isActive = true
            r.trailingAnchor.constraint(equalTo: body.trailingAnchor, constant: -10).isActive = true
            r.heightAnchor.constraint(equalToConstant: 32).isActive = true
        }
        NSLayoutConstraint.activate([
            commandBackground.leadingAnchor.constraint(equalTo: body.leadingAnchor),
            commandBackground.trailingAnchor.constraint(equalTo: body.trailingAnchor),
            commandBackground.topAnchor.constraint(equalTo: body.topAnchor),
            commandBackground.bottomAnchor.constraint(equalTo: top.bottomAnchor),
            properties.leadingAnchor.constraint(equalTo: canvas.leadingAnchor, constant: 8),
            properties.trailingAnchor.constraint(equalTo: canvas.trailingAnchor, constant: -4),
            documentPicker.widthAnchor.constraint(lessThanOrEqualToConstant: 240),
            documentPicker.widthAnchor.constraint(lessThanOrEqualTo: canvas.widthAnchor, multiplier: 0.5),
            properties.heightAnchor.constraint(equalToConstant: 31),
            shelf.topAnchor.constraint(equalTo: top.bottomAnchor),
            shelf.bottomAnchor.constraint(equalTo: bottom.topAnchor),
            mode.widthAnchor.constraint(equalToConstant: 112),
            workflow.widthAnchor.constraint(equalToConstant: 96),
            phase.widthAnchor.constraint(equalToConstant: 82),
            layerPercent.widthAnchor.constraint(equalToConstant: 40),
            tolerance.widthAnchor.constraint(equalToConstant: 90),
            color.widthAnchor.constraint(equalToConstant: 39),
            color.heightAnchor.constraint(equalToConstant: 25),
            layers.widthAnchor.constraint(equalToConstant: 155),
            rail.topAnchor.constraint(equalTo: top.bottomAnchor, constant: 5),
            rail.widthAnchor.constraint(equalToConstant: 44),
            canvas.leadingAnchor.constraint(equalTo: shelf.trailingAnchor),
            colourDock.topAnchor.constraint(equalTo: top.bottomAnchor),
            inspector.bottomAnchor.constraint(equalTo: bottom.topAnchor),
            canvas.topAnchor.constraint(equalTo: properties.bottomAnchor),
            canvas.bottomAnchor.constraint(equalTo: bottom.topAnchor)
        ])
        shelfLeading?.isActive = true
        shelfWidth?.isActive = true
        canvasRight?.isActive = true
        NSLayoutConstraint.activate(chrome.values.map { $0.anchor })
        paletteWidth?.isActive = true
        updateLayout()
        attachPalette(initial: doc.rgb)
        canvas.report = { [weak self] note in self?.refresh(note, rebuildLayers: false) }
        canvas.togglePanels = { [weak self] in self?.togglePalette() }
        canvas.workspaceChanged = { [weak self] in self?.refreshWorkspace() }
        settings()
        syncOptions()
        body.layoutSubtreeIfNeeded()
        refresh()
    }

    private func refresh(_ message: String = "", rebuildLayers: Bool = true) {
        let d = doc
        syncDocumentMenu()
        let geometry = (w: d.width, h: d.height, page: d.info(240))
        let changedLayout = displayedPage.map { $0 != geometry } ?? false
        displayedPage = geometry
        if changedLayout {
            shownRevision = -1
            shownLayer = -1
            navigator.reset()
            canvas.reloadPage()
            attachPalette(initial: canvas.spectrum.display)
        }
        navigationScale.stringValue = String(canvas.zoom) + "%"
        window.title = d.name + "    ·    Irism  0.1.3 experimental.8  Mac"
        canvas.spectrum.artworkChanged()
        window.isDocumentEdited = d.dirty
        undoButton.isEnabled = d.canUndo
        redoButton.isEnabled = d.canRedo
        if changedLayout || rebuildLayers || layers.numberOfItems != d.layers {
            layers.removeAllItems()
            layers.addItems(withTitles: (0..<d.layers).reversed().map { d.layerTitle($0) })
        }
        layers.selectItem(at: d.layers - d.active - 1)
        visibility.title = d.visible ? L10n.t("隱藏此層") : L10n.t("顯示此層")
        layerOpacity.integerValue = d.info(10)
        layerPercent.stringValue = "\(Int((layerOpacity.doubleValue / 2.55).rounded()))%"
        layerOpacity.isEnabled = d.info(12) == 0
        alpha.state = d.info(11) != 0 ? .on : .off
        lock.state = d.info(12) != 0 ? .on : .off
        reference.state = d.info(13) != 0 ? .on : .off
        clip.state = d.info(14) != 0 ? .on : .off
        let blendIndex = d.info(15)
        if blend.numberOfItems > 28 { blend.item(at: 28)?.isEnabled = d.info(200) != 0 }
        blend.selectItem(at: blendIndex < blend.numberOfItems ? blendIndex : -1)
        blend.toolTip = blend.titleOfSelectedItem
        movement.stringValue = d.hasSelection ? L10n.t("選取區") : L10n.t("圖層")
        syncOptions()
        syncList(changedLayout || rebuildLayers)
        let page = d.info(241) > 1 ? "\(L10n.t("頁")) \(d.info(240)+1)/\(d.info(241))  ·  " : ""
        let target = d.info(212) != 0 ? "\(L10n.t("編輯蒙版  ·"))  " : (d.info(260) != 0 ? "\(L10n.t("向量層  ·"))  " : "")
        status.textColor = d.info(212) != 0 ? .systemOrange : .secondaryLabelColor
        let size = target + page + "\(d.width) × \(d.height)  ·  \(canvas.zoom)%" + (d.hasSelection ? "  \(L10n.t("·  有選取區"))" : "")
        let note = writing ? L10n.t("正在另存副本…") : (recoveryError ? L10n.t("復原稿寫入失敗，請另存") : message)
        status.stringValue = size + (note.isEmpty ? "" : "    " + note)
        status.toolTip = note
        refreshDocuments()
        scheduleCheckpoint()
        WorkspacePanel.refresh(self)
    }

    private func syncOptions() {
        let t = canvas.tool
        let railIndex: Int
        if t == .brush {
            railIndex = doc.tip == .eraser ? 2 : (doc.tip == .pencil ? 1 : 0)
        } else { railIndex = Int(t.rawValue) + 2 }
        for (i,b) in railButtons.enumerated() {
            b.contentTintColor = i == railIndex ? InkDesk.accent : InkDesk.hint
            b.layer?.backgroundColor = i == railIndex
                ? InkDesk.active.cgColor : NSColor.clear.cgColor
        }
        extendedLabel.isHidden = t == .brush || t == .translate
        extendedLabel.stringValue = extendedLabel.isHidden ? "" : t.title
        sheetTitle.isHidden = t != .brush || !documentPicker.isHidden
        sheetTitle.stringValue = "▱   " + doc.name + "    ·    " + String(canvas.zoom) + "%"
        syncPreset()
        sampling.isHidden = t != .wand && t != .bucket
        sample.isHidden = sampling.isHidden
        options.isHidden = !visible("Properties") || (!t.selects && t != .bucket)
        combine.isHidden = !t.selects
        selection.isHidden = !t.selects && t != .bucket
        transforms.isHidden = t != .translate
        combine.selectedSegment = doc.info(40)
        tolerance.integerValue = doc.info(41)
        toleranceLabel.stringValue = "\(L10n.t("色差")) \(tolerance.integerValue)"
        let source = doc.info(42)
        sample.selectItem(at: source < sample.numberOfItems ? source : -1)
        sample.toolTip = sample.titleOfSelectedItem
        func pressure(_ field: UInt32, _ title: String, _ slider: NSSlider, _ label: NSTextField) {
            let value = doc.info(field)
            slider.integerValue = value == 101 ? -1 : value
            label.stringValue = value == 101 ? L10n.t("預設") : "\(value)%"
        }
        pressure(43, L10n.t("手震修正"), stabilizer, stableLabel)
        pressure(44, L10n.t("流量"), flow, flowLabel)
    }
    // Re-evaluate deadlines for both the active and parked sessions. Only
    // detached snapshots cross threads. A regenerated slot invalidates old
    // completions even if the user has already returned to the same tab.
    private func scheduleCheckpoint() {
        guard recoveryEnabled else { return }
        var wait = UInt32.max
        for entry in documents where entry.drawing.dirty {
            guard let r = entry.recovery, entry.slot != nil,
                  entry.drawing !== doc || !canvas.interacting else { continue }
            wait = min(wait, iw_recovery_delay(r, entry.drawing.paletteSession))
        }
        if wait == UInt32.max {
            queued?.cancel()
            queued = nil
            deadline = nil
            return
        }
        let due = DispatchTime.now() + .milliseconds(max(10, Int(wait)))
        if let existing = deadline, existing <= due { return }
        queued?.cancel()
        let task = DispatchWorkItem { [weak self] in self?.checkpoint() }
        queued = task
        deadline = due
        DispatchQueue.main.asyncAfter(deadline: due, execute: task)
    }

    private func checkpoint() {
        queued = nil
        deadline = nil
        for entry in documents where entry.drawing.dirty {
            if entry.drawing === doc && canvas.interacting { continue }
            guard let r = entry.recovery, iw_recovery_delay(r, entry.drawing.paletteSession) == 0 else { continue }
            enqueueRecovery(entry, force: false)
        }
        scheduleCheckpoint()
    }

    private func enqueueRecovery(_ entry: OpenDrawing, force: Bool) {
        guard entry.drawing.dirty, let slot = entry.slot, let r = entry.recovery else { return }
        let ticket = iw_recovery_begin(r, entry.drawing.paletteSession, force)
        guard ticket != 0 else { return }
        guard let copy = entry.drawing.snapshot() else {
            entry.lastWrite = 0
            _ = iw_recovery_finish(r, ticket, 0)
            return
        }
        writer.async {
            let status: UInt32
            do { status = try copy.writeRecovery(in: slot) }
            catch { status = (error as NSError).code == CocoaError.Code.fileWriteOutOfSpace.rawValue ? 2 : 0 }
            DispatchQueue.main.async {
                guard let current = self.documents.first(where: { $0.slot?.url == slot.url }),
                      let address = current.recovery else { return }
                if iw_recovery_finish(address, ticket, status) {
                    let changed = current.lastWrite != status
                    current.lastWrite = status
                    if changed { self.refresh("", rebuildLayers: false) }
                }
                self.scheduleCheckpoint()
            }
        }
    }

    private func savedCheckpoint() {
        guard recoveryEnabled, let entry = currentRecord else { return }
        if let old = entry.slot { writer.async { old.discard() } }
        entry.enableRecovery()
    }

    private func alert(_ title: String, _ detail: String) {
        let panel = NSAlert()
        panel.messageText = title
        panel.informativeText = detail
        panel.runModal()
    }
    private func readyToSwitch() -> Bool {
        guard !writing else {
            alert(L10n.t("正在另存副本"), L10n.t("請等寫入完成後再試。"))
            return false
        }
        guard window.attachedSheet == nil, doc.info(700) == 0,
              WorkspacePanel.allowDocumentChange(self) else { return false }
        canvas.finish()
        canvas.endPan()
        canvas.spectrum.finish(false)
        return !canvas.interacting
    }

    private func canOpenDocument() -> Bool {
        guard documents.count < 4 else {
            alert(L10n.t("最多同時開啟四份文件"), L10n.t("請先關閉一份文件，再開啟新的稿件。"))
            return false
        }
        return readyToSwitch()
    }

    private enum CloseChoice { case cancel, discard, preserve }

    private func closeChoice(for entries: [OpenDrawing]) -> CloseChoice {
        let modified = entries.filter { $0.drawing.dirty }
        guard !modified.isEmpty else { return .discard }
        let panel = NSAlert()
        panel.alertStyle = .warning
        panel.messageText = L10n.t("有尚未另存的修改")
        let names = modified.map { record in
            let index = documents.firstIndex { $0 === record } ?? 0
            return "\(index + 1) · \(record.drawing.name)"
        }
        panel.informativeText = names.joined(separator: "\n") + "\n\n" +
            L10n.t("保留的復原稿可在「檔案」選單開啟。放棄修改會刪除這些文件的本次復原稿。")
        panel.addButton(withTitle: L10n.t("取消"))
        panel.addButton(withTitle: L10n.t("保留復原稿並關閉"))
        panel.addButton(withTitle: L10n.t("放棄修改"))
        switch panel.runModal() {
        case .alertThirdButtonReturn: return .discard
        case .alertSecondButtonReturn:
            // Closing is the only path that waits for I/O. Drain all prior
            // writes, then persist each exact current revision before closing.
            for record in modified {
                guard let slot = record.slot, let copy = record.drawing.snapshot(),
                      (try? writer.sync { try copy.checkpoint(in: slot) }) != nil else {
                    alert(L10n.t("復原稿寫入失敗，請另存"), record.drawing.name)
                    return .cancel
                }
            }
            return .preserve
        default: return .cancel
        }
    }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard readyToSwitch() else { return .terminateCancel }
        let response = closeChoice(for: documents)
        guard response != .cancel else { return .terminateCancel }
        saveStagePreferences()
        saveBrushPreferences()
        queued?.cancel()
        queued = nil
        deadline = nil
        recoveryEnabled = false
        let removing = documents.filter { response == .discard || !$0.drawing.dirty }.compactMap(\.slot)
        writer.sync { for slot in removing { slot.discard() } }
        return .terminateNow
    }

    @objc private func closeDocument() {
        guard documents.count > 1 else { NSApp.terminate(nil); return }
        guard readyToSwitch(), let active = currentRecord,
              let position = documents.firstIndex(where: { $0 === active }) else { return }
        let response = closeChoice(for: [active])
        guard response != .cancel else { return }
        saveStagePreferences()
        let next = documents[position > 0 ? position - 1 : 1]
        documents.remove(at: position)
        if response == .discard, let slot = active.slot { writer.async { slot.discard() } }
        displayDocument(next, fresh: false)
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        closeDocument()
        return false
    }

    func windowDidResignKey(_ notification: Notification) { canvas.finish(); canvas.endPan() }
    func windowDidResize(_ notification: Notification) {
        guard paletteWidth?.isActive == true else { return }
        updateLayout()
        refresh("", rebuildLayers: false)
    }

    private func refreshDocuments() {
        let rows = documents.enumerated().map { index, record in
            let mark = record.drawing.dirty ? " •" : ""
            return "\(index + 1)   \(record.drawing.name)\(mark)"
        }
        let state = documents.enumerated().map { index, record in
            record.id + rows[index] + (record.drawing === doc ? "*" : "")
        }
        guard state != menuRows else { return }
        menuRows = state
        openMenu.removeAllItems()
        for (index, record) in documents.enumerated() {
            let item = openMenu.addItem(withTitle: rows[index], action: #selector(chooseDocument), keyEquivalent: "")
            item.target = self
            item.representedObject = record.id
            item.state = record.drawing === doc ? .on : .off
        }
    }

    @objc private func chooseDocument(_ sender: NSMenuItem) {
        guard let key = sender.representedObject as? String,
              let record = documents.first(where: { $0.id == key }) else { return }
        focusDocument(record.drawing)
    }

    @objc private func previousDocument() { stepDocument(-1) }
    @objc private func nextDocument() { stepDocument(1) }

    private func stepDocument(_ delta: Int) {
        guard let index = documents.firstIndex(where: { $0.drawing === doc }) else { return }
        focusDocument(documents[(index + documents.count + delta) % documents.count].drawing)
    }

    func focusDocument(_ drawing: Drawing) {
        guard drawing !== doc, let entry = documents.first(where: { $0.drawing === drawing }),
              readyToSwitch() else { return }
        parkDocument()
        displayDocument(entry, fresh: false)
    }

    private func parkDocument() {
        guard let record = currentRecord else { return }
        saveStagePreferences()
        record.display = canvas.spectrum.display
        record.viewport = canvas.documentViewport
        record.tool = canvas.tool
        record.previousPen = previousPen
        record.tipSizes = tipSizes
        enqueueRecovery(record, force: true)
        doc.releasePresentation()
    }

    private func displayDocument(_ record: OpenDrawing, fresh: Bool) {
        let next = record.drawing
        displayedPage = nil
        shownRevision = -1
        shownLayer = -1
        navigator.reset()
        canvas.document = next
        canvas.tool = record.tool
        if fresh { loadBrushPreferences() }
        rebuildBrushes()
        previousPen = record.previousPen
        tipSizes = record.tipSizes
        brushSize.maxValue = max(256, Double(next.size))
        brushSize.doubleValue = Double(next.size)
        opacity.integerValue = Int((Double(next.opacity) * 100 / 255).rounded())
        sizeLabel.stringValue = "\(brushSize.integerValue) px"
        opacityLabel.stringValue = "\(opacity.integerValue)%"
        let count = Drawing.Tool.allCases.count
        if mode.numberOfItems > count { mode.removeItem(at: count) }
        if record.tool.extended { mode.addItem(withTitle: record.tool.title) }
        mode.selectItem(at: record.tool.extended ? count : Int(record.tool.rawValue))
        attachPalette(initial: record.display)
        canvas.documentViewport = record.viewport
        canvas.requestPreview()
        window.makeFirstResponder(canvas)
        refresh()
    }

    private func install(_ next: Drawing) {
        saveBrushPreferences()
        parkDocument()
        next.tip = doc.tip
        for op in [Drawing.Edit.combine, .tolerance, .sample, .stabilizer, .flow] {
            let n = doc.info(op.rawValue)
            _ = next.edit(op, n == 101 && (op == .flow || op == .stabilizer) ? -1 : n)
        }
        for field in 50...54 {
            _ = iw_action(next.paletteSession, UInt32(field), Int32(doc.info(UInt32(field))))
        }
        next.size = doc.size
        next.opacity = doc.opacity
        let record = OpenDrawing(next, recover: recoveryEnabled)
        record.display = canvas.spectrum.display
        record.previousPen = previousPen < 20 || previousPen >= 148 ? previousPen : 0
        record.tipSizes = tipSizes.filter { $0.key < 20 || $0.key >= 148 }
        documents.append(record)
        displayDocument(record, fresh: true)
    }

    // Hidden AppKit integration test. Never inspect or change a live user's
    // document shelf, settings or on-disk recovery slots.
    func documentShelfSmoke() -> Bool {
        guard !recoveryEnabled, !window.isVisible, documents.count == 1, !preferencesReady,
              let pixels = doc.pixels(), let another = Drawing.blank(160, 112, 2),
              let clean = Drawing.blank(145, 87, 1) else { return false }
        let original = doc
        let selection = doc.hasSelection
        let dirty = doc.dirty
        let undo = doc.canUndo
        let originalViewport = canvas.documentViewport
        install(another)
        guard doc === another, openDrawings.count == 2, let blank = another.pixels() else { return false }
        canvas.documentViewport = (2, CGPoint(x: 8, y: -12))
        another.setBrush(0)
        another.rgb = 0x1b2334
        guard another.begin(15, 18, 0.8) else { return false }
        another.move(67, 61, 0.8)
        // Switching with the pen down must commit rather than cancel that stroke.
        focusDocument(original)
        guard doc === original, doc.pixels() == pixels, doc.canUndo == undo,
              doc.dirty == dirty, doc.hasSelection == selection,
              canvas.documentViewport.0 == originalViewport.0, canvas.documentViewport.1 == originalViewport.1,
              !another.drawing, another.dirty, another.canUndo,
              let stroke = another.pixels(), stroke != blank else { return false }
        nextDocument()
        guard doc === another, canvas.documentViewport.0 == 2,
              canvas.documentViewport.1 == CGPoint(x: 8, y: -12),
              doc.perform(.undo), doc.pixels() == blank else { return false }
        previousDocument()
        guard doc === original, doc.pixels() == pixels, doc.canUndo == undo else { return false }
        install(clean)
        guard doc === clean, !clean.dirty, documents.count == 3 else { return false }
        closeDocument()
        guard doc === another, documents.count == 2, doc.perform(.redo), doc.pixels() == stroke else { return false }
        focusDocument(original)
        print("PASS  Mac document shelf, independent strokes, viewport, undo, redo and close")
        return doc === original && doc.pixels() == pixels && doc.dirty == dirty
    }

    @objc private func newDocument() {
        let panel = NSAlert()
        panel.messageText = L10n.t("新增畫布")
        panel.informativeText = L10n.t("尺寸單位為像素。")
        let width = NSTextField(string: "2048"), height = NSTextField(string: "2048")
        let count = NSTextField(string: "12")
        let row = bar([NSTextField(labelWithString: L10n.t("寬")),width,NSTextField(labelWithString: L10n.t("高")),height,
                       NSTextField(labelWithString: L10n.t("圖層")),count])
        row.frame = NSRect(x: 0, y: 0, width: 350, height: 32)
        panel.accessoryView = row
        panel.addButton(withTitle: L10n.t("新增"))
        panel.addButton(withTitle: L10n.t("取消"))
        guard panel.runModal() == .alertFirstButtonReturn, canOpenDocument() else { return }
        guard let w = Int(width.stringValue), let h = Int(height.stringValue),
              let n = Int(count.stringValue), let next = Drawing.blank(w,h,n) else {
            alert(L10n.t("無法建立畫布"), L10n.t("請輸入正整數。面積上限為 9,600 萬像素，最多 512 個圖層。"))
            return
        }
        install(next)
    }
    private var nativeType: UTType { UTType(filenameExtension: "irsp") ?? .data }
    @objc private func openDocument() {
        open(from: nil)
    }
    @objc private func recoverDocument() {
        MacFiles.browseVersions(self, recoveryOnly: true)
    }
    func ownsDraft(_ url: URL) -> Bool {
        let source = ["bak", "pending"].contains(url.pathExtension) ? url.deletingPathExtension() : url
        let canonical = source.resolvingSymlinksInPath()
        return documents.contains {
            $0.slot?.url.resolvingSymlinksInPath() == canonical
        }
    }
    private func open(from directory: URL?) {
        let panel = NSOpenPanel()
        panel.directoryURL = directory
        panel.allowedContentTypes = [nativeType,.png]
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        if ownsDraft(url) {
            alert(L10n.t("本次工作階段的復原稿"), L10n.t("請用 ⌘S 另存目前的畫布。"))
            return
        }
        guard canOpenDocument() else { return }
        guard let next = Drawing.load(url) else {
            alert(L10n.t("無法開啟這份檔案"), L10n.t("目前畫布已保留。請選擇完整的 Irism 原生檔或 PNG。"))
            return
        }
        if directory != nil { next.markImported() }
        install(next)
    }
    @objc private func saveDocument() { save(png: false) }
    @objc private func exportPNG() { save(png: true) }
    private func save(png: Bool) {
        guard !writing else { return }
        canvas.finish()
        let panel = NSSavePanel()
        panel.title = png ? L10n.t("匯出白底 PNG") : L10n.t("另存原生副本")
        panel.message = L10n.t("請使用新的檔名。預覽版不會覆寫原稿。")
        panel.allowedContentTypes = [png ? .png : nativeType]
        let base = (doc.name as NSString).deletingPathExtension
        panel.nameFieldStringValue = base + (png ? L10n.t("-白底.png") : L10n.t("-副本.irsp"))
        guard panel.runModal() == .OK, let url = panel.url else { return }
        guard !FileManager.default.fileExists(atPath: url.path) else {
            alert(L10n.t("目標已存在"), L10n.t("請另選新的檔名。"))
            return
        }
        guard let owner = currentRecord, let copy = doc.snapshot() else { alert(L10n.t("無法另存"), L10n.t("請先完成目前的筆觸。")); return }
        let ownerID = owner.id
        writing = true
        refresh()
        writer.async {
            let result = Result {
                try copy.write(to: url, png: png)
                if !png { MacFiles.savedVersion(at: url) }
            }
            DispatchQueue.main.async {
                self.writing = false
                switch result {
                case .success:
                    if !png, let target = self.documents.first(where: { $0.id == ownerID }) {
                        target.drawing.saved(copy, at: url)
                        if target.drawing === self.doc && !target.drawing.dirty { self.savedCheckpoint() }
                    }
                    self.refresh(png ? L10n.t("已匯出白底 PNG") : (self.doc.dirty ? L10n.t("已另存，仍有新修改") : L10n.t("已另存副本")))
                case .failure(let error):
                    self.refresh(L10n.t("另存失敗，畫布仍保留"))
                    self.alert(L10n.t("無法另存"), error.localizedDescription)
                }
            }
        }
    }
    private func perform(_ action: Drawing.Action, layer: Int = 0) {
        canvas.finish()
        let ok = doc.perform(action, layer: layer)
        canvas.invalidateImage(selection: true)
        window.makeFirstResponder(canvas)
        refresh(ok ? "" : L10n.t("無法執行這項操作"), rebuildLayers: action != .select)
    }
    @objc private func undoStroke() { perform(.undo) }
    @objc private func redoStroke() { perform(.redo) }
    @objc private func layerChanged() { perform(.select, layer: doc.layers - layers.indexOfSelectedItem - 1) }
    @objc private func toggle() { perform(.toggle) }
    private func activate(_ next: Drawing.Tool) {
        canvas.finish()
        canvas.tool = next
        let count = Drawing.Tool.allCases.count
        if mode.numberOfItems > count { mode.removeItem(at: count) }
        if next.extended { mode.addItem(withTitle: next.title) }
        mode.selectItem(at: next.extended ? count : Int(next.rawValue))
        saveStagePreferences()
        window.makeFirstResponder(canvas)
        refresh("", rebuildLayers: false)
    }
    @objc private func modeChanged() {
        guard mode.indexOfSelectedItem < Drawing.Tool.allCases.count else { return }
        guard let next = Drawing.Tool(rawValue: UInt32(max(0, mode.indexOfSelectedItem))) else { return }
        activate(next)
    }
    @objc private func brushMode() { activate(.brush) }
    @objc private func rectangle() { activate(.rectangle) }
    @objc private func ellipse() { activate(.ellipse) }
    @objc private func lasso() { activate(.lasso) }
    @objc private func wand() { activate(.wand) }
    @objc private func bucket() { activate(.bucket) }
    @objc private func translate() { activate(.translate) }
    @objc private func pick() { activate(.dropper) }

    private func edit(_ op: Drawing.Edit, _ value: Int = 0) {
        canvas.finish()
        let ok = doc.edit(op, value)
        if op.rawValue < 40 {
            canvas.invalidateImage(selection: true)
            window.makeFirstResponder(canvas)
            refresh(ok ? "" : L10n.t("沒有變更，請確認選取範圍、鎖定或圖層種類。"))
        } else {
            syncOptions()
            queueStagePreferences()
        }
    }
    @objc private func newLayer() { edit(.add) }
    @objc private func duplicate() { edit(.duplicate) }
    @objc private func deleteLayer() {
        canvas.finish()
        let panel = NSAlert()
        panel.messageText = "\(L10n.t("刪除「"))\(doc.layerTitle(doc.active))」？"
        panel.addButton(withTitle: L10n.t("取消"))
        panel.addButton(withTitle: L10n.t("刪除"))
        if panel.runModal() == .alertSecondButtonReturn { edit(.remove) }
    }
    @objc private func raiseLayer() { edit(.up) }
    @objc private func lowerLayer() { edit(.down) }
    @objc private func layerOpacityChanged() { edit(.opacity, layerOpacity.integerValue) }
    @objc private func lockAlpha() { edit(.lockAlpha) }
    @objc private func lockLayer() { edit(.lock) }
    @objc private func referenceLayer() { edit(.reference) }
    @objc private func clipLayer() { edit(.clip) }
    @objc private func blendChanged() { edit(.blend, blend.indexOfSelectedItem) }
    @objc private func combineChanged() { edit(.combine, combine.selectedSegment) }
    @objc private func toleranceChanged() { edit(.tolerance, tolerance.integerValue) }
    @objc private func sampleChanged() { edit(.sample, sample.indexOfSelectedItem) }
    @objc private func feelChanged() {
        let a = stabilizer.integerValue, b = flow.integerValue
        edit(.stabilizer, a)
        edit(.flow, b)
    }
    @objc private func defaultFeel() {
        edit(.flow, -1)
        edit(.stabilizer, -1)
    }
    @objc private func deselect() { edit(.deselect) }
    private var editingText: NSTextView? { NSApp.keyWindow?.firstResponder as? NSTextView }
    @objc private func selectAllPixels() {
        if let text = editingText { text.selectAll(nil) } else { edit(.all) }
    }
    private func quick(_ op: UInt32) {
        canvas.finish()
        if iw_command(doc.paletteSession, op, 0, "") {
            refreshWorkspace()
        } else {
            refresh(L10n.t("請先確認選取範圍、圖層及本畫布剪貼內容。"), rebuildLayers: false)
        }
    }
    @objc private func cutPixels() {
        if let text = editingText { text.cut(nil) } else { quick(232) }
    }
    @objc private func copyPixels() {
        if let text = editingText { text.copy(nil) } else { quick(230) }
    }
    @objc private func pastePixels() {
        if let text = editingText { text.paste(nil) } else { quick(233) }
    }
    @objc private func copyMerged() { quick(231) }
    @objc private func reselectPixels() { quick(220) }
    @objc private func clearSelected() { quick(228) }
    @objc private func invert() { edit(.invert) }
    @objc private func fillSelected() { edit(.fill) }
    @objc private func flipX() { edit(.flipX) }
    @objc private func flipY() { edit(.flipY) }
    private func prompt(_ op: Drawing.Edit, _ title: String, _ initial: Int, _ range: ClosedRange<Int>) {
        canvas.finish()
        let panel = NSAlert()
        panel.messageText = title
        panel.informativeText = "\(range.lowerBound) ～ \(range.upperBound)"
        let field = NSTextField(string: String(initial))
        field.frame = NSRect(x: 0, y: 0, width: 166, height: 24)
        panel.accessoryView = field
        panel.window.initialFirstResponder = field
        panel.addButton(withTitle: L10n.t("套用"))
        panel.addButton(withTitle: L10n.t("取消"))
        guard panel.runModal() == .alertFirstButtonReturn else { return }
        guard let n = Int(field.stringValue), range.contains(n) else {
            alert(L10n.t("數值超出範圍"), "\(L10n.t("請輸入")) \(range.lowerBound) \(L10n.t("至")) \(range.upperBound) \(L10n.t("的整數。"))")
            return
        }
        edit(op, n)
    }
    @objc private func expand() { prompt(.expand, L10n.t("擴張選取區（負數收縮）· px"), 2, -64...64) }
    @objc private func feather() { prompt(.feather, L10n.t("羽化 · px"), 3, 1...64) }
    @objc private func rotate() { prompt(.rotate, "\(L10n.t("旋轉"))\(movement.stringValue) · °", 90, -359...359) }
    @objc private func resample() { prompt(.scale, "\(L10n.t("縮放"))\(movement.stringValue) · %", 80, 1...1000) }
    @objc private func fit() { canvas.fit(); refresh() }
    @objc private func zoomIn() { zoom(1.25) }
    @objc private func zoomOut() { zoom(0.8) }
    private func zoom(_ delta: CGFloat) {
        canvas.zoom(by: delta, at: CGPoint(x: canvas.bounds.midX, y: canvas.bounds.midY))
    }
    @objc private func ink() { useBrush(0) }
    @objc private func pencil() { useBrush(1) }
    @objc private func erase() { useBrush(2) }
    @objc private func tool() {
        let index = brushes.indexOfSelectedItem
        guard index >= 0 else { return }
        let builtin = Drawing.Tip.allCases
        useBrush(index < builtin.count ? builtin[index].rawValue : UInt32(index - builtin.count + 20))
    }
    private func index(_ id: UInt32) -> Int {
        if id >= 20 && id < 148 { return Drawing.Tip.allCases.count + Int(id - 20) }
        return Drawing.Tip.allCases.firstIndex(where: { $0.rawValue == id }) ?? 0
    }
    private func useBrush(_ id: UInt32) {
        guard Drawing.Tip(rawValue: id) != nil || (id >= 20 && id - 20 < UInt32(doc.info(17))) else { return }
        canvas.finish()
        tipSizes[doc.brushID] = brushSize.doubleValue
        doc.setBrush(id)
        let selected = index(doc.brushID)
        if selected < brushes.numberOfItems { brushes.selectItem(at: selected) }
        let diameter = tipSizes[id] ?? Double(doc.defaultDiameter(id))
        brushSize.maxValue = max(256, diameter)
        brushSize.doubleValue = diameter
        if id != 2 { previousPen = id }
        settings()
        brushMode()
    }
    private func rebuildBrushes() {
        extrasByStage.removeAll()
        brushes.removeAllItems()
        brushes.addItems(withTitles: Drawing.Tip.allCases.map { $0.title })
        for i in 0..<doc.info(17) {
            brushes.addItem(withTitle: doc.extraName(UInt32(i + 20)))
        }
        tipSizes = tipSizes.filter { $0.key < 20 || $0.key >= 148 }
        if previousPen >= 20 && previousPen < 148 { previousPen = 0 }
        brushes.selectItem(at: index(doc.brushID))
        filterPresets()
    }
    @objc private func loadBrushes() {
        canvas.finish()
        MacFiles.brushes(self)
    }
    @objc private func smaller() { brushSize.doubleValue = max(1, (brushSize.doubleValue / 1.2).rounded(.down)); settings() }
    @objc private func bigger() {
        let diameter = min(2048, (brushSize.doubleValue * 1.2).rounded(.up))
        brushSize.maxValue = max(brushSize.maxValue, diameter)
        brushSize.doubleValue = diameter
        settings()
    }
    @objc private func settings() {
        doc.size = Float(brushSize.integerValue)
        window.invalidateCursorRects(for: canvas)
        doc.opacity = UInt8((opacity.doubleValue * 2.55).rounded())
        sizeLabel.stringValue = "\(brushSize.integerValue) px"
        opacityLabel.stringValue = "\(opacity.integerValue)%"
        queueStagePreferences()
    }
    @objc private func togglePalette() {
        canvas.finish()
        canvas.spectrum.finish(true)
        collapsed.toggle()
        updateLayout()
        window.makeFirstResponder(canvas)
        refresh("", rebuildLayers: false)
    }
    private func attachPalette(initial: UInt32) {
        canvas.spectrum.attach(initial: initial, session: { [weak self] in
            self?.doc.paletteSession
        }) { [weak self] working, display, pick in
            guard let self else { return }
            self.swatches.current = display
            self.doc.rgb = working
            self.color.color = NSColor(srgbRed: CGFloat(display >> 16) / 255,
                                       green: CGFloat(display >> 8 & 255) / 255,
                                       blue: CGFloat(display & 255) / 255, alpha: 1)
            if pick && self.doc.tip == .eraser && self.canvas.tool == .brush { self.useBrush(self.previousPen) }
        }
    }
    @objc private func colorChanged() {
        guard let rgb = color.color.usingColorSpace(.sRGB) else { return }
        func byte(_ f: CGFloat) -> UInt32 { UInt32((min(1,max(0,f)) * 255).rounded()) }
        let chosen = (byte(rgb.redComponent) << 16) | (byte(rgb.greenComponent) << 8) | byte(rgb.blueComponent)
        if canvas.spectrum.supported { canvas.spectrum.choose(chosen) }
        else { doc.rgb = chosen; if doc.tip == .eraser { ink() } }
    }
}
