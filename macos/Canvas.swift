import AppKit

final class Canvas: NSView {
    var document: Drawing {
        willSet { finish(cancel: true) }
        didSet { endPan(); fit(); invalidateImage(selection: true) }
    }
    var report: (String) -> Void = { _ in }
    var togglePanels: () -> Void = {}
    var workspaceChanged: () -> Void = {}
    // Downsample the committed display frame, never request a second page
    // render from Rust while processing a pointer sample.
    var previewChanged: ((CGImage) -> Void)?
    var viewportChanged: (() -> Void)?
    private var previewDirty = true
    #if IRISM_METAL
    private var metal: MetalPresenter?
    #endif
    private var image: CGImage?
    private var selection: CGImage?
    private var pendingTool: Drawing.Tool?
    private var start = CGPoint.zero
    private var endpoint = CGPoint.zero
    private var outline = CGMutablePath()
    private var restoreCombine: Int?
    var tool: Drawing.Tool = .brush {
        didSet { window?.invalidateCursorRects(for: self) }
    }
    var interacting: Bool { pendingTool != nil || pendingContact || document.drawing }
    private var scale: CGFloat = 1
    private var offset = CGPoint.zero
    private var camera = [Double](repeating: 0, count: 20)
    var documentViewport: (CGFloat, CGPoint) {
        get { (scale,offset) }
        set {
            guard newValue.0.isFinite, newValue.1.x.isFinite, newValue.1.y.isFinite else { return }
            scale = newValue.0
            offset = newValue.1
            camera[0] = 0
            project()
            window?.invalidateCursorRects(for: self)
            needsDisplay = true
            viewportChanged?()
        }
    }
    private var anchor: CGPoint?
    private var spaceDown = false
    private var eraser = false
    let spectrum = SpectrumModel()
    private var lastSample: (TimeInterval, CGPoint, Float)?
    private var penStroke = false
    private var pendingContact = false

    init(document: Drawing) {
        self.document = document
        super.init(frame: .zero)
        #if IRISM_METAL
        metal = MetalPresenter(host: self)
        #endif
    }
    required init?(coder: NSCoder) { return nil }
    override var isOpaque: Bool { true }
    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override func resetCursorRects() {
        if spaceDown {
            addCursorRect(bounds, cursor: .openHand)
            return
        }
        if tool == .translate {
            addCursorRect(bounds, cursor: .openHand)
            return
        }
        let diameter = CGFloat(document.size) * paper.width / CGFloat(document.width)
        guard tool == .brush, diameter >= 5, diameter < 121 else {
            addCursorRect(bounds, cursor: .crosshair)
            return
        }
        // A native cursor stays smooth during heavy compositing without
        // requiring a canvas repaint for every hover packet.
        let side = ceil(diameter) + 6
        let center = CGPoint(x: side / 2, y: side / 2)
        let image = NSImage(size: NSSize(width: side, height: side))
        image.lockFocus()
        let ring = NSBezierPath(ovalIn: CGRect(x: center.x - diameter / 2, y: center.y - diameter / 2,
                                                width: diameter, height: diameter))
        NSColor.black.withAlphaComponent(0.8).setStroke()
        ring.lineWidth = 2.5
        ring.stroke()
        NSColor.white.setStroke()
        ring.lineWidth = 1
        ring.stroke()
        image.unlockFocus()
        addCursorRect(bounds, cursor: NSCursor(image: image, hotSpot: center))
    }

    // Drawing and input share one camera. Keep only the desktop fit ratio
    // and offset as the per-document bookmark.
    private func project(_ op: UInt32? = nil, _ a: CGFloat = 0, _ b: CGFloat = 0,
                         _ c: CGFloat = 0, _ d: CGFloat = 0) {
        let w = Double(document.width), h = Double(document.height)
        let vw = Double(max(1,bounds.width)), vh = Double(max(1,bounds.height))
        if camera[0] != w || camera[1] != h || camera[2] != vw || camera[3] != vh {
            camera[0] = w; camera[1] = h; camera[15] = 1
            guard iw_nav_step(&camera,20,0,vw,vh,0,0),
                  iw_nav_step(&camera,20,9,Double(offset.x),Double(offset.y),Double(scale),0) else { return }
        }
        guard let command = op,
              iw_nav_step(&camera,20,command,Double(a),Double(b),Double(c),Double(d)),
              command != 5 else { return }
        scale = CGFloat(camera[4]/camera[9])
        offset = CGPoint(x:camera[5]-vw/2,y:camera[6]-vh/2)
    }
    var paper: CGRect {
        project()
        return CGRect(x: bounds.minX + CGFloat(camera[18]), y: bounds.minY + CGFloat(camera[19]),
                      width: CGFloat(camera[0]*camera[4]), height: CGFloat(camera[1]*camera[4]))
    }
    var zoom: Int {
        Int((paper.width * (window?.backingScaleFactor ?? 1) * 100 / CGFloat(document.width)).rounded())
    }
    func fit() {
        project(1)
        window?.invalidateCursorRects(for: self)
        needsDisplay = true
        viewportChanged?()
    }
    func centerOnPaper(_ unit: CGPoint) {
        guard !interacting, unit.x.isFinite, unit.y.isFinite else { return }
        project(8,unit.x,unit.y)
        needsDisplay = true
        viewportChanged?()
    }
    func requestPreview() {
        previewDirty = true
        needsDisplay = true
    }
    func reloadPage() {
        if interacting { finish(cancel: true) }
        endPan()
        document.resetPresentation()
        invalidateImage(selection: true)
        fit()
        requestPreview()
    }

    func zoom(by delta: CGFloat, at p: CGPoint) {
        guard !interacting, delta.isFinite else { return }
        project(6,p.x-bounds.minX,p.y-bounds.minY,delta)
        window?.invalidateCursorRects(for: self)
        needsDisplay = true
        viewportChanged?()
        report("")
    }

    func invalidateImage(selection changed: Bool = false) {
        image = nil
        previewDirty = true
        #if IRISM_METAL
        metal?.invalidateImage()
        #endif
        if changed { selection = nil }
        needsDisplay = true
    }
    override func draw(_ dirtyRect: NSRect) {
        #if IRISM_METAL
        metal?.hide()
        #endif
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        // AppKit may hand us a dirty rectangle larger than our view.
        ctx.saveGState()
        defer { ctx.restoreGState() }
        ctx.clip(to: bounds)
        ctx.setFillColor(NSColor(calibratedWhite: 0.20, alpha: 1).cgColor)
        ctx.fill(dirtyRect)
        let w = document.width, h = document.height
        if image == nil, let data = document.displayPixels(),
           let provider = CGDataProvider(data: data as CFData), let space = CGColorSpace(name: CGColorSpace.sRGB) {
            image = CGImage(width: w, height: h, bitsPerComponent: 8, bitsPerPixel: 32,
                            bytesPerRow: w * 4, space: space,
                            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
                            provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent)
        }
        guard let image = image else { return }
        let rect = paper
        if previewDirty && !interacting {
            previewDirty = false
            previewChanged?(image)
        }
        #if IRISM_METAL
        if !document.drawing && !document.hasSelection && pendingTool == nil,
           metal?.present(image: image, paper: rect, zoom: zoom) == true { return }
        #endif
        ctx.saveGState()
        ctx.translateBy(x: rect.minX, y: rect.maxY)
        ctx.scaleBy(x: 1, y: -1)
        ctx.interpolationQuality = zoom > 120 ? .none : .medium
        ctx.draw(image, in: CGRect(origin: .zero, size: rect.size))
        if document.hasSelection {
            if selection == nil { selection = document.selectionMask() }
            if let mask = selection {
                let dst = CGRect(origin: .zero, size: rect.size)
                ctx.clip(to: dst, mask: mask)
                ctx.setFillColor(NSColor(calibratedWhite: 0.08, alpha: 0.36).cgColor)
                ctx.fill(dst)
            }
        }
        ctx.restoreGState()
        if pendingTool != nil {
            ctx.saveGState()
            ctx.clip(to: rect)
            ctx.setLineWidth(1.5)
            ctx.setStrokeColor(NSColor.black.cgColor)
            ctx.addPath(outline)
            ctx.strokePath()
            ctx.setLineWidth(1)
            ctx.setLineDash(phase: 0, lengths: [4, 4])
            ctx.setStrokeColor(NSColor.white.cgColor)
            ctx.addPath(outline)
            ctx.strokePath()
            ctx.restoreGState()
        }
    }

    private func location(_ event: NSEvent) -> CGPoint {
        convert(event.locationInWindow, from: nil)
    }

    private func pixel(_ p: CGPoint) -> CGPoint {
        guard p.x.isFinite, p.y.isFinite else { return p }
        project(5,p.x-bounds.minX,p.y-bounds.minY)
        return CGPoint(x:camera[16],y:camera[17])
    }
    private func button(_ event: NSEvent, _ base: UInt32, selecting: Bool = false) -> UInt32 {
        var flags = base
        if selecting { flags |= 8 }
        if event.modifierFlags.contains(.shift) { flags |= 16 }
        if event.modifierFlags.contains(.option) { flags |= 32 }
        return iw_nav_button(0, flags)
    }

    private func beginGesture(_ mode: Drawing.Tool, _ event: NSEvent) {
        let p = location(event)
        guard !interacting, anchor == nil, paper.contains(p) else { return }
        let mapped = button(event,0,selecting:mode.selects)
        if mode.selects && mapped >= 5 {
            let previous = document.info(40)
            if document.edit(.combine, Int(mapped - 4)) { restoreCombine = previous }
        }
        guard document.gesture(mode, .begin, pixel(p)) else {
            resetGesture()
            report(L10n.t("目前無法使用此工具"))
            return
        }
        pendingTool = mode
        start = p
        endpoint = p
        outline = CGMutablePath()
        outline.move(to: p)
    }

    private func extendGesture(_ mode: Drawing.Tool, _ event: NSEvent) {
        let p = location(event)
        guard p != endpoint else { return }
        endpoint = p
        _ = document.gesture(mode, .move, pixel(p))
        let preview = mode.extended ? MacTools.preview(mode.rawValue) : mode
        if preview == .lasso {
            outline.addLine(to: p)
        } else {
            let rect = CGRect(x: min(p.x, start.x), y: min(p.y, start.y),
                              width: abs(p.x - start.x), height: abs(p.y - start.y))
            outline = CGMutablePath()
            switch preview {
            case .rectangle: outline.addRect(rect)
            case .ellipse: outline.addEllipse(in: rect)
            case .translate:
                outline.move(to: start)
                outline.addLine(to: p)
            default: break
            }
        }
        needsDisplay = true
    }

    private func resetGesture() {
        pendingTool = nil
        outline = CGMutablePath()
        if let previous = restoreCombine { _ = document.edit(.combine, previous) }
        restoreCombine = nil
        needsDisplay = true
    }

    private func endGesture(_ mode: Drawing.Tool, _ event: NSEvent) {
        let ok = document.gesture(mode, .commit, pixel(location(event)))
        resetGesture()
        if ok && mode == .dropper { spectrum.workspacePicked() }
        if mode != .dropper { invalidateImage(selection: true) }
        if mode.extended && ok { workspaceChanged(); return }
        report(ok ? "" : L10n.t("沒有變更，請確認圖層、選取範圍或參照來源"))
    }

    // Some drivers report stylus samples as mouse events with subtype
    // tabletPoint, others also send standalone tabletPoint events.
    private func feed(_ event: NSEvent) {
        guard document.drawing || pendingContact else { return }
        let p = location(event)
        let point = pixel(p)
        let x = Float(point.x), y = Float(point.y)
        let stylus = event.type == .tabletPoint || event.subtype == .tabletPoint
        // Duplicate mouse packets and a mouse-up without tablet data must
        // not insert a full-pressure dab at the end of a pen stroke.
        if penStroke || document.drawing {
            let motion = iw_nav_route(1,penStroke ? 2 : 3,stylus ? 2 : 3,0)
            guard motion & 4 != 0 else { return }
        }
        if stylus { penStroke = true }
        let raw: Float = stylus ? event.pressure : 1
        guard raw.isFinite, raw > 0, x.isFinite, y.isFinite else { return }
        guard event.timestamp.isFinite else { return }
        if let last = lastSample, event.timestamp < last.0 || (last.0 == event.timestamp && last.1 == p && last.2 == raw) { return }
        lastSample = (event.timestamp, p, raw)
        let tilt = stylus ? PenPacket.tilt(event.tilt.x * 90, event.tilt.y * 90) : .zero
        let force = spectrum.pressure.sample(stylus ? raw : nil, pen: stylus, tilt: tilt)
        let mask = stylus ? event.cgEvent?.getIntegerValueField(.tabletEventPointButtons) ?? 0 : 0
        gw_pen_context(document.paletteSession, stylus ? 1 : 0, stylus && eraser,
                       UInt32(truncatingIfNeeded: mask) & 0xffff, stylus)
        gw_pen_axes(document.paletteSession, Float(tilt.x), Float(tilt.y), -1,
                    PenPacket.milliseconds(event.timestamp))
        if document.drawing {
            document.move(x, y, force)
        } else if pendingContact && force > 0 {
            pendingContact = false
            if !document.begin(x, y, force, inverted: stylus && eraser) {
                report(L10n.t("無法落筆，請選擇可見且未鎖定的點陣層"))
                return
            }
        } else { return }
        invalidateImage()
    }

    override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        let stylus = event.subtype == .tabletPoint
        if penStroke && !stylus { return }
        if pendingContact || document.drawing { finish() }
        if pendingTool != nil { finish(cancel: true) }
        let mapped = button(event,spaceDown ? 1 : 0,selecting:tool.selects)
        if mapped == 2 { anchor = location(event); return }
        guard !document.drawing, anchor == nil, paper.contains(location(event)) else { return }
        if (mapped == 1 || tool != .brush) && !(eraser && stylus) {
            beginGesture(mapped == 1 ? .dropper : tool, event)
            return
        }
        pendingContact = true
        feed(event)
    }
    override func mouseDragged(with event: NSEvent) {
        if anchor != nil { pan(event) }
        else if let mode = pendingTool { extendGesture(mode, event) }
        else { feed(event) }
    }
    override func mouseUp(with event: NSEvent) {
        if let mode = pendingTool { endGesture(mode, event); return }
        if document.drawing { feed(event) }
        finish()
    }
    override func rightMouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        if button(event,2) == 1 { beginGesture(.dropper, event) }
    }
    override func rightMouseDragged(with event: NSEvent) {
        if pendingTool == .dropper { extendGesture(.dropper, event) }
    }
    override func rightMouseUp(with event: NSEvent) {
        if pendingTool == .dropper { endGesture(.dropper, event) }
    }
    override func tabletProximity(with event: NSEvent) {
        if penStroke && (!event.isEnteringProximity || eraser != (event.pointingDeviceType == .eraser)) {
            finish()
        }
        eraser = event.isEnteringProximity && event.pointingDeviceType == .eraser
    }
    override func tabletPoint(with event: NSEvent) {
        if pendingContact || document.drawing { feed(event) }
    }
    override func cancelOperation(_ sender: Any?) { finish(cancel: true) }
    func finish(cancel: Bool = false) {
        // A tool drag only commits on mouse-up. Resigning focus, opening a
        // menu or invoking Escape must not apply an unfinished move or fill.
        if let mode = pendingTool {
            _ = document.gesture(mode, .cancel, pixel(endpoint))
            resetGesture()
        }
        pendingContact = false
        lastSample = nil
        penStroke = false
        anchor = nil
        if document.drawing {
            document.perform(cancel ? .cancel : .end)
            invalidateImage()
            report(document.limitHit ? L10n.t("已達圖塊上限，這一筆已取消") : "")
        }
    }
    func endPan() {
        anchor = nil
        spaceDown = false
        window?.invalidateCursorRects(for: self)
    }
    override func keyDown(with event: NSEvent) {
        let modifiers = event.modifierFlags.intersection([.control, .option, .command, .shift])
        if event.keyCode == 48 && modifiers.isEmpty {
            if !event.isARepeat && !interacting { togglePanels() }
        } else if (event.keyCode == 51 || event.keyCode == 117) && modifiers.isEmpty &&
                    !interacting && document.hasSelection {
            if !event.isARepeat && iw_command(document.paletteSession, 228, 0, "") {
                workspaceChanged()
            }
        } else if event.keyCode == 49 {
            spaceDown = true
            window?.invalidateCursorRects(for: self)
        } else if event.keyCode == 53 {
            if interacting || anchor != nil { finish(cancel: true) }
            else if document.hasSelection {
                _ = document.edit(.deselect)
                invalidateImage(selection: true)
                report("")
            }
        } else if (123...126).contains(event.keyCode), !interacting, anchor == nil,
                  (tool == .translate || document.hasSelection),
                  modifiers.subtracting(.shift).isEmpty {
            let distance: CGFloat = modifiers.contains(.shift) ? 10 : 1
            let dx: CGFloat = event.keyCode == 123 ? -distance : (event.keyCode == 124 ? distance : 0)
            let dy: CGFloat = event.keyCode == 126 ? -distance : (event.keyCode == 125 ? distance : 0)
            let ok = document.gesture(.translate, .begin, .zero)
                && document.gesture(.translate, .commit, CGPoint(x: dx, y: dy))
            invalidateImage(selection: true)
            report(ok ? "" : L10n.t("無法移動選取區或圖層"))
        }
        else { super.keyDown(with: event) }
    }
    override func keyUp(with event: NSEvent) {
        if event.keyCode == 49 { endPan() } else { super.keyUp(with: event) }
    }
    private func pan(_ event: NSEvent) {
        guard let start = anchor else { return }
        let p = location(event)
        project(7,p.x-start.x,p.y-start.y)
        anchor = p
        needsDisplay = true
        viewportChanged?()
    }
    override func otherMouseDown(with event: NSEvent) {
        if !interacting && button(event,4) == 2 { anchor = location(event) }
    }
    override func otherMouseDragged(with event: NSEvent) { pan(event) }
    override func otherMouseUp(with event: NSEvent) { anchor = nil }
    override func magnify(with event: NSEvent) { zoom(by: 1 + event.magnification, at: location(event)) }
    override func scrollWheel(with event: NSEvent) {
        guard !interacting else { return }
        let precise = event.hasPreciseScrollingDeltas
        let command = event.modifierFlags.contains(.command)
        let op: UInt32 = command ? (precise ? 12 : 13) : (precise ? 11 : 10)
        let p = location(event)
        project(op,p.x-bounds.minX,p.y-bounds.minY,event.scrollingDeltaX,event.scrollingDeltaY)
        window?.invalidateCursorRects(for:self)
        needsDisplay = true
        viewportChanged?()
        report("")
    }
}
