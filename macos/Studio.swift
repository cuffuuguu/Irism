import AppKit
import SwiftUI
import UniformTypeIdentifiers


// BEGIN generated desktop assets (tools/desktop_ui.py)
enum IrismDesktop {
    static let bg = 0x333538
    static let field = 0x25272a
    static let cap = 0x282a2d
    static let active = 0x8edce5
    static let select = 0x37545e
    static let dim = 0xc0c5cb
    static let ink = 0xe5e7e9
    static let stroke = 0x1f2023
    static let desk = 0x4a4b4d
    static let toolbar = 0x383a3e
    static let header_bg = 0x2d2f32
    static let order = ["arrow.up.and.down.and.arrow.left.and.right", "lasso", "wand.and.stars", "eyedropper", "paintbrush", "pencil", "eraser", "drop.fill", "rectangle.dashed", "circle.dashed"]
    static let paths: [String: String] = [
        "paintbrush": "5,19 7,10 16,5 20,9 15,18 5,19 10,14|18,3 22,7|10,12 11,11 13,11 14,12 14,14 13,15 11,15 10,14 10,12",
        "pencil": "4,20 5,15 16,4 20,8 9,19 4,20|14,6 18,10|6,15 9,18",
        "eraser": "9,19 4,14 14,4 21,11 13,19 9,19|8,10 15,17|13,19 21,19",
        "rectangle.dashed": "4,9 4,5 8,5|11,5 13,5|16,5 20,5 20,9|20,12 20,13|20,16 20,19 16,19|13,19 11,19|8,19 4,19 4,16|4,13 4,12",
        "circle.dashed": "3,11 6,7 9,6|12,6 15,6|18,7 21,11|21,14 18,17 15,18|12,18 9,18|6,17 3,14",
        "lasso": "10,17 6,16 3,13 3,9 6,6 11,4 16,4 20,6 21,10 19,14 15,16 10,17|10,16 8,19 9,21 11,21 13,19 13,17 11,16|13,19 15,21 18,21",
        "wand.and.stars": "4,20 15,9|7,17 9,19 18,10 16,8 14,10 16,12|9,3 9,7|7,5 11,5|18,2 18,5|20,15 20,19|18,17 22,17",
        "drop.fill": "4,12 12,4 20,12 12,20 4,12|5,12 19,12|6,4 12,10|20,16 18,19 19,21 21,21 22,19 20,16",
        "arrow.up.and.down.and.arrow.left.and.right": "3,12 21,12|12,3 12,21|6,9 3,12 6,15|18,9 21,12 18,15|9,6 12,3 15,6|9,18 12,21 15,18",
        "eyedropper": "4,20 5,15 14,6 18,10 9,19 4,20|12,5 19,12|15,7 18,4 20,4 21,5 21,7 18,10|8,13 12,13",
        "doc.badge.plus": "5,3 14,3 19,8 19,21 5,21 5,3|14,3 14,8 19,8|9,14 15,14|12,11 12,17",
        "folder": "3,18 3,6 9,6 11,8 19,8 19,11|3,19 6,11 22,11 19,19 3,19",
        "square.and.arrow.down": "4,4 16,4 20,8 20,20 4,20 4,4|8,4 8,10 15,10 15,4|8,19 8,14 16,14 16,19",
        "square.and.arrow.up": "5,12 5,20 19,20 19,12|12,15 12,3|7,8 12,3 17,8",
        "doc.on.doc": "4,16 4,4 13,4 13,7|9,8 19,8 19,20 9,20 9,8|12,12 16,12|12,15 16,15",
        "doc.on.clipboard": "8,5 5,5 5,21 19,21 19,5 16,5|8,4 16,4 16,8 8,8 8,4|9,13 15,13|9,16 14,16",
        "scissors": "4,4 17,17|20,4 7,17|3,17 5,15 8,15 9,18 7,21 4,20 3,17|15,17 17,15 20,16 21,19 18,21 15,20 15,17",
        "plus": "12,5 12,19|5,12 19,12",
        "slider.horizontal.3": "3,6 20,6|3,12 20,12|3,18 20,18|7,4 7,8|15,10 15,14|10,16 10,20",
        "trash": "4,7 20,7|9,7 9,4 15,4 15,7|6,8 7,20 17,20 18,8|10,11 10,17|14,11 14,17",
    ]
}
// END generated desktop assets

enum InkDesk {
    static func rgb(_ rgb: Int) -> NSColor {
        NSColor(srgbRed: CGFloat((rgb >> 16) & 255) / 255,
                green: CGFloat((rgb >> 8) & 255) / 255, blue: CGFloat(rgb & 255) / 255, alpha: 1)
    }
    static let panel = rgb(IrismDesktop.bg), header = rgb(IrismDesktop.cap), field = rgb(IrismDesktop.field)
    static let ink = rgb(IrismDesktop.ink), hint = rgb(IrismDesktop.dim), accent = rgb(IrismDesktop.active)
    static let active = rgb(IrismDesktop.select), seam = rgb(IrismDesktop.stroke)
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

private final class InkChip: NSButton {
    var colour: UInt32? {didSet {needsDisplay=true}}
    var chosen=false {didSet {needsDisplay=true}}
    override func draw(_ dirtyRect: NSRect) {
        let frame=bounds.insetBy(dx:1,dy:1)
        let outline=NSBezierPath(roundedRect:frame,xRadius:3,yRadius:3)
        NSGraphicsContext.saveGraphicsState()
        outline.addClip()
        if let colour {
            InkDesk.rgb(Int(colour)).setFill()
            bounds.fill()
        } else {
            for y in stride(from:0,to:Int(bounds.height),by:4) {
                for x in stride(from:0,to:Int(bounds.width),by:4) {
                    NSColor(white: (x+y)%8==0 ? 0.94:0.52,alpha:1).setFill()
                    NSRect(x:x,y:y,width:4,height:4).fill()
                }
            }
        }
        NSGraphicsContext.restoreGraphicsState()
        NSColor(white:0.07,alpha:1).setStroke()
        outline.lineWidth=3
        outline.stroke()
        (chosen ? InkDesk.accent:NSColor(white:0.62,alpha:1)).setStroke()
        outline.lineWidth=chosen ? 2:1
        outline.stroke()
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
        let polygon = CGMutablePath()
        guard let canvas else {return}
        polygon.addLines(between:canvas.visibleCorners(in:rect))
        polygon.closeSubpath()
        if !canvas.mirrored && canvas.viewAngle == 0 && viewport.contains(rect) { return }
        ctx.saveGState()
        ctx.clip(to: rect)
        ctx.addRect(rect)
        ctx.addPath(polygon)
        ctx.setFillColor(NSColor.black.withAlphaComponent(0.32).cgColor)
        ctx.fillPath(using: .evenOdd)
        ctx.setStrokeColor(InkDesk.accent.cgColor)
        ctx.setLineWidth(1.5);ctx.addPath(polygon);ctx.strokePath()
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
        dragDelta = canvas.viewAngle == 0 && !canvas.mirrored && v.contains(p) && !v.contains(area)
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
    private let draftPanel = DraftPanel()
    private lazy var referenceWindow=ReferenceWindow(live:false) { [weak self] in self?.sampleReference($0) }
    private var secondWindow:ReferenceWindow?
    private lazy var artist=IllustrationTools(self)
    private let quickList=NSMenu()
    private let workspaceList=NSMenu()
    private static let workspaceKey="Irism.namedWorkspaces.v1"
    private var named=[String:DeskPrefs]()
    private static let quickDefault=["undoStroke","redoStroke","glazeBrush","toggleCleanup","pick","mirrorDisplay","showReference","showSecondary"]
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
        saveDeskPreferences()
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
    private let colourPair = NSView()
    private let foregroundChip = InkChip(frame:NSRect(x:0,y:27,width:26,height:26))
    private let backgroundChip = InkChip(frame:NSRect(x:17,y:16,width:26,height:26))
    private let transparentChip = InkChip(frame:NSRect(x:0,y:0,width:43,height:14))
    private lazy var inkSettings=InkInspector(self)
    private var syncingInk=false
    private lazy var colourOptions=icon("slider.horizontal.3",L10n.t("色彩設定"),#selector(showInk),width:25)
    private lazy var dockTitle = bar([colourPair,wheelTitle,NSView(),colourOptions,compactTab])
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
    private lazy var glazeRail = icon("paintpalette",L10n.t("藏色筆"),#selector(glazeBrush),width:33)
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
    // The shared catalogue still provides the document actions and pane layout.
    private struct DeskSpec: Decodable {
        struct Pane: Decodable {
            let id: Int
            let key, title: String
            let visible: Bool
            let column, weight, minHeight: Int
        }
        let version: Int
        let actions: [MacTools.ActionGroup]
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
                  spec.version == 1, spec.columns.count == 4 else { return nil }
            return spec
        }
    }
    private static let deskSpec: DeskSpec = {
        if let schema = DeskSpec.load() { return schema }
        return DeskSpec(version: 1, actions: [], panes: [], columns: [178,178,247,228],
                        tools: true, commands: true, tabs: true)
    }()
    private struct DeskPrefs: Codable {
        var visibility = [String: Bool]()
        var compactOverview = false
        var layout = 0
        var shelfWidth = 0
        var quick:[String]?
    }
    private var prefs = DeskPrefs()
    private var preferencesReady = false
    private static let deskKey = "IrismLab.Desk.v3"
    private var settingsDirectory: URL?
    private var compositionShown = false
    private lazy var portrait = button(L10n.t("動作庫"), #selector(openMotions))
    private lazy var composition = button(L10n.t("構圖"), #selector(toggleComposition))
    private lazy var cleanupButton = button(L10n.t("智慧清稿"), #selector(toggleCleanup))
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
    private func desktopIcon(_ key: String, title: String) -> NSImage? {
        guard let geometry = IrismDesktop.paths[key] else { return nil }
        let image = NSImage(size: NSSize(width: 22, height: 22), flipped: true) { frame in
            let path = NSBezierPath()
            path.lineJoinStyle = .round
            path.lineCapStyle = .round
            path.lineWidth = 1.65
            for part in geometry.split(separator: "|") {
                for (index, xy) in part.split(separator: " ").enumerated() {
                    let pair = xy.split(separator: ",")
                    guard pair.count == 2, let x = Int(pair[0]), let y = Int(pair[1]) else { return false }
                    let point = NSPoint(x: CGFloat(x) * frame.width / 24, y: CGFloat(y) * frame.height / 24)
                    if index == 0 { path.move(to: point) } else { path.line(to: point) }
                }
            }
            NSColor.black.setStroke()
            path.stroke()
            return true
        }
        image.isTemplate = true
        image.accessibilityDescription = title
        return image
    }
    private func icon(_ name: String, _ title: String, _ action: Selector, width: CGFloat = 28) -> NSButton {
        let control = button(title, action)
        control.toolTip = title
        control.setAccessibilityLabel(title)
        control.bezelStyle = .texturedRounded
        control.isBordered = false
        control.imageScaling = .scaleProportionallyDown
        if let image = desktopIcon(name, title: title) ?? NSImage(systemSymbolName: name, accessibilityDescription: title) {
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
        // Keep model indices stable when reordering views.
        var controls: [NSView] = IrismDesktop.order.compactMap { key in
            guard let i = definitions.firstIndex(where: { $0.0 == key }) else { return nil }
            return railButtons[i]
        }
        for (i, entry) in definitions.enumerated() where !IrismDesktop.order.contains(entry.0) {
            controls.append(railButtons[i])
        }
        glazeRail.wantsLayer=true
        glazeRail.layer?.cornerRadius=2
        let penIndex=controls.firstIndex(where:{$0 === railButtons[0]}) ?? 0
        controls.insert(glazeRail,at:penIndex+1)
        controls.insert(icon("hand.raised",L10n.t("平移"),#selector(panTool),width:32), at:0)
        controls.insert(icon("rotate.right",L10n.t("旋轉"),#selector(turnTool),width:32), at:1)
        controls.append(divider)
        controls.append(icon("person", L10n.t("3D 人偶編輯器"), #selector(editFigure), width: 32))
        controls.append(icon("slider.horizontal.3", L10n.t("筆刷編輯器"), #selector(editBrush), width: 32))
        let rail = NSStackView(views: controls)
        rail.orientation = .vertical
        rail.alignment = .centerX
        rail.spacing = 1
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
            if ["Z","D","C","N","S"].contains(key) { item.keyEquivalentModifierMask = [.command, .shift] }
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

    func trimCaches(){
        for page in openDrawings {page.releasePresentation()}
        strokeMarks.removeAll()
        navigator.reset()
        canvas.invalidateImage(selection:true)
        canvas.requestPreview()
    }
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
        // Let search and text fields consume printable characters even
        // when the artist has configured single-key tool shortcuts.
        if editingText != nil && !item.keyEquivalent.isEmpty &&
           item.keyEquivalentModifierMask.intersection([.command,.control]).isEmpty {
            return false
        }
        return true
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
        saveDeskPreferences()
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
    }

    private func buildMenu() {
        let main = NSMenu()
        let app = NSMenuItem()
        app.submenu = NSMenu(title: "Irism")
        let settingsItem = NSMenuItem(title: L10n.t("語言設定…"), action: #selector(languageSettings), keyEquivalent: ",")
        settingsItem.target = self
        app.submenu?.addItem(settingsItem)
        if let menu=app.submenu {MacUpdater.addMenu(to:menu)}
        let bindings = NSMenuItem(title: L10n.t("快捷鍵設定…"), action: #selector(editShortcuts), keyEquivalent: "")
        bindings.target = self
        app.submenu?.addItem(bindings)
        app.submenu?.addItem(withTitle:L10n.t("特殊按鍵與觸控圈"),action:#selector(inputSettings),keyEquivalent:"").target=self
        app.submenu?.addItem(.separator())
        app.submenu?.addItem(withTitle: L10n.t("結束 Irism"), action: #selector(NSApplication.terminate(_:)),
                             keyEquivalent: "q")
        main.addItem(app)
        main.addItem(menu(L10n.t("檔案"), [
            (L10n.t("新增畫布…"),"n",#selector(newDocument)), (L10n.t("開啟…"),"o",#selector(openDocument)),
            (L10n.t("開始學習…"),"",#selector(startGuide)),
            (L10n.t("開啟復原草稿…"),"",#selector(recoverDocument)),
            (L10n.t("載入 Irism 筆刷…"),"",#selector(loadBrushes)),
            (L10n.t("儲存"),"s",#selector(saveDocument)), (L10n.t("另存原生副本…"),"S",#selector(saveAsDocument)), (L10n.t("匯出白底 PNG…"),"",#selector(exportPNG))
        ]))
        main.addItem(menu(L10n.t("編輯"), [
            (L10n.t("復原"),"z",#selector(undoStroke)), (L10n.t("重做"),"Z",#selector(redoStroke)),
            (L10n.t("剪下"),"x",#selector(cutPixels)), (L10n.t("複製"),"c",#selector(copyPixels)),
            (L10n.t("合併複製"),"C",#selector(copyMerged)), (L10n.t("貼至新圖層"),"v",#selector(pastePixels)),
            (L10n.t("清除選取內容"),"",#selector(clearSelected))
        ]))
        main.addItem(menu(L10n.t("工具"), [
            (L10n.t("返回畫筆"),"b",#selector(brushMode)),
            (L10n.t("平移"),"h",#selector(panTool)),(L10n.t("旋轉"),"r",#selector(turnTool)),
            (L10n.t("左右翻轉"),"f",#selector(mirrorDisplay)),
            (L10n.t("藏色筆"),"",#selector(glazeBrush)),
            (L10n.t("色彩設定"),"",#selector(showInk)),
            (L10n.t("前景色／背景色"),"x",#selector(swapInk)),
            (L10n.t("透明色"),"c",#selector(toggleClearInk)),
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
            (L10n.t("動作庫"),"",#selector(openMotions)),
            (L10n.t("＋ 3D 人偶"),"",#selector(addFigure)),
            (L10n.t("構圖與明暗小稿"),"",#selector(toggleComposition)),
            (L10n.t("智慧清稿"),"",#selector(toggleCleanup))
        ]))
        main.addItem(menu(L10n.t("圖層"), [
            (L10n.t("新增點陣圖層"),"N",#selector(newLayer)), (L10n.t("複製圖層"),"j",#selector(duplicate)),
            (L10n.t("刪除圖層…"),"",#selector(deleteLayer)), (L10n.t("上移一層"),"",#selector(raiseLayer)),
            (L10n.t("下移一層"),"",#selector(lowerLayer)), (L10n.t("切換顯示"),"",#selector(toggle)),
            (L10n.t("鎖定透明度"),"",#selector(lockAlpha)), (L10n.t("鎖定圖層"),"",#selector(lockLayer)),
            (L10n.t("設為參照圖層"),"",#selector(referenceLayer)), (L10n.t("剪裁至下層"),"",#selector(clipLayer))
        ]))
        if let layerMenu=main.items.last?.submenu { MacTools.layerGroups(self,layerMenu,Self.deskSpec.actions) }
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
            (L10n.t("開啟參考圖…"),"",#selector(showReference)),
            (L10n.t("第二檢視"),"",#selector(showSecondary)),
            (L10n.t("置中"),"0",#selector(fit)), (L10n.t("放大"),"=",#selector(zoomIn)), (L10n.t("縮小"),"-",#selector(zoomOut)),
            (L10n.t("逆時針旋轉"),"",#selector(turnLeft)),(L10n.t("順時針旋轉"),"",#selector(turnRight)),
            (L10n.t("重置旋轉"),"",#selector(resetDisplayAngle)),
            (L10n.t("顯示或隱藏側邊面板"),"",#selector(togglePalette))
        ]))
        if let viewMenu=main.items.last?.submenu {MacTools.layerGroups(self,viewMenu,Self.deskSpec.actions,profiles:true)}
        addPanelMenu(to: main)
        let workspace = NSMenu(title: L10n.t("工作室"))
        let entry = NSMenuItem(title: workspace.title, action: nil, keyEquivalent: "")
        entry.submenu = workspace
        main.addItem(entry)
        for list in [workspace,workspaceMenu] {
            let lookup = list.addItem(withTitle: L10n.t("搜尋指令"), action: #selector(findCommand), keyEquivalent: "/")
            lookup.target = self
            lookup.keyEquivalentModifierMask = [.command]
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
        artist.install(main)
        for (key,submenu) in [("工作區",workspaceList),("快速存取",quickList)] {
            let item=main.addItem(withTitle:L10n.t(key),action:nil,keyEquivalent:"")
            submenu.title=item.title
            item.submenu=submenu
        }
        rebuildWorkspaceMenus()
        NSApp.mainMenu = main
    }
    func openReference(){referenceWindow.show(self)}
    @objc private func showReference() {openReference()}
    @objc private func showSecondary() {
        if secondWindow==nil {secondWindow=ReferenceWindow(live:true){ [weak self] in self?.sampleReference($0) }}
        secondWindow?.show(self)
    }
    func sampleReference(_ rgb:UInt32) {
        guard !canvas.interacting,!canvas.editingRig else {return}
        pickInk(rgb)
    }
    private var quickCommands:[ShortcutAction] {
        (prefs.quick ?? Self.quickDefault).compactMap { key in menuActions.first(where:{$0.id==key}) }
    }
    private func rebuildWorkspaceMenus(){
        quickList.removeAllItems()
        for command in quickCommands {
            let item=quickList.addItem(withTitle:command.item.title,action:#selector(runQuick(_:)),keyEquivalent:"")
            item.target=self
            item.representedObject=command.id
        }
        if !quickList.items.isEmpty {quickList.addItem(.separator())}
        quickList.addItem(withTitle:L10n.t("編輯快速存取…"),action:#selector(editQuick),keyEquivalent:"").target=self
        workspaceList.removeAllItems()
        for name in named.keys.sorted() {
            let item=workspaceList.addItem(withTitle:name,action:#selector(switchWorkspace(_:)),keyEquivalent:"")
            item.representedObject=name;item.target=self
        }
        if !named.isEmpty {workspaceList.addItem(.separator())}
        workspaceList.addItem(withTitle:L10n.t("儲存工作區…"),action:#selector(saveWorkspace),keyEquivalent:"").target=self
        if !named.isEmpty {
            workspaceList.addItem(withTitle:L10n.t("管理工作區…"),action:#selector(manageWorkspace),keyEquivalent:"").target=self
        }
        workspaceList.addItem(withTitle:L10n.t("面板配置…"),action:#selector(editLayout),keyEquivalent:"").target=self
    }
    @objc private func runQuick(_ sender:NSMenuItem) {
        guard let id=sender.representedObject as? String,
              let item=menuActions.first(where:{$0.id==id})?.item,let selector=item.action,
              validateMenuItem(item), !canvas.interacting else {return}
        NSApp.sendAction(selector,to:self,from:item)
    }
    @objc private func editQuick() {
        var index=0,source=0
        while !menuActions.isEmpty {
            let items=quickCommands
            let alert=NSAlert()
            alert.messageText=L10n.t("快速存取")
            let form=NSView(frame:NSRect(x:0,y:0,width:410,height:66))
            let candidates=NSPopUpButton(frame:NSRect(x:0,y:35,width:410,height:26),pullsDown:false)
            let current=NSPopUpButton(frame:NSRect(x:0,y:0,width:410,height:26),pullsDown:false)
            candidates.addItems(withTitles:menuActions.map{$0.title})
            current.addItems(withTitles:items.enumerated().map{"\($0.offset+1)   \($0.element.title)"})
            candidates.selectItem(at:source)
            if !items.isEmpty {current.selectItem(at:max(0,min(index,items.count-1)))}
            form.addSubview(candidates);form.addSubview(current)
            alert.accessoryView=form
            for title in ["新增","上移","下移","刪除","使用預設","完成"] {alert.addButton(withTitle:L10n.t(title))}
            for i in 1...3 {alert.buttons[i].isEnabled = !items.isEmpty}
            let decision=alert.runModal().rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
            var keys=items.map{$0.id}
            source=candidates.indexOfSelectedItem
            index=current.indexOfSelectedItem
            switch decision {
            case 0 where menuActions.indices.contains(source):
                let key=menuActions[source].id
                if !keys.contains(key) {keys.append(key)}
                index=keys.firstIndex(of:key) ?? 0
            case 1:if index>0 {keys.swapAt(index,index-1);index-=1}
            case 2:if index>=0 && index+1<keys.count {keys.swapAt(index,index+1);index+=1}
            case 3:if keys.indices.contains(index) {keys.remove(at:index)}
            case 4:keys=Self.quickDefault
            default:return
            }
            prefs.quick=keys;saveDeskPreferences();rebuildWorkspaceMenus()
        }
    }
    private func saveNamed() {
        if preferencesReady,let data=try? JSONEncoder().encode(named) {
            UserDefaults.standard.set(data,forKey:Self.workspaceKey)
        }
        rebuildWorkspaceMenus()
    }
    private func storeWorkspace(_ name:String) {
        prefs.compactOverview=compactOverview
        named[name]=prefs
        saveNamed()
    }
    @objc private func saveWorkspace() {
        let prompt=NSAlert()
        prompt.messageText=L10n.t("儲存工作區…")
        let name=NSTextField(frame:NSRect(x:0,y:0,width:310,height:24))
        name.placeholderString=L10n.t("工作區名稱")
        prompt.accessoryView=name
        prompt.addButton(withTitle:L10n.t("儲存"))
        prompt.addButton(withTitle:L10n.t("取消"))
        guard prompt.runModal() == .alertFirstButtonReturn else {return}
        let text=name.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
        guard !text.isEmpty,text.utf8.count<=160 else {NSSound.beep();return}
        if named[text] != nil {
            let confirm=NSAlert()
            confirm.messageText=L10n.t("工作區已存在")
            confirm.informativeText=text
            confirm.addButton(withTitle:L10n.t("取消"))
            confirm.addButton(withTitle:L10n.t("覆寫"))
            guard confirm.runModal() == .alertSecondButtonReturn else {return}
        }
        storeWorkspace(text)
    }
    @objc private func manageWorkspace() {
        let dialog=NSAlert()
        dialog.messageText=L10n.t("管理工作區…")
        let pick=NSPopUpButton(frame:NSRect(x:0,y:0,width:320,height:28),pullsDown:false)
        pick.addItems(withTitles:named.keys.sorted())
        dialog.accessoryView=pick
        dialog.addButton(withTitle:L10n.t("取消"))
        dialog.addButton(withTitle:L10n.t("重新命名"))
        dialog.addButton(withTitle:L10n.t("刪除"))
        let code=dialog.runModal()
        guard let old=pick.titleOfSelectedItem,let value=named[old] else {return}
        if code == .alertThirdButtonReturn {named.removeValue(forKey:old)}
        else if code == .alertSecondButtonReturn {
            let name=NSTextField(string:old)
            name.frame=NSRect(x:0,y:0,width:320,height:24)
            let change=NSAlert()
            change.messageText=L10n.t("重新命名")
            change.accessoryView=name
            change.addButton(withTitle:L10n.t("儲存"))
            change.addButton(withTitle:L10n.t("取消"))
            guard change.runModal() == .alertFirstButtonReturn else {return}
            let key=name.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
            guard !key.isEmpty,key.utf8.count<=160,named[key]==nil else {NSSound.beep();return}
            named.removeValue(forKey:old);named[key]=value
        } else {return}
        saveNamed()
    }
    @objc private func switchWorkspace(_ item:NSMenuItem) {
        guard let name=item.representedObject as? String,let saved=named[name],!canvas.interacting else {return}
        prefs=saved
        compactOverview=prefs.compactOverview
        commitLayout();rebuildWorkspaceMenus()
    }
    func savedDeskSmoke()->Bool {
        guard !preferencesReady,!window.isVisible else {return false}
        let revision=doc.revision,original=prefs,wasCompact=compactOverview
        defer {prefs=original;compactOverview=wasCompact;named.removeAll();commitLayout();rebuildWorkspaceMenus()}
        prefs.quick=["pick"];prefs.shelfWidth=200;storeWorkspace("A")
        prefs.quick=["toggleCleanup"];prefs.shelfWidth=240;storeWorkspace("B")
        guard let row=workspaceList.items.first(where:{$0.title=="A"}) else {return false}
        switchWorkspace(row)
        guard quickCommands.first?.id=="pick",prefs.shelfWidth==200,named.count==2 else {return false}
        let ink=doc.colours.display
        sampleReference(0x6b52c9)
        let changed=doc.colours.display==0x6b52c9
        sampleReference(ink)
        return changed && doc.revision==revision
    }
    @objc private func popWorkspace(_ sender: NSButton) {
        canvas.finish()
        workspaceMenu.popUp(positioning: nil, at: CGPoint(x: 0, y: sender.bounds.maxY), in: sender)
    }
    func rigHistoryChanged() {
        guard canvas.editingRig else {return}
        undoButton.isEnabled=doc.info(704) != 0
        redoButton.isEnabled=doc.info(705) != 0
    }
    @objc private func openMotions() {
        guard !canvas.interacting else {return}
        if !canvas.editingRig {openRig(doc.info(1662) != 0)}
        window.makeFirstResponder(canvas)
    }
    @objc private func addFigure() {
        guard !canvas.interacting else {return}
        if !canvas.editingRig {openRig(false)}
        else if iw_action(doc.paletteSession,707,0) {canvas.redrawRig();refreshWorkspace()}
    }
    @objc private func toggleComposition() {
        guard !canvas.interacting else {return}
        if canvas.editingRig {window.makeFirstResponder(draftPanel.prompt);return}
        if canvas.tool == .smartCleanup {activate(.brush)}
        if collapsed {collapsed=false;updateLayout()}
        compositionShown.toggle()
        syncDraft()
        if compositionShown {window.makeFirstResponder(draftPanel.prompt)}
        else {window.makeFirstResponder(canvas)}
    }
    @objc private func toggleCleanup() {
        guard !canvas.interacting else {return}
        if collapsed {collapsed=false;updateLayout()}
        activate(canvas.tool == .smartCleanup ? .brush:.smartCleanup)
    }
    func closeComposition() {
        compositionShown=false
        syncDraft()
        window.makeFirstResponder(canvas)
    }
    func syncDraft(){
        let cleanup = !collapsed && canvas.tool == .smartCleanup
        let studio = !collapsed && compositionShown && !cleanup
        portrait.state = canvas.editingRig ? .on:.off
        composition.state = studio && !canvas.editingRig ? .on:.off
        cleanupButton.state = cleanup && !canvas.editingRig ? .on:.off
        draftPanel.update(studio,shelfVisible:!shelf.isHidden,cleanup:cleanup)
    }
    func setCleanupValue(_ op: UInt32,_ value:Int) {
        guard !canvas.interacting,!canvas.editingRig,(op == 379 || op == 392),
              iw_action(doc.paletteSession,op,Int32(value)) else {return}
        if op == 379 {window.invalidateCursorRects(for:canvas)}
        draftPanel.syncCleanup()
    }
    @discardableResult func openRig(_ existing:Bool)->Bool {
        guard !canvas.interacting, !writing else {return false}
        if canvas.editingRig {return existing}
        guard doc.info(700)==0 else {return false}
        canvas.endPan()
        canvas.spectrum.finish(false)
        guard iw_action(doc.paletteSession,existing ? 1661:1660,0) else {
            canvas.report(L10n.t(existing ? "先選擇人偶圖層":"無法開啟人偶編輯器，請檢查目前圖層與畫布尺寸"))
            return false
        }
        canvas.navigationTool=0
        refreshWorkspace()
        if !canvas.cacheRig(){
            leaveRig(false)
            canvas.report(L10n.t("無法開啟人偶編輯器，請檢查目前圖層與畫布尺寸"))
            return false
        }
        return true
    }
    @discardableResult func leaveRig(_ commit:Bool)->Bool {
        guard canvas.editingRig else {return true}
        canvas.finish()
        guard iw_action(doc.paletteSession,commit ? 1662:703,0) else {
            canvas.report(L10n.t("無法套用人偶，請確認圖層未鎖定。"))
            return false
        }
        canvas.navigationTool=0
        if commit {canvas.tool = .brush}
        refreshWorkspace()
        return true
    }
    @discardableResult func adjustFigure(_ input:String)->Bool {
        let phrase=input.trimmingCharacters(in:.whitespacesAndNewlines)
        guard !phrase.isEmpty,!phrase.utf8.contains(0) else {canvas.report(L10n.t("請輸入描述"));return false}
        guard openRig(true) else {return false}
        guard phrase.withCString({iw_command(doc.paletteSession,727,0,$0)}) else {
            canvas.report(L10n.t("未套用調整，請換個說法。"));return false
        }
        canvas.redrawRig()
        refresh("",rebuildLayers:false)
        return true
    }
    func advancedFigure() {
        guard leaveRig(true) else {return}
        FigureEditor.show(self,editingCurrent:true)
    }
    @objc private func editFigure() {
        canvas.finish()
        if canvas.editingRig {advancedFigure()}
        else {openRig(doc.info(1662) != 0)}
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
        _ = brushCommand(1300, 0)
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
        _ = brushCommand(1300, 0)
    }

    func glazeSmoke() -> Bool {
        guard !preferencesReady,!window.isVisible,!glazeRail.isHidden,glazeRail.superview != nil,
              let wheelAction=canvas.spectrum.glazeBrush else {return false}
        let revision=doc.revision
        glazeRail.performClick(nil)
        guard doc.brushID==3,canvas.tool == .brush,glazeRail.state == .on else {return false}
        useBrush(13)
        guard glazeRail.state == .off else {return false}
        wheelAction()
        return doc.brushID==3 && canvas.tool == .brush && glazeRail.state == .on && doc.revision==revision
    }

    func inkPairSmoke() -> Bool {
        guard !preferencesReady,!window.isVisible,canvas.spectrum.supported,
              foregroundChip.frame.intersects(backgroundChip.frame),
              transparentChip.frame.maxY < backgroundChip.frame.minY else {return false}
        let revision=doc.revision
        let brush=doc.brushID
        canvas.spectrum.choose(0x142943)
        backgroundChip.performClick(nil)
        guard doc.colours.secondary,canvas.spectrum.display==0xffffff else {return false}
        swatches.onSelect?(0xb25922)
        foregroundChip.performClick(nil)
        guard doc.rgb==0x142943,doc.colours.background==0xb25922 else {return false}
        swapInk()
        guard canvas.spectrum.display==0xb25922,backgroundChip.chosen else {return false}
        transparentChip.performClick(nil)
        guard doc.colours.transparent,transparentChip.chosen,doc.brushID==brush else {return false}
        toggleClearInk()
        guard doc.rgb==0xb25922,!doc.colours.transparent,backgroundChip.chosen else {return false}
        color.color=InkDesk.rgb(0xb25a24)
        colorChanged()
        swapInk()
        guard doc.colours.background==0xb25a24,doc.colours.foreground==0x142943,
              doc.revision==revision,doc.begin(26,48,1) else {return false}
        doc.move(98,48,1)
        guard doc.perform(.end),let ink=doc.pixels() else {return false}
        transparentChip.performClick(nil)
        guard doc.begin(26,48,1) else {return false}
        doc.move(98,48,1)
        guard doc.perform(.end),let faded=doc.pixels(),faded != ink,doc.perform(.undo),doc.pixels()==ink else {return false}
        canvas.spectrum.choose(0x284669)
        return !doc.colours.transparent && doc.brushID==brush && foregroundChip.chosen && doc.rgb==0x284669
    }

    func startCleanupSmoke() -> Bool {
        guard !preferencesReady,!window.isVisible,canvas.tool == .brush else {return false}
        cleanupButton.performClick(nil)
        return !draftPanel.header.isHidden && draftPanel.cleanupVisible && canvas.tool == .smartCleanup
    }

    func openCompositionSmoke() -> Bool {
        guard !preferencesReady,!window.isVisible,canvas.tool == .brush,
              draftPanel.header.isHidden else {return false}
        composition.performClick(nil)
        return !draftPanel.header.isHidden && draftPanel.header.frame.height > 0
            && draftPanel.hasCompositionControls && !canvas.editingRig && canvas.tool == .brush
    }
    func addFigureSmoke() -> Bool {
        guard !preferencesReady,!window.isVisible,!canvas.editingRig else {return false}
        portrait.performClick(nil)
        return canvas.editingRig && draftPanel.cancelFits && draftPanel.motionSmoke(doc)
    }

    // Runs only on a hidden, isolated AppKit window before preferences are enabled.
    func deskSmoke() -> Bool {
        guard !preferencesReady,!window.isVisible,!canvas.interacting,canvas.tool == .brush,
              draftPanel.header.isHidden,doc.info(1300)==0 else {return false}
        let original=prefs, originalSize=brushSize.integerValue, originalOpacity=opacity.integerValue
        let oldSize = canvas.bounds.width, revision = doc.revision, tip=doc.brushID
        defer {
            prefs=original
            brushSize.integerValue=originalSize
            opacity.integerValue=originalOpacity
            settings()
            collapsed=false
            updateLayout()
        }
        brushSize.integerValue = 37
        opacity.integerValue = 72
        settings()
        guard openCompositionSmoke() else {return false}
        composition.performClick(nil)
        guard draftPanel.header.isHidden, startCleanupSmoke() else {return false}
        cleanupButton.performClick(nil)
        guard canvas.tool == .brush, draftPanel.header.isHidden else {return false}
        guard brushCommand(1300,5) else {return false}
        chooseWorkspaceTool(20)
        guard canvas.tool.rawValue==20, doc.info(1300)==5 else {return false}
        brushMode()
        guard doc.info(1300)==5,brushCommand(1300,0),doc.size==37, opacity.integerValue==72, doc.brushID==tip, doc.info(1300)==0 else {return false}
        prefs.visibility["Brush"] = false
        prefs.visibility["Layers"] = false
        updateLayout()
        guard inspector.isHidden, !shelf.isHidden, canvas.bounds.width >= oldSize else { return false }
        togglePalette()
        guard shelf.isHidden, colourDock.isHidden, canvas.bounds.width > oldSize else { return false }
        togglePalette()
        guard inspector.isHidden, !shelf.isHidden, !colourDock.isHidden else { return false }
        print("PASS  Mac independent canvas tools, retained brush and panel visibility")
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
        // Read only presentation preferences from earlier versions. A saved tool
        // or stage must never intercept the first stroke on a new canvas.
        if let data = defaults.data(forKey: Self.deskKey) ?? defaults.data(forKey:"IrismLab.Desk.v2"),
           data.count <= 256 * 1024,
           let saved = try? JSONDecoder().decode(DeskPrefs.self, from: data) {prefs=saved}
        compactOverview=prefs.compactOverview
        if let data=defaults.data(forKey:Self.workspaceKey),data.count<2_097_152,
           let entries=try? JSONDecoder().decode([String:DeskPrefs].self,from:data) {
            named=entries.filter{(0...2).contains($0.value.layout) && (0...285).contains($0.value.shelfWidth)}
        }
        rebuildWorkspaceMenus()
        preferencesReady=true
        artist.load()
        updateLayout()
    }
    private func saveDeskPreferences() {
        guard preferencesReady else {return}
        prefs.compactOverview=compactOverview
        if let data=try? JSONEncoder().encode(prefs) {
            UserDefaults.standard.set(data,forKey:Self.deskKey)
        }
    }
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
        // Keep access to all eight existing shelves without changing the active brush.
        let shelves=NSMenu()
        let chosen=doc.info(1300)
        for slot in 0..<8 {
            entry(shelves,L10n.t("常用筆刷")+"  "+String(slot+1),1300,slot)
            if slot==chosen {shelves.items.last?.state = .on}
        }
        let label=L10n.t("常用筆刷")+"  "+String(chosen+1)
        menu.addItem(withTitle:label,action:nil,keyEquivalent:"").submenu=shelves
        let count = min(16, doc.info(1301))
        entry(menu, L10n.t("收藏目前筆刷"), 1301, 0, count < 16)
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
        case 1300:
            if brushCommand(1300,row) {
                DispatchQueue.main.async { [weak self] in self?.openFavourites() }
            }
            return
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
            panel.nameFieldStringValue = "Irism-" + String(doc.info(1300)+1) + ".irbrushset"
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
        if canvas.tool == .smartCleanup {setCleanupValue(379,sender.tag);return}
        brushSize.integerValue = sender.tag
        settings()
        brushMode()
    }
    private var strokeMarks: [UInt32: NSImage] = [:]

    private func strokeMark(_ index: Int) -> NSImage? {
        let builtin = Drawing.Tip.allCases
        let id = index < builtin.count ? builtin[index].rawValue : UInt32(index - builtin.count + 20)
        if let cached = strokeMarks[id] { return cached }
        let size = id < 6 ? 19 : min(32,max(6,doc.info(490 + id)))
        var coverage = [UInt8](repeating:0,count:224*48)
        guard coverage.withUnsafeMutableBufferPointer({ b in
            iw_brush_mark(doc.paletteSession,id,Float(size),b.baseAddress,b.count)
        }), let rep = NSBitmapImageRep(bitmapDataPlanes:nil,pixelsWide:224,pixelsHigh:48,
                    bitsPerSample:8,samplesPerPixel:4,hasAlpha:true,isPlanar:false,colorSpaceName:.deviceRGB,
                    bytesPerRow:224*4,bitsPerPixel:32), let out = rep.bitmapData else { return nil }
        for (i,alpha) in coverage.enumerated() {
            let tone = UInt8(Int(alpha) * 230 / 255)
            out[i*4] = tone
            out[i*4+1] = tone
            out[i*4+2] = tone
            out[i*4+3] = alpha
        }
        let stroke = NSImage(size:NSSize(width:48,height:16))
        rep.size = stroke.size
        stroke.addRepresentation(rep)
        strokeMarks[id] = stroke
        return stroke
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
        if let stroke = strokeMark(index) {
            glyph.image = stroke
            glyph.imageScaling = .scaleAxesIndependently
        } else {
            glyph.image = NSImage(systemSymbolName: index < glyphs.count ? glyphs[index] : "paintbrush",
                                  accessibilityDescription: name)
            glyph.contentTintColor = InkDesk.hint
        }
        glyph.widthAnchor.constraint(equalToConstant: 45).isActive = true
        glyph.heightAnchor.constraint(equalToConstant: 16).isActive = true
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
            self.pickInk(rgb)
            self.window.makeFirstResponder(self.canvas)
        }
        canvas.previewChanged = { [weak self] image in self?.navigator.accept(image) }
        canvas.secondaryChanged = { [weak self] image in
            guard let self else {return}
            self.secondWindow?.update(image,from:self.canvas)
        }
        canvas.viewportChanged = { [weak self] in self?.navigator.needsDisplay = true }
        overviewRows = [navHeader,navigator,moveBar,swatchHeader,swatches]
        for v in overviewRows { overview.addSubview(v) }
        for row in [moveBar,swatchHeader] {
            row.leadingAnchor.constraint(equalTo: overview.leadingAnchor, constant: 9).isActive = true
            row.trailingAnchor.constraint(equalTo: overview.trailingAnchor, constant: -9).isActive = true
            row.heightAnchor.constraint(equalToConstant: 25).isActive = true
        }
        for (chip,tag,key) in [(backgroundChip,1,"背景色"),(foregroundChip,0,"前景色"),(transparentChip,2,"透明色")] {
            chip.title=""
            chip.isBordered=false
            chip.tag=tag
            chip.toolTip=L10n.t(key)
            chip.setAccessibilityLabel(L10n.t(key))
            chip.target=self
            chip.action = #selector(chooseInk(_:))
            colourPair.addSubview(chip)
        }
        colourPair.translatesAutoresizingMaskIntoConstraints=false
        colourPair.widthAnchor.constraint(equalToConstant:44).isActive=true
        colourPair.heightAnchor.constraint(equalToConstant:54).isActive=true
        wheelTitle.setContentCompressionResistancePriority(.defaultLow,for:.horizontal)
        wheelTitle.lineBreakMode = .byTruncatingTail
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
            dockTitle.heightAnchor.constraint(equalToConstant: 58),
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
        syncDraft()
        syncOptions()
        window.contentView?.layoutSubtreeIfNeeded()
        draftPanel.arrange()
        window.invalidateCursorRects(for: canvas)
    }

    @objc private func switchInspector() {
        compactOverview.toggle()
        arrangeDock()
        saveDeskPreferences()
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
        layerList.allowsMultipleSelection = true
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
        let tag = Int((flags>>16)&15)
        let colors = [0,0xe75c63,0xef9344,0xe8c746,0x59b973,0x40b8bf,0x5890e8,0xac77db,0x999da5]
        let type = flags & 32 != 0 ? "▸  " : flags & 64 != 0 ? "◇  " : ""
        let title = NSTextField(labelWithString:type + doc.layerTitle(number))
        if tag>0 && tag<colors.count { title.textColor=InkDesk.rgb(colors[tag]) }
        title.lineBreakMode = .byTruncatingTail
        title.font = .systemFont(ofSize: 12, weight: .medium)
        title.toolTip = title.stringValue
        title.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let percent = Int(((flags >> 8) & 255) * 100 + 127) / 255
        var values = ["\(percent)%"]
        if flags & (1<<20) != 0 {values.append("◩")}
        if flags & (1<<22) != 0 {values.append("fx")}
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
        guard !syncingLayer else { return }
        guard !canvas.editingRig else {
            canvas.report(L10n.t("請先確認或取消人偶調整。"))
            syncList(true);return
        }
        let total = doc.layers
        let selected = layerList.selectedRowIndexes.filter { (0..<total).contains($0) }
        let active = layerList.clickedRow
        var rows = selected.map { UInt32(total - 1 - $0) }
        guard !rows.isEmpty else { return }
        if let n = rows.firstIndex(where:{ Int($0) == total - 1 - active }) { rows.swapAt(0,n) }
        canvas.finish()
        let ok = rows.withUnsafeBufferPointer { iw_select_rows(doc.paletteSession,$0.baseAddress,$0.count) }
        if ok {
            refresh("", rebuildLayers:false)
            if rows.count==1 && doc.info(1662) != 0 {openRig(true)}
        } else {syncList(true)}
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
        var selected=IndexSet(integer:row)
        if doc.info(1600)>1 {
            for i in 0..<doc.layers where doc.layerFlags(i)&128 != 0 { selected.insert(doc.layers-i-1) }
        }
        if layerList.selectedRowIndexes != selected || shownLayer != row {
            layerList.selectRowIndexes(selected,byExtendingSelection:false)
            layerList.scrollRowToVisible(row)
        }
        shownRevision = doc.revision
        shownLayer = row
    }
    func applicationDidFinishLaunching(_ notification: Notification) {
        recoveryEnabled = true
        currentRecord?.enableRecovery()
        let first = !CommandLine.arguments.contains("--skip-setup") &&
            !UserDefaults.standard.bool(forKey:"Irism.input.setup.v1") &&
            UserDefaults.standard.data(forKey:Self.deskKey) == nil &&
            UserDefaults.standard.data(forKey:"IrismLab.Desk.v2") == nil
        prepareWindow()
        restoreDesk()
        inkSettings.loadPreferences()
        window.center()
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(canvas)
        NSApp.activate(ignoringOtherApps: true)
        MacUpdater.startup()
        let previous = Drawing.Recovery.folder.flatMap {
            try? FileManager.default.contentsOfDirectory(atPath: $0.path)
        }?.contains(where: { $0.hasSuffix(".irsp") || $0.hasSuffix(".irsp.bak") || $0.hasSuffix(".irsp.pending") }) == true
        if first && !previous { DispatchQueue.main.async { [weak self] in self?.startGuide() } }
        refresh(previous ? L10n.t("有復原草稿 · 檔案 → 開啟復原草稿") : L10n.t("空白鍵拖曳移動 · 雙指捏合縮放 · ⌘S 另存副本"))
    }

    // Same controls, layout and drawing surface for the interactive app and
    // the optional, non-activating AppKit test in Tests/WindowSmoke.swift.
    func prepareWindow() {
        buildMenu()
        window.isReleasedWhenClosed = false
        window.isRestorable = false
        window.appearance = NSAppearance(named: .darkAqua)
        window.backgroundColor = InkDesk.seam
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
        portrait.toolTip = L10n.t("動作庫")
        composition.toolTip = L10n.t("構圖與明暗小稿")
        cleanupButton.toolTip = L10n.t("智慧清稿")
        let top = bar([icon("doc.badge.plus",L10n.t("新增 ⌘N"),#selector(newDocument)),
                       icon("folder",L10n.t("開啟 ⌘O"),#selector(openDocument)),
                       icon("square.and.arrow.down",L10n.t("儲存 ⌘S"),#selector(saveDocument)),
                       icon("square.and.arrow.up",L10n.t("匯出 PNG"),#selector(exportPNG)),
                       undoButton,redoButton,icon("scissors",L10n.t("剪下"),#selector(cutPixels)),
                       icon("doc.on.doc",L10n.t("複製"),#selector(copyPixels)),
                       icon("doc.on.clipboard",L10n.t("貼上"),#selector(pastePixels)),
                       icon("selection.pin.in.out",L10n.t("全選"),#selector(selectAllPixels)),
                       icon("xmark.square",L10n.t("取消選取"),#selector(deselect)),
                       icon("square.stack",L10n.t("新增圖層"),#selector(newLayer)), mode, portrait, NSView(),
                       composition, cleanupButton, icon("sidebar.left", L10n.t("工作區面板…"), #selector(showPanel)),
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
        commandBackground.tone = InkDesk.rgb(IrismDesktop.toolbar)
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

            canvas.bottomAnchor.constraint(equalTo: bottom.topAnchor)
        ])
        shelfLeading?.isActive = true
        shelfWidth?.isActive = true
        canvasRight?.isActive = true
        NSLayoutConstraint.activate(chrome.values.map { $0.anchor })
        paletteWidth?.isActive = true
        draftPanel.install(self,in:body,after:properties,shelf:shelf)
        updateLayout()
        attachPalette(initial: doc.rgb)
        canvas.report = { [weak self] note in self?.refresh(note, rebuildLayers: false) }
        canvas.togglePanels = { [weak self] in self?.togglePalette() }
        canvas.learnedCommand = { [weak self] op in
            if op==7 {self?.findCommand()}
            else {self?.perform(op==4 ? .undo:.redo)}
        }
        canvas.workspaceChanged = { [weak self] in self?.refreshWorkspace() }
        canvas.spectrum.glazeBrush = { [weak self] in self?.glazeBrush() }
        canvas.imageDrop = { [weak self] url in
            guard let host = self else { return false }
            return MacFiles.placeImage(host, url)
        }
        canvas.registerForDraggedTypes([.fileURL])
        useBrush(13)
        settings()
        syncOptions()
        body.layoutSubtreeIfNeeded()
        refresh()
    }

    private func refresh(_ message: String = "", rebuildLayers: Bool = true) {
        let d = doc
        syncDocumentMenu()
        syncDraft()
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
        let version = Bundle.main.object(forInfoDictionaryKey:"IrismBuildLabel") as? String
            ?? (Bundle.main.object(forInfoDictionaryKey:"CFBundleShortVersionString") as? String)
            ?? ""
        window.title = d.name + "    ·    Irism  " + version + "  Mac"
        artist.refresh()
        canvas.spectrum.artworkChanged()
        window.isDocumentEdited = d.dirty
        undoButton.isEnabled = canvas.editingRig ? d.info(704) != 0 : d.canUndo
        redoButton.isEnabled = canvas.editingRig ? d.info(705) != 0 : d.canRedo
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
        let recording=d.info(2140)==0 ? message:"●  "+L10n.t("自動動作")+"  "+String(d.info(2141))
        let note = writing ? L10n.t("正在另存副本…") : (recoveryError ? L10n.t("復原稿寫入失敗，請另存") : recording)
        status.stringValue = size + (note.isEmpty ? "" : "    " + note)
        status.toolTip = note
        refreshDocuments()
        scheduleCheckpoint()
        WorkspacePanel.refresh(self)
    }

    private func syncOptions() {
        let t = canvas.tool
        for slider in [brushSize,opacity,flow,stabilizer] {slider.isEnabled = t != .smartCleanup}
        let railIndex: Int
        let glaze = t == .brush && doc.tip == .glaze
        glazeRail.state = glaze ? .on:.off
        glazeRail.contentTintColor = glaze ? InkDesk.accent:InkDesk.hint
        glazeRail.layer?.backgroundColor = glaze ? InkDesk.active.cgColor:NSColor.clear.cgColor
        if glaze {railIndex = -1}
        else if t == .brush {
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
        let proof = doc.info(1650)
        sheetTitle.stringValue = "▱   " + doc.name + "    ·    " + String(canvas.zoom) + "%" + (proof==0 ? "" : proof==1 ? "  CMYK" : "  Δ CMYK")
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
        if canvas.editingRig {
            canvas.report(L10n.t("請先確認或取消人偶調整。"))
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
        inkSettings.save()
        artist.save()
        saveDeskPreferences()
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
        saveDeskPreferences()
        let next = documents[position > 0 ? position - 1 : 1]
        documents.remove(at: position)
        if response == .discard, let slot = active.slot { writer.async { slot.discard() } }
        displayDocument(next, fresh: false)
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        closeDocument()
        return false
    }

    func windowDidResignKey(_ notification: Notification) { canvas.finish(); canvas.endPan();canvas.clearLearnedKey() }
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
        saveDeskPreferences()
        inkSettings.save()
        artist.save()
        record.display = doc.colours.display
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
        if canvas.document !== next { _ = iw_transfer_clipboard(canvas.document.paletteSession,next.paletteSession) }
        canvas.document = next
        canvas.tool = record.tool
        if fresh {loadBrushPreferences()}
        if preferencesReady {artist.load()}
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
        next.colours=doc.colours
        InkInspector.restore(InkInspector.snapshot(doc),to:next)
        let record = OpenDrawing(next, recover: recoveryEnabled)
        record.display = doc.colours.display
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
        canvas.documentViewport = (2, CGPoint(x: 8, y: -12),0,false)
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
        guard canOpenDocument(),let next=CanvasSetup().run() else {return}
        install(next)
    }
    private var nativeType: UTType { UTType(filenameExtension: "irsp") ?? .data }
    @objc private func findCommand() { MacTools.find(self, Self.deskSpec.actions) }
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
        let extra = ["psd","psb","procreate"] + (doc.info(499) != 0 ? ["clip"] : [])
        panel.allowedContentTypes = directory != nil ? [nativeType] :
            [nativeType,.png,.jpeg,.tiff,UTType(filenameExtension:"webp") ?? .image] +
                extra.compactMap { UTType(filenameExtension:$0) }
        panel.allowsMultipleSelection = false
        guard panel.runModal() == .OK, let url = panel.url else { return }
        if ownsDraft(url) {
            alert(L10n.t("本次工作階段的復原稿"), L10n.t("請用 ⌘S 另存目前的畫布。"))
            return
        }
        guard canOpenDocument() else { return }
        if directory == nil && extra.contains(url.pathExtension.lowercased()) {
            MacFiles.openCopy(self, url)
            return
        }
        guard let next = Drawing.load(url, forEditing: directory == nil) else {
            alert(L10n.t("無法開啟這份檔案"), L10n.t("請確認檔案格式及大小。目前畫布已保留。"))
            return
        }
        if directory != nil { next.markImported() }
        install(next)
    }
    @objc private func saveDocument() { save(png: false) }
    @objc private func saveAsDocument() { save(png: false, saveAs: true) }
    @objc private func exportPNG() { save(png: true) }
    private func save(png: Bool, saveAs: Bool = false) {
        guard !writing, leaveRig(true) else { return }
        canvas.finish()
        let destination: Drawing.NativeDestination
        if !png && !saveAs, let current = doc.destination {
            destination = current
        } else {
            let panel = NSSavePanel()
            panel.title = png ? L10n.t("匯出白底 PNG") : L10n.t("另存 IRSP")
            panel.message = L10n.t("請另選新的檔名。")
            panel.allowedContentTypes = [png ? .png : nativeType]
            let base = (doc.name as NSString).deletingPathExtension
            panel.nameFieldStringValue = base + (png ? L10n.t("-白底.png") : ".irsp")
            guard panel.runModal() == .OK, let url = panel.url else { return }
            guard !FileManager.default.fileExists(atPath: url.path) else {
                alert(L10n.t("目標已存在"), L10n.t("請另選新的檔名。"))
                return
            }
            destination = Drawing.NativeDestination(url)
        }
        guard let owner = currentRecord, let copy = doc.snapshot() else {
            alert(L10n.t("無法另存"), L10n.t("請先完成目前的筆觸。"))
            return
        }
        let ownerID = owner.id
        writing = true
        refresh()
        writer.async {
            let result = Result { () throws -> Drawing.NativeDestination in
                if png {
                    try copy.write(to: destination.url, png: true)
                    return destination
                }
                let actual = try copy.writeChecked(destination)
                MacFiles.savedVersion(at: actual.url)
                return actual
            }
            DispatchQueue.main.async {
                self.writing = false
                switch result {
                case .success(let actual):
                    if !png, let target = self.documents.first(where: { $0.id == ownerID }) {
                        target.drawing.saved(copy, destination: actual)
                        if target.drawing === self.doc && !target.drawing.dirty { self.savedCheckpoint() }
                    }
                    self.refresh(png ? L10n.t("已匯出白底 PNG") : (self.doc.dirty ? L10n.t("已另存，仍有新修改") : L10n.t("已儲存")))
                    if actual.conflict {
                        self.alert(L10n.t("原檔已變動，已另存副本"), actual.url.path)
                    }
                case .failure(let error):
                    self.refresh(L10n.t("另存失敗，畫布仍保留"))
                    self.alert(L10n.t("無法另存"), error.localizedDescription)
                }
            }
        }
    }
    private func perform(_ action: Drawing.Action, layer: Int = 0) {
        canvas.finish()
        if canvas.editingRig {
            if action == .undo || action == .redo {
                _ = iw_action(doc.paletteSession,action == .undo ? 704:705,0)
                canvas.redrawRig()
                refresh("",rebuildLayers:false)
            } else {canvas.report(L10n.t("請先確認或取消人偶調整。"))}
            return
        }
        let ok = doc.perform(action, layer: layer)
        if ok && action == .select && doc.info(1662) != 0 {openRig(true);return}
        canvas.invalidateImage(selection: true)
        window.makeFirstResponder(canvas)
        refresh(ok ? "" : L10n.t("無法執行這項操作"), rebuildLayers: action != .select)
    }
    @objc private func undoStroke() { perform(.undo) }
    @objc private func redoStroke() { perform(.redo) }
    @objc private func layerChanged() { perform(.select, layer: doc.layers - layers.indexOfSelectedItem - 1) }
    @objc private func toggle() { perform(.toggle) }
    private func activate(_ next: Drawing.Tool) {
        guard leaveRig(true) else {return}
        canvas.finish()
        canvas.tool = next
        if next == .smartCleanup {compositionShown=false}
        let count = Drawing.Tool.allCases.count
        if mode.numberOfItems > count { mode.removeItem(at: count) }
        if next.extended { mode.addItem(withTitle: next.title) }
        mode.selectItem(at: next.extended ? count : Int(next.rawValue))
        saveDeskPreferences()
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
    @objc private func turnLeft(){canvas.turn(-5)}
    @objc private func turnRight(){canvas.turn(5)}
    @objc private func mirrorDisplay(){canvas.turn(0,flip:true)}
    @objc private func resetDisplayAngle(){canvas.turn(-canvas.viewAngle)}
    @objc private func panTool(){canvas.finish();canvas.navigationTool=1;window.makeFirstResponder(canvas)}
    @objc private func turnTool(){canvas.finish();canvas.navigationTool=2;window.makeFirstResponder(canvas)}
    @objc private func zoomIn() { zoom(1.25) }
    @objc private func zoomOut() { zoom(0.8) }
    private func zoom(_ delta: CGFloat) {
        canvas.zoom(by: delta, at: CGPoint(x: canvas.bounds.midX, y: canvas.bounds.midY))
    }
    @objc private func glazeBrush() { useBrush(3) }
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
        guard leaveRig(true) else {return}
        guard Drawing.Tip(rawValue: id) != nil || (id >= 20 && id - 20 < UInt32(doc.info(17))) else { return }
        canvas.finish()
        tipSizes[doc.brushID] = brushSize.doubleValue
        if id==2 {doc.colours.transparent=false;syncInk()}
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
        strokeMarks.removeAll(keepingCapacity:true)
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
    @objc private func smaller() {
        if canvas.tool == .smartCleanup {setCleanupValue(379,max(1,doc.info(379)*5/6));return}
        brushSize.doubleValue = max(1, (brushSize.doubleValue / 1.2).rounded(.down)); settings()
    }
    @objc private func bigger() {
        if canvas.tool == .smartCleanup {setCleanupValue(379,min(256,(doc.info(379)*6+4)/5));return}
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
    }
    @objc private func togglePalette() {
        canvas.finish()
        canvas.spectrum.finish(true)
        collapsed.toggle()
        updateLayout()
        window.makeFirstResponder(canvas)
        refresh("", rebuildLayers: false)
    }
    @objc private func showInk() {
        guard !canvas.interacting else {return}
        inkSettings.show()
    }
    func refreshInk(picked:Bool) {
        syncingInk = !picked
        canvas.spectrum.workspacePicked()
        syncingInk=false
    }
    private func syncInk() {
        let pair=doc.colours
        foregroundChip.colour=pair.foreground
        backgroundChip.colour=pair.background
        foregroundChip.chosen = !pair.transparent && !pair.secondary
        backgroundChip.chosen = !pair.transparent && pair.secondary
        transparentChip.chosen=pair.transparent
    }
    private func applyInk(_ working:UInt32, _ display:UInt32, pick:Bool) {
        doc.rgb=working
        doc.colours.display=display
        artist.refresh()
        if pick {doc.colours.transparent=false}
        swatches.current=display
        color.color=InkDesk.rgb(Int(display))
        syncInk()
        if pick && doc.tip == .eraser && canvas.tool == .brush {useBrush(previousPen)}
    }
    private func pickInk(_ display:UInt32) {
        if canvas.spectrum.supported {canvas.spectrum.choose(display)}
        else {applyInk(display,display,pick:true)}
    }
    private func selectInk(_ slot:Int) {
        guard !canvas.interacting,!canvas.editingRig else {return}
        canvas.spectrum.finish(false)
        if slot==2 {
            if doc.tip == .eraser {useBrush(previousPen)}
            if canvas.tool != .brush {activate(.brush)}
            doc.colours.transparent.toggle()
            syncInk()
        } else {
            let target=slot==1 ? doc.colours.background:doc.colours.foreground
            doc.colours.secondary=slot==1
            doc.colours.transparent=false
            if canvas.spectrum.supported && gw_wheel_set(doc.paletteSession,5,target) {
                refreshInk(picked:true)
            } else {pickInk(target)}
        }
        window.makeFirstResponder(canvas)
    }
    @objc private func chooseInk(_ sender:NSButton) {selectInk(sender.tag)}
    @objc private func swapInk() {selectInk(doc.colours.secondary ? 0:1)}
    @objc private func toggleClearInk() {selectInk(2)}

    private func attachPalette(initial: UInt32) {
        canvas.spectrum.attach(initial: initial, session: { [weak self] in
            self?.doc.paletteSession
        }) { [weak self] working, display, pick in
            guard let self else { return }
            self.applyInk(working,display,pick:pick && !self.syncingInk)
        }
        if !canvas.spectrum.supported {applyInk(doc.rgb,initial,pick:false)}
        else if gw_wheel_set(doc.paletteSession,5,initial) {refreshInk(picked:false)}
    }
    @objc private func colorChanged() {
        guard let rgb = color.color.usingColorSpace(.sRGB) else { return }
        func byte(_ f: CGFloat) -> UInt32 { UInt32((min(1,max(0,f)) * 255).rounded()) }
        let chosen = (byte(rgb.redComponent) << 16) | (byte(rgb.greenComponent) << 8) | byte(rgb.blueComponent)
        pickInk(chosen)
    }
}

// This surface never receives a drawing handle. Pressure calibration and
// editing the personal response do not create layers or undo entries.
@MainActor
private final class PenSetup: NSView {
    private let pad=NSRect(x:0,y:49,width:348,height:200)
    private let plot=NSRect(x:370,y:59,width:176,height:180)
    private var trail:[(CGPoint,Float?,Bool)]=[]
    private var raw:[Float]=[]
    private var tracking=false
    private var node:Int?
    private var lastTime: TimeInterval = -1
    private var knots:[Float] = [0.10,0.10,0.50,0.50,0.95,0.95]
    private var dirty=false
    private let enabled=NSButton(checkboxWithTitle:L10n.t("使用個人曲線"),target:nil,action:nil)
    private let status=NSTextField(labelWithString:"")
    init(_ response:PenResponse) {
        super.init(frame:NSRect(x:0,y:0,width:558,height:285))
        if let saved=response.personal?.points, response.personal?.usable==true {
            knots=saved
            enabled.state=response.mode==4 ? .on:.off
        }
        enabled.target=self;enabled.action = #selector(enable)
        enabled.frame=NSRect(x:0,y:8,width:187,height:26)
        addSubview(enabled)
        let choices = [L10n.t("自動調整筆壓"),L10n.t("還原線性"),L10n.t("清除試筆")]
        for (i,name) in choices.enumerated() {
            let button = NSButton(title:name,target:self,action:#selector(change(_:)))
            button.bezelStyle = .rounded;button.font = .systemFont(ofSize:12)
            button.tag=i
            button.frame=NSRect(x:190+CGFloat(i)*123,y:6,width:122,height:30)
            addSubview(button)
        }
        status.frame=NSRect(x:0,y:253,width:555,height:21)
        status.stringValue=L10n.t("請用平常的力道，從輕到重畫幾筆。")
        addSubview(status)
        toolTip=L10n.t("拖曳控制點，點空白處新增，雙擊刪除。")
    }
    required init?(coder:NSCoder){return nil}
    @objc private func enable(){dirty=true;needsDisplay=true}
    private func value(_ p:Float) -> Float {
        enabled.state == .on ? knots.withUnsafeBufferPointer { iw_pressure_value(p,$0.baseAddress,$0.count/2) } : p
    }
    private func controlPoint(_ i:Int) -> CGPoint {
        CGPoint(x:plot.minX + CGFloat(knots[2*i])*plot.width,y:plot.minY + CGFloat(knots[2*i+1])*plot.height)
    }
    @objc private func change(_ b:NSButton) {
        switch b.tag {
        case 0:
            var result=[Float](repeating:0,count:6)
            let ok=raw.withUnsafeBufferPointer { iw_pressure_fit($0.baseAddress,$0.count,&result,6) }
            if !ok { status.stringValue=L10n.t("筆壓變化不足，請再試幾筆。");return }
            knots=result;enabled.state = .on;dirty=true
        case 1:knots=[0.10,0.10,0.50,0.50,0.95,0.95];enabled.state = .off;dirty=true
        default:trail.removeAll();raw.removeAll()
        }
        status.stringValue="";needsDisplay=true
    }
    func accept(_ response: PenResponse) {
        guard dirty else { return }
        if enabled.state == .off {response.select(0);return}
        response.adopt(PenCurve(light:0.10,firm:0.95,points:knots))
    }
    override func draw(_ dirtyRect:NSRect) {
        NSColor(white:0.98,alpha:1).setFill();pad.fill()
        NSGraphicsContext.saveGraphicsState();NSBezierPath(rect:pad).addClip()
        NSColor(srgbRed:0.10,green:0.17,blue:0.23,alpha:1).setStroke()
        var previous=CGPoint.zero
        for (p,input,start) in trail {
            let stroke=NSBezierPath()
            stroke.move(to:start ? p:previous);stroke.line(to:p)
            stroke.lineCapStyle = .round
            stroke.lineWidth=max(0.7,CGFloat(input.map(value) ?? 0.26)*17)
            stroke.stroke();previous=p
        }
        NSGraphicsContext.restoreGraphicsState()
        InkDesk.field.setFill();plot.insetBy(dx:-9,dy:-9).fill()
        NSColor(white:0.34,alpha:1).setStroke()
        let lines=NSBezierPath()
        for j in 0...4 {
            let x=plot.minX+plot.width*CGFloat(j)/4,y=plot.minY+plot.height*CGFloat(j)/4
            lines.move(to:CGPoint(x:x,y:plot.minY));lines.line(to:CGPoint(x:x,y:plot.maxY))
            lines.move(to:CGPoint(x:plot.minX,y:y));lines.line(to:CGPoint(x:plot.maxX,y:y))
        }
        lines.stroke()
        InkDesk.accent.setFill();InkDesk.accent.setStroke()
        let line=NSBezierPath();line.move(to:plot.origin)
        for i in 0..<(knots.count/2) {
            let at=controlPoint(i)
            line.line(to:at)
            NSBezierPath(ovalIn:NSRect(x:at.x-4,y:at.y-4,width:8,height:8)).fill()
        }
        line.line(to:CGPoint(x:plot.maxX,y:plot.maxY));line.lineWidth=2;line.stroke()
    }
    private func move(_ at:CGPoint, index:Int) {
        let i=index*2
        guard knots.indices.contains(i+1) else { return }
        let left:Float=i>0 ? knots[i-2]+0.01:0.01
        let right:Float=i+2<knots.count ? knots[i+2]-0.01:0.99
        let bottom:Float=i>0 ? knots[i-1]:0
        let top:Float=i+3<knots.count ? knots[i+3]:1
        knots[i]=max(left,min(right,Float((at.x-plot.minX)/plot.width)))
        knots[i+1]=max(bottom,min(top,Float((at.y-plot.minY)/plot.height)))
        enabled.state = .on;enable()
    }
    override func mouseDown(with event:NSEvent) {
        let p=convert(event.locationInWindow,from:nil)
        if pad.contains(p) {
            tracking=true;lastTime = -1;feed(event,true);return
        }
        guard plot.insetBy(dx:-6,dy:-6).contains(p) else {return}
        for i in 0..<(knots.count/2) {
            let pt=controlPoint(i)
            if hypot(pt.x-p.x,pt.y-p.y)<10 {
                if event.clickCount>=2 && knots.count>2 {
                    knots.removeSubrange((2*i)..<(2*i+2));enable();return
                }
                node=i;return
            }
        }
        guard knots.count<32 else {return}
        var j=0
        while j*2<knots.count && controlPoint(j).x<p.x { j+=1 }
        let near:Float=j>0 ? knots[2*j-2]:0
        let far:Float=2*j<knots.count ? knots[2*j]:1
        guard far-near>=0.021 else {return}
        knots.insert(contentsOf:[0,0],at:2*j)
        node=j;move(p,index:j)
    }
    private func feed(_ event:NSEvent,_ begin:Bool) {
        guard tracking,trail.count<8192,event.timestamp>lastTime else {return}
        lastTime=event.timestamp
        let p=convert(event.locationInWindow,from:nil)
        let stylus=event.type == .tabletPoint || event.subtype == .tabletPoint
        let input: Float? = stylus && event.pressure.isFinite ? min(1,max(0,event.pressure)):nil
        if let v=input,v>0 {
            raw.append(v)
            status.stringValue="\(Int(100*v))% → \(Int(100*value(v)))%    ·    \(raw.count)"
        } else if !stylus { status.stringValue=L10n.t("只接受數位筆筆壓") }
        trail.append((p,input,begin));needsDisplay=true
    }
    override func mouseDragged(with event:NSEvent) {
        if let index=node {move(convert(event.locationInWindow,from:nil),index:index)}
        else { feed(event,false) }
    }
    override func tabletPoint(with event:NSEvent) {feed(event,false)}
    override func mouseUp(with event:NSEvent){tracking=false;node=nil}
    override func tabletProximity(with event:NSEvent){if !event.isEnteringProximity{tracking=false;node=nil}}
    static func selfCheck() -> Bool {
        let response=PenResponse(defaults:nil)
        let pad=PenSetup(response)
        for i in 0..<100 {pad.raw.append(0.03+Float(i)*0.007)}
        let b=NSButton();b.tag=0;pad.change(b);pad.accept(response)
        guard response.mode==4, response.response(0)==0, response.response(1)==1,
              abs(response.response(pad.knots[2])-0.5)<0.001 else {return false}
        pad.move(CGPoint(x:460,y:160),index:1)
        return pad.knots.withUnsafeBufferPointer {iw_pressure_valid($0.baseAddress,3)}
    }
}

extension Studio {
    static func verifyPenGuide() -> Bool { PenSetup.selfCheck() }
    @objc private func inputSettings() {
        canvas.finish(cancel:true)
        InputLearning().run(canvas)
        window.makeFirstResponder(canvas)
    }
    @objc private func startGuide() {
        canvas.finish()
        let response=canvas.spectrum.pressure
        let test=PenSetup(response)
        let old=canvas.navigation
        let form=NSView(frame:NSRect(x:0,y:0,width:490,height:193))
        let buttons=[old.right,old.middle].enumerated().map { i,value -> NSPopUpButton in
            let y=CGFloat(158-i*33)
            let label=NSTextField(labelWithString:L10n.t(i==0 ? "滑鼠右鍵":"滑鼠中鍵"))
            label.frame=NSRect(x:0,y:y,width:192,height:22);form.addSubview(label)
            let menu=NSPopUpButton(frame:NSRect(x:199,y:y,width:220,height:26),pullsDown:false)
            menu.addItems(withTitles:[L10n.t("跟隨系統"),L10n.t("取色"),L10n.t("平移"),L10n.t("橡皮擦")])
            menu.selectItem(at:value);form.addSubview(menu);return menu
        }
        var numbers=[NSTextField](),inverted=[NSButton]()
        let names=["縮放速度","旋轉速度","平移速度"]
        for k in 0..<3 {
            let y=CGFloat(83-36*k)
            let label=NSTextField(labelWithString:L10n.t(names[k]) + "  %")
            label.frame=NSRect(x:0,y:y,width:189,height:24);form.addSubview(label)
            let item=NSTextField(string:String([old.zoom,old.turn,old.pan][k]))
            item.frame=NSRect(x:199,y:y,width:82,height:24);form.addSubview(item);numbers.append(item)
            let check=NSButton(checkboxWithTitle:L10n.t("轉向相反"),target:nil,action:nil)
            check.frame=NSRect(x:302,y:y,width:180,height:24)
            check.state=[old.reverseZoom,old.reverseTurn,old.reversePan][k] ? .on:.off
            form.addSubview(check);inverted.append(check)
        }
        let finish = NSView(frame:NSRect(x:0,y:0,width:420,height:42))
        let edit=NSButton(title:L10n.t("自訂快捷鍵"),target:self,action:#selector(editShortcuts))
        edit.bezelStyle = .rounded;edit.frame=NSRect(x:0,y:6,width:174,height:30);finish.addSubview(edit)
        let special=NSButton(title:L10n.t("特殊按鍵與觸控圈"),target:self,action:#selector(inputSettings))
        special.bezelStyle = .rounded;special.frame=NSRect(x:175,y:6,width:245,height:30);finish.addSubview(special)
        let messages=["你希望筆壓有什麼手感？","你希望如何操作畫布？","你希望如何使用快捷鍵？"]
        let views:[NSView]=[test,form,finish]
        var page=0
        defer {
            UserDefaults.standard.set(true,forKey:"Irism.input.setup.v1")
            window.makeFirstResponder(canvas)
        }
        while true {
            let dialog=NSAlert()
            dialog.messageText=L10n.t(messages[page]);dialog.accessoryView=views[page]
            dialog.addButton(withTitle:L10n.t(page==2 ? "完成":"下一步"))
            dialog.addButton(withTitle:L10n.t("略過"))
            if page>0 { dialog.addButton(withTitle:L10n.t("上一步")) }
            let decision=dialog.runModal()
            if decision == .alertThirdButtonReturn { page=max(0,page-1);continue }
            guard decision == .alertFirstButtonReturn else {return}
            if page<2 {page+=1;continue}
            let values=numbers.map {Int($0.stringValue) ?? 0}
            guard values.allSatisfy({(10...400).contains($0)}) else {NSSound.beep();page=1;continue}
            test.accept(response)
            let nav=Canvas.Navigation(right:buttons[0].indexOfSelectedItem,middle:buttons[1].indexOfSelectedItem,
                zoom:values[0],turn:values[1],pan:values[2],
                reverseZoom:inverted[0].state == .on,reverseTurn:inverted[1].state == .on,reversePan:inverted[2].state == .on)
            canvas.navigation=nav
            nav.save()
            return
        }
    }
}
