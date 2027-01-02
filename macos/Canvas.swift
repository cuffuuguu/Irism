import AppKit

final class Canvas: NSView {
    var document: Drawing {
        willSet { finish(cancel: true) }
        didSet { endPan(); fit(); invalidateImage(selection: true) }
    }
    var imageDrop: ((URL) -> Bool)?
    private func imageURL(_ info: NSDraggingInfo) -> URL? {
        guard !editingRig, !interacting, imageDrop != nil, info.draggingSourceOperationMask.contains(.copy),
              let list = info.draggingPasteboard.readObjects(forClasses:[NSURL.self],
                    options:[.urlReadingFileURLsOnly:true]) as? [URL], list.count == 1,
              let file = list.first, ["png","jpg","jpeg","webp","tif","tiff"].contains(file.pathExtension.lowercased())
              else { return nil }
        return file
    }
    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        imageURL(sender) != nil ? .copy : []
    }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        guard let url = imageURL(sender), let drop = imageDrop else { return false }
        return drop(url)
    }
    var report: (String) -> Void = { _ in }
    var togglePanels: () -> Void = {}
    var workspaceChanged: () -> Void = {}
    // Downsample the committed display frame, never request a second page
    // render from Rust while processing a pointer sample.
    var previewChanged: ((CGImage) -> Void)?
    var secondaryChanged: ((CGImage) -> Void)?
    var viewportChanged: (() -> Void)?
    private var previewDirty = true
    #if IRISM_METAL
    private var metal: MetalPresenter?
    #endif
    private var image: CGImage?
    var rigChanged: () -> Void = {}
    var cancelRig: () -> Void = {}
    private(set) var draggingJoint = false
    private var draftImage: CGImage?
    var editingRig: Bool { document.info(1660) == 1 }

    func redrawRig() {
        draftImage = nil
        needsDisplay = true
        rigChanged()
    }

    // Draw the combined draft instead of overlaying an existing scene twice.
    // Editing uses the same view transform and inverse as the ink tools.
    @discardableResult func cacheRig() -> Bool {
        guard editingRig else { draftImage = nil; return false }
        let r = paper
        let density = window?.backingScaleFactor ?? 1
        let edge = max(256, min(draggingJoint ? 608 : 1536, max(r.width,r.height) * density))
        let ratio = edge / CGFloat(max(document.width,document.height))
        let width = max(1,Int((CGFloat(document.width) * ratio).rounded()))
        let height = max(1,Int((CGFloat(document.height) * ratio).rounded()))
        if let frame = draftImage, width == frame.width && height == frame.height { return true }
        var data = Data(count: width*height*4)
        let ok = data.withUnsafeMutableBytes { (bytes:UnsafeMutableRawBufferPointer) in
            iw_figure_canvas(document.paletteSession, bytes.bindMemory(to:UInt8.self).baseAddress, bytes.count,
                             UInt32(width),UInt32(height))
        }
        guard ok, let provider = CGDataProvider(data:data as CFData),
              let space = CGColorSpace(name:CGColorSpace.sRGB) else {draftImage=nil;return false}
        draftImage=CGImage(width:width,height:height,bitsPerComponent:8,bitsPerPixel:32,bytesPerRow:width*4,
            space:space,bitmapInfo:CGBitmapInfo(rawValue:CGImageAlphaInfo.noneSkipLast.rawValue),provider:provider,
            decode:nil,shouldInterpolate:true,intent:.defaultIntent)
        return draftImage != nil
    }

    @discardableResult func moveRig(_ phase:UInt32, point:CGPoint) -> Bool {
        guard editingRig,phase == 0 || draggingJoint else {return false}
        if phase == 0 && (!containsInk(point) || !cacheRig()) { return false }
        let p = pixel(point)
        let x = Float(min(1,max(0,p.x / CGFloat(document.width))))
        let y = Float(min(1,max(0,p.y / CGFloat(document.height))))
        let ok = iw_figure_drag(document.paletteSession,phase,x,y)
        draggingJoint = ok && phase < 2
        if ok {
            draftImage = nil
            needsDisplay = true
            if phase != 1 {rigChanged()}
        }
        return ok
    }

    private var selection: CGImage?
    private var pendingTool: Drawing.Tool?
    private var start = CGPoint.zero
    private var endpoint = CGPoint.zero
    private var outline = CGMutablePath()
    private var restoreCombine: Int?
    var tool: Drawing.Tool = .brush {
        didSet { navigationTool = 0; window?.invalidateCursorRects(for: self) }
    }
    var interacting: Bool { pendingTool != nil || pendingContact || document.drawing || draggingJoint }
    private var scale: CGFloat = 1
    private var offset = CGPoint.zero
    private var camera = [Double](repeating: 0, count: 20)
    var documentViewport: (CGFloat, CGPoint, CGFloat, Bool) {
        get { (scale,offset, viewAngle, mirrored) }
        set {
            guard newValue.0.isFinite, newValue.1.x.isFinite, newValue.1.y.isFinite else { return }
            scale = newValue.0
            offset = newValue.1
            camera[0] = 0;camera[7]=Double(newValue.2);camera[8]=newValue.3 ? 1:0
            project()
            window?.invalidateCursorRects(for: self)
            needsDisplay = true
            viewportChanged?()
        }
    }
    struct Navigation: Codable {
        var right = 0, middle = 0
        var zoom = 100, turn = 100, pan = 100
        var reverseZoom = false, reverseTurn = false, reversePan = false
        var valid: Bool {
            (0...3).contains(right) && (0...3).contains(middle) &&
                [zoom,turn,pan].allSatisfy { (10...400).contains($0) }
        }
        static func read() -> Navigation {
            guard let data=UserDefaults.standard.data(forKey:"Irism.input.navigation.v1"),
                  let saved=try? JSONDecoder().decode(Navigation.self,from:data), saved.valid else { return Navigation() }
            return saved
        }
        func save() {
            guard valid, let data=try? JSONEncoder().encode(self) else { return }
            UserDefaults.standard.set(data,forKey:"Irism.input.navigation.v1")
        }
    }
    var navigation = Navigation.read()
    var learned=LearnedInput.load()
    var learnedCommand:((Int)->Void)?
    private var heldKey:UInt16?
    private var heldTool:Int=0
    var navigationTool = 0 { didSet { window?.invalidateCursorRects(for:self) } }
    private var rotateDrag = false
    private var sideEraser = false
    var viewAngle: CGFloat { CGFloat(camera[7]) }
    var mirrored: Bool { camera[8] != 0 }
    private var viewTransform: CGAffineTransform {
        let r=paper
        return CGAffineTransform(translationX:r.midX,y:r.midY)
            .rotated(by:viewAngle * .pi/180)
            .scaledBy(x:mirrored ? -1:1,y:1)
            .translatedBy(x:-r.midX,y:-r.midY)
    }
    func viewPoint(for paperPoint: CGPoint) -> CGPoint { paperPoint.applying(viewTransform) }
    private func paperPoint(_ p: CGPoint) -> CGPoint { p.applying(viewTransform.inverted()) }
    func containsInk(_ point:CGPoint) -> Bool { paper.contains(paperPoint(point)) }
    func visibleCorners(in area: CGRect) -> [CGPoint] {
        let b=bounds,r=paper
        guard r.width>0 && r.height>0 else {return []}
        let back=viewTransform.inverted()
        return [CGPoint(x:b.minX,y:b.minY),CGPoint(x:b.maxX,y:b.minY),
                CGPoint(x:b.maxX,y:b.maxY),CGPoint(x:b.minX,y:b.maxY)].map {
            let p=$0.applying(back)
            return CGPoint(x:area.minX+(p.x-r.minX)*area.width/r.width,y:area.minY+(p.y-r.minY)*area.height/r.height)
        }
    }
    func turn(_ degrees:CGFloat, flip:Bool = false) {
        guard !interacting && degrees.isFinite else {return}
        project(4,1,degrees,flip ? 1:0)
        window?.invalidateCursorRects(for:self)
        needsDisplay=true
        viewportChanged?()
        report("")
    }
    func coordinateSmoke() -> Bool {
        let saved=documentViewport
        defer { documentViewport=saved }
        let p=CGPoint(x:paper.minX+paper.width*0.32,y:paper.minY+paper.height*0.57)
        let a=pixel(p)
        turn(37,flip:true)
        let b=pixel(viewPoint(for:p))
        return mirrored && abs(viewAngle-37)<0.001 && abs(a.x-b.x)<0.001 && abs(a.y-b.y)<0.001
            && containsInk(viewPoint(for:p))
    }
    override func rotate(with event:NSEvent) {
        if anchor == nil { turn(-CGFloat(event.rotation) * CGFloat(navigation.turn)/100 * (navigation.reverseTurn ? -1:1)) }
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
        if spaceDown || navigationTool != 0 {
            addCursorRect(bounds, cursor: .openHand)
            return
        }
        if editingRig {
            addCursorRect(bounds,cursor:document.info(709)==0 ? .crosshair : .openHand)
            return
        }
        if tool == .translate {
            addCursorRect(bounds, cursor: .openHand)
            return
        }
        let pixels = tool == .smartCleanup ? CGFloat(document.info(379)) : CGFloat(document.size)
        let diameter = pixels * paper.width / CGFloat(document.width)
        guard tool == .brush || tool == .smartCleanup, diameter >= 5, diameter < 121 else {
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
            let angle=camera[7], flip=camera[8]
            camera[0] = w; camera[1] = h; camera[15] = 1
            guard iw_nav_step(&camera,20,0,vw,vh,0,0) else {return}
            camera[7]=angle;camera[8]=flip
            guard iw_nav_step(&camera,20,9,Double(offset.x),Double(offset.y),Double(scale),0) else { return }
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
        draftImage = nil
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
        let desk = IrismDesktop.desk
        ctx.setFillColor(NSColor(srgbRed: CGFloat((desk >> 16) & 255) / 255,
                                 green: CGFloat((desk >> 8) & 255) / 255,
                                 blue: CGFloat(desk & 255) / 255, alpha: 1).cgColor)
        ctx.fill(dirtyRect)
        if editingRig && cacheRig(), let frame = draftImage {
            let rect = paper
            ctx.concatenate(viewTransform)
            ctx.translateBy(x:rect.minX,y:rect.maxY)
            ctx.scaleBy(x:1,y:-1)
            ctx.interpolationQuality = .high
            ctx.draw(frame,in:CGRect(origin:.zero,size:rect.size))
            return
        }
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
        if previewDirty {secondaryChanged?(image)}
        if previewDirty && !interacting {
            previewDirty = false
            previewChanged?(image)
        }
        #if IRISM_METAL
        if viewAngle == 0 && !mirrored && !document.drawing && !document.hasSelection && pendingTool == nil,
           metal?.present(image: image, paper: rect, zoom: zoom) == true { return }
        #endif
        ctx.concatenate(viewTransform)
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
        if pendingTool?.liquid == true {return}
        if pendingTool != nil {
            ctx.saveGState()
            ctx.clip(to: rect)
            if pendingTool == .smartCleanup {
                // Only show the footprint while tracking. The shared engine applies one edit on release.
                ctx.setLineWidth(max(1,CGFloat(document.info(379)) * rect.width / CGFloat(document.width)))
                ctx.setLineCap(.round)
                ctx.setLineJoin(.round)
                ctx.setStrokeColor(NSColor.systemTeal.withAlphaComponent(0.34).cgColor)
                ctx.addPath(outline)
                ctx.strokePath()
                ctx.restoreGState()
                return
            }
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
        let side = base == 2 ? navigation.right : base == 4 ? navigation.middle : 0
        return iw_nav_button(UInt32(side),flags)
    }

    private func beginGesture(_ mode: Drawing.Tool, _ event: NSEvent) {
        let p = location(event)
        guard !interacting, anchor == nil, containsInk(p) else { return }
        if mode == .smartCleanup && document.info(393) == 0 {
            report(L10n.t("請先選取有線稿的可編輯圖層。"))
            return
        }
        let mapped = button(event,0,selecting:mode.selects)
        if mode.selects && mapped >= 5 {
            let previous = document.info(40)
            if document.edit(.combine, Int(mapped - 4)) { restoreCombine = previous }
        }
        guard document.gesture(mode, .begin, pixel(p)) else {
            resetGesture()
            report(L10n.t(mode == .smartCleanup ? "請先選取有線稿的可編輯圖層。" : "目前無法使用此工具"))
            return
        }
        pendingTool = mode
        if mode.liquid {invalidateImage()}
        start = paperPoint(p)
        endpoint = p
        outline = CGMutablePath()
        outline.move(to: start)
    }

    private func extendGesture(_ mode: Drawing.Tool, _ event: NSEvent) {
        let screen = location(event)
        guard screen != endpoint else { return }
        endpoint = screen
        let ok=document.gesture(mode,.move,pixel(screen))
        if mode.liquid {
            if !ok {finish(cancel:true)}
            // AppKit coalesces dirty regions at display cadence, without a timer
            // or creating undo entries while tracking.
            invalidateImage()
            return
        }
        let p=paperPoint(screen)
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
        if pendingTool?.liquid == true {invalidateImage()}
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
        gw_pen_context(document.paletteSession, stylus ? 1 : 0, (stylus && eraser) || sideEraser,
                       UInt32(truncatingIfNeeded: mask) & 0xffff, stylus)
        gw_pen_axes(document.paletteSession, Float(tilt.x), Float(tilt.y), -1,
                    PenPacket.milliseconds(event.timestamp))
        if document.drawing {
            document.move(x, y, force)
        } else if pendingContact && force > 0 {
            pendingContact = false
            if !document.begin(x, y, force, inverted: (stylus && eraser) || sideEraser) {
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
        if editingRig {
            if spaceDown || heldTool==2 || navigationTool != 0 {
                rotateDrag = !spaceDown && navigationTool == 2
                anchor = location(event)
            } else { moveRig(0,point:location(event)) }
            return
        }
        if heldTool != 0 && !(eraser && stylus) {
            switch heldTool {
            case 1:beginGesture(.dropper,event)
            case 2:anchor=location(event)
            case 3:if containsInk(location(event)) {sideEraser=true;pendingContact=true;feed(event)}
            default:break
            }
            return
        }
        if event.modifierFlags.contains([.command,.shift]),!interacting {
            let point=pixel(location(event))
            if point.x>=0 && point.y>=0 && point.x<CGFloat(document.width) && point.y<CGFloat(document.height) {
                let packed=Int32(Int(point.x)+Int(point.y)*document.width)
                if iw_action(document.paletteSession,1630,packed) {workspaceChanged()}
            }
            return
        }
        let mapped = button(event,spaceDown ? 1 : 0,selecting:tool.selects)
        if mapped == 2 || navigationTool != 0 {
            rotateDrag = mapped != 2 && navigationTool == 2
            anchor = location(event); return
        }
        guard !document.drawing, anchor == nil, containsInk(location(event)) else { return }
        if (mapped == 1 || tool != .brush) && !(eraser && stylus) {
            beginGesture(mapped == 1 ? .dropper : tool, event)
            return
        }
        pendingContact = true
        feed(event)
    }
    override func mouseDragged(with event: NSEvent) {
        if anchor != nil { pan(event) }
        else if draggingJoint {moveRig(1,point:location(event))}
        else if let mode = pendingTool { extendGesture(mode, event) }
        else { feed(event) }
    }
    override func mouseUp(with event: NSEvent) {
        if draggingJoint {moveRig(2,point:location(event));return}
        if let mode = pendingTool { endGesture(mode, event); return }
        if document.drawing { feed(event) }
        finish()
    }
    private func beginButton(_ event:NSEvent, _ flag:UInt32) {
        guard !interacting, anchor == nil else {return}
        window?.makeFirstResponder(self)
        let binding=learned.event(MacSignal.side(event),flags:eraser && event.subtype == .tabletPoint ? 8:0)
        if binding.0>=4 {dispatchBound(binding,at:location(event));return}
        let action=binding.0>0 ? UInt32(binding.0):button(event,flag)
        if editingRig {
            if action==2 {anchor=location(event)}
            return
        }
        switch action {
        case 1: beginGesture(.dropper,event)
        case 2: anchor=location(event)
        case 3 where containsInk(location(event)):
            sideEraser=true;pendingContact=true;feed(event)
        default:break
        }
    }
    private func moveButton(_ event:NSEvent) {
        if anchor != nil {pan(event)}
        else if pendingTool == .dropper {extendGesture(.dropper,event)}
        else if sideEraser {feed(event)}
    }
    private func releaseButton(_ event:NSEvent) {
        if pendingTool == .dropper {endGesture(.dropper,event)}
        else if sideEraser {finish()}
        anchor=nil
    }
    override func rightMouseDown(with event: NSEvent) {beginButton(event,2)}
    override func rightMouseDragged(with event: NSEvent) {moveButton(event)}
    override func rightMouseUp(with event: NSEvent) {releaseButton(event)}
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
        if draggingJoint {moveRig(3,point:.zero)}
        // A tool drag only commits on mouse-up. Resigning focus, opening a
        // menu or invoking Escape must not apply an unfinished move or fill.
        if let mode = pendingTool {
            _ = document.gesture(mode, .cancel, pixel(endpoint))
            resetGesture()
        }
        pendingContact = false
        lastSample = nil
        penStroke = false
        anchor = nil;rotateDrag=false;sideEraser=false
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
    private func dispatchBound(_ value:(Int,CGFloat),at point:CGPoint) {
        let (command,amount)=value
        guard !interacting,anchor==nil,amount.isFinite else {return}
        switch command {
        case 4,5,7:learnedCommand?(command)
        case 8:zoom(by:CGFloat(pow(1.1,Double(max(-12,min(12,amount))))),at:point)
        case 9:turn(5*amount)
        case 10,11:
            let distance=amount*32
            project(7,command==10 ? distance:0,command==11 ? distance:0)
            needsDisplay=true;viewportChanged?()
        default:break
        }
    }
    func clearLearnedKey() {
        heldKey=nil;heldTool=0
    }
    private func boundKey(_ event:NSEvent)->Bool {
        guard !interacting,anchor==nil,let signal=MacSignal.key(event) else {return false}
        let command=learned.event(signal,flags:event.isARepeat ? 4:0)
        guard command.0 != 0 else {return false}
        if command.0<4 {
            heldKey=event.keyCode
            heldTool=command.0
        } else {
            var p=window.map{convert($0.mouseLocationOutsideOfEventStream,from:nil)} ?? .zero
            if !bounds.contains(p) {p=CGPoint(x:bounds.midX,y:bounds.midY)}
            dispatchBound(command,at:p)
        }
        return true
    }
    override func performKeyEquivalent(with event:NSEvent)->Bool {
        if window?.firstResponder === self,event.type == .keyDown,boundKey(event) {return true}
        return super.performKeyEquivalent(with:event)
    }
    override func resignFirstResponder()->Bool {
        clearLearnedKey()
        return super.resignFirstResponder()
    }
    override func keyDown(with event: NSEvent) {
        if boundKey(event) {return}
        let modifiers = event.modifierFlags.intersection([.control, .option, .command, .shift])
        if (event.keyCode==105 || event.keyCode==107) && modifiers == [.option] {
            let sign:CGFloat = (event.keyCode==105) != navigation.reverseTurn ? 1 : -1
            turn(sign*5*CGFloat(navigation.turn)/100)
        } else if event.keyCode == 48 && modifiers.isEmpty {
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
            else if editingRig { cancelRig() }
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
        if heldKey==event.keyCode {clearLearnedKey();return}
        if event.keyCode == 49 { endPan() } else { super.keyUp(with: event) }
    }
    private func pan(_ event: NSEvent) {
        guard let start = anchor else { return }
        let p = location(event)
        if rotateDrag {
            project(4,1,(p.x-start.x) * 0.4)
        } else { project(7,p.x-start.x,p.y-start.y) }
        anchor = p
        needsDisplay = true
        viewportChanged?()
    }
    override func otherMouseDown(with event: NSEvent) {beginButton(event,4)}
    override func otherMouseDragged(with event: NSEvent) {moveButton(event)}
    override func otherMouseUp(with event: NSEvent) {releaseButton(event)}
    override func magnify(with event: NSEvent) { zoom(by: 1 + event.magnification, at: location(event)) }
    override func scrollWheel(with event: NSEvent) {
        guard !interacting else { return }
        let precise = event.hasPreciseScrollingDeltas
        let command = event.modifierFlags.contains(.command)
        let op: UInt32 = command ? (precise ? 12 : 13) : (precise ? 11 : 10)
        let p = location(event)
        let x=event.scrollingDeltaX,y=event.scrollingDeltaY
        let flags:UInt32=(x != 0 && y != 0 ? 1:0) | (precise ? 2:0)
        let binding=learned.event(MacSignal.wheel(event),flags:flags,delta:Float(abs(x)>abs(y) ? x:y))
        if binding.0>=4 {dispatchBound(binding,at:p);return}
        if event.modifierFlags.contains(.option) {
            let direction:CGFloat=navigation.reverseTurn ? 1 : -1
            turn((abs(x)>abs(y) ? x:y) * (precise ? 0.25:5) * CGFloat(navigation.turn)/100 * direction)
            return
        }
        let zooming=command || (!precise && x==0)
        let reversed=zooming ? navigation.reverseZoom:navigation.reversePan
        let rate=CGFloat(zooming ? navigation.zoom:navigation.pan)/100 * (reversed ? -1:1)
        project(op,p.x-bounds.minX,p.y-bounds.minY,x*rate,y*rate)
        window?.invalidateCursorRects(for:self)
        needsDisplay = true
        viewportChanged?()
        report("")
    }
}
