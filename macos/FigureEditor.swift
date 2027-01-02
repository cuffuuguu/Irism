import AppKit

enum FigureCatalog {

    private struct Catalog: Decodable {
        let options: [String:[String]]
        let ranges: [String:[Int]]
        let limbJoints: [Int]
        let pleats: [Int]
    }
    private static let catalog: Catalog? = {
        let lang = UInt32(L10n.current)
        let n = Int(iw_pose_schema(lang,nil,0))
        guard (1...1_048_576).contains(n) else { return nil }
        var bytes = Data(count:n+1)
        let copied = bytes.withUnsafeMutableBytes { (p:UnsafeMutableRawBufferPointer) in
            iw_pose_schema(lang,p.bindMemory(to:UInt8.self).baseAddress,.init(p.count))
        }
        guard Int(copied) == n else { return nil }
        bytes.count = n
        return try? JSONDecoder().decode(Catalog.self,from:bytes)
    }()
    static func choices(_ op:UInt32) -> [String] { catalog?.options[String(op)] ?? [] }
    static func range(_ op:UInt32) -> ClosedRange<Int>? {
        guard let r = catalog?.ranges[String(op)], r.count == 2, r[0] < r[1] else { return nil }
        return r[0]...r[1]
    }
    static var limbJoints: [Int] { catalog?.limbJoints ?? [] }
    static var pleats: [Int] { catalog?.pleats ?? [] }
}

/// One paged shelf for both the canvas and the full-size editor. Render only
/// visible cards; both instances share the same thumbnail cache.
@MainActor
private final class MotionShelf:NSView {
    private static let images=NSCache<NSNumber,NSImage>()
    private let titles=FigureCatalog.choices(728)
    private var first=0
    private let previous=NSButton(),next=NSButton()
    private var cards=[NSButton]()
    var choose:((Int)->Void)?
    private var capacity:Int {max(1,min(16,Int(max(0,bounds.width-52)/72)))}
    private static func picture(_ i:Int)->NSImage? {
        let key=NSNumber(value:i)
        if let cached=images.object(forKey:key) {return cached}
        let w=96,h=112
        var pixels=Data(count:w*h*4)
        let ok=pixels.withUnsafeMutableBytes { (p:UnsafeMutableRawBufferPointer) in
            iw_motion_preview(UInt32(i),p.bindMemory(to:UInt8.self).baseAddress,.init(p.count),UInt32(w),UInt32(h))
        }
        guard ok,let space=CGColorSpace(name:CGColorSpace.sRGB),let source=CGDataProvider(data:pixels as CFData),
              let image=CGImage(width:w,height:h,bitsPerComponent:8,bitsPerPixel:32,bytesPerRow:w*4,
                  space:space,bitmapInfo:CGBitmapInfo(rawValue:CGImageAlphaInfo.last.rawValue),
                  provider:source,decode:nil,shouldInterpolate:true,intent:.defaultIntent) else {return nil}
        let result=NSImage(cgImage:image,size:NSSize(width:60,height:70))
        images.setObject(result,forKey:key,cost:w*h*4)
        return result
    }
    override init(frame:NSRect) {
        super.init(frame:frame)
        Self.images.countLimit=32
        for (button,title) in [(previous,"‹"),(next,"›")] {
            button.title=title;button.isBordered=false
            button.font = .systemFont(ofSize:22,weight:.medium)
            button.target=self;button.action = #selector(tap(_:))
            addSubview(button)
        }
    }
    required init?(coder:NSCoder){return nil}
    func arrange() {
        guard bounds.width>54,bounds.height>0 else {return}
        let n=min(capacity,titles.count)
        guard n>0 else {return}
        first=min(first,((titles.count-1)/n)*n)
        let shown=min(n,titles.count-first)
        let span=min(114,floor((bounds.width-52)/CGFloat(n)))
        let origin=floor((bounds.width-span*CGFloat(n))/2)
        previous.frame=NSRect(x:origin-25,y:0,width:24,height:bounds.height)
        next.frame=NSRect(x:origin+span*CGFloat(n)+1,y:0,width:24,height:bounds.height)
        previous.isEnabled=first>0;next.isEnabled=first+shown<titles.count
        previous.toolTip=L10n.t("動作庫")+"  ‹"
        next.toolTip=L10n.t("動作庫")+"  ›"
        while cards.count<shown {
            let b=NSButton()
            b.isBordered=false
            b.font = .systemFont(ofSize:10,weight:.medium)
            b.imagePosition = .imageAbove
            b.imageScaling = .scaleProportionallyDown
            b.setButtonType(.momentaryPushIn)
            b.target=self;b.action = #selector(tap(_:))
            b.wantsLayer=true
            b.layer?.backgroundColor=NSColor(white:0.19,alpha:1).cgColor
            b.layer?.cornerRadius=4
            b.cell?.lineBreakMode = .byTruncatingTail
            addSubview(b);cards.append(b)
        }
        for (i,b) in cards.enumerated() {
            b.isHidden=i>=shown
            guard i<shown else {continue}
            let index=first+i
            b.frame=NSRect(x:origin+CGFloat(i)*span+2,y:1,width:span-4,height:bounds.height-2)
            if b.image==nil || b.tag != index {
                b.tag=index
                b.title=titles[index];b.toolTip=b.title
                b.setAccessibilityLabel(b.title)
                b.image=Self.picture(index)
            }
        }
    }
    @objc private func tap(_ sender:NSButton) {
        if sender===previous {first=max(0,first-capacity);arrange()}
        else if sender===next {if first+capacity<titles.count {first+=capacity};arrange()}
        else if titles.indices.contains(sender.tag) {choose?(sender.tag)}
    }
    func smoke(_ document:Drawing)->Bool {
        guard titles.count>=2,!cards.isEmpty,document.info(704)==0 else {return false}
        let before=document.revision,selected=document.info(706)
        if next.isEnabled {
            next.performClick(nil)
            guard first>0,cards.first?.image != nil else {return false}
            previous.performClick(nil)
        }
        guard first==0,cards.allSatisfy({$0.isHidden || ($0.image != nil && !$0.title.isEmpty)}) else {return false}
        for b in cards.reversed() where !b.isHidden {
            b.performClick(nil)
            if document.info(704) != 0 {break}
        }
        guard document.info(704) != 0,document.info(706)==selected,
              iw_action(document.paletteSession,704,0),document.info(705) != 0 else {return false}
        return document.revision==before && document.info(706)==selected
    }
}

// A modal editing session keeps drafts apart from the canvas and its save operations.
// Only an accepted draft is committed to the layer stack.
@MainActor
final class FigureEditor: NSObject, NSWindowDelegate {
    private let document: Drawing
    private let window: NSWindow
    private let desk = Surface(frame: .zero)
    private let preview = Viewport(frame: .zero)
    private let inspector = Surface(frame: .zero)
    private let scroll = NSScrollView(frame: .zero)
    private let motions=MotionShelf(frame:.zero)
    private let tabs = NSSegmentedControl(labels: [L10n.t("姿勢"),L10n.t("體型"),L10n.t("手腳"),L10n.t("捏臉"),L10n.t("鏡頭"),L10n.t("光源"),L10n.t("顯示"),L10n.t("衣著"),L10n.t("物件")],
                                          trackingMode: .selectOne, target: nil, action: nil)
    private let modes = NSSegmentedControl(labels: [L10n.t("關節"),L10n.t("環繞鏡頭"),L10n.t("平移鏡頭"),L10n.t("光源")],
                                           trackingMode: .selectOne, target: nil, action: nil)
    private let people = NSPopUpButton(frame: .zero, pullsDown: false)
    private let add = NSButton(title: L10n.t("新增人偶"), target: nil, action: nil)
    private let remove = NSButton(title: L10n.t("移除人偶"), target: nil, action: nil)
    private let undoButton = NSButton(title: L10n.t("復原"), target: nil, action: nil)
    private let redoButton = NSButton(title: L10n.t("重做"), target: nil, action: nil)
    private let collapse = NSButton(title: L10n.t("收合工具"), target: nil, action: nil)
    private let accept = NSButton(title: L10n.t("套用"), target: nil, action: nil)
    private let cancel = NSButton(title: L10n.t("取消"), target: nil, action: nil)
    private let prompt = NSTextField(string: "")
    private let modify = NSButton(title: L10n.t("文字調整"), target: nil, action: nil)
    private let status = NSTextField(labelWithString: "")
    private let note = NSTextField(labelWithString: "")
    private let width: CGFloat = 276
    private var session: UnsafeMutableRawPointer { document.paletteSession }
    private var compact = false
    private var part = 0
    private var objectLayout = [Int]()
    private var objectState: [Int] {
        [read(851),read(852),read(856),read(857),read(755),read(723)]
    }
    private var increment = 5
    private var y: CGFloat = 0
    private var finished = false
    private var committed = false
    private var callbacks: [ObjectIdentifier: (NSControl) -> Void] = [:]
    private var refreshers: [() -> Void] = []

    static func show(_ host: Studio, editingCurrent:Bool = false) {
        guard !host.canvas.interacting else { NSSound.beep(); return }
        let doc = host.activeDrawing
        guard doc.info(700) == 0 else { NSSound.beep(); return }
        var edit = editingCurrent
        if !edit && doc.info(701) != 0 {
            let panel = NSAlert()
            panel.messageText = L10n.t("人偶編輯器")
            panel.addButton(withTitle: L10n.t("編輯目前場景"))
            panel.addButton(withTitle: L10n.t("新增參考層"))
            panel.addButton(withTitle: L10n.t("取消"))
            switch panel.runModal() {
            case .alertFirstButtonReturn: edit = true
            case .alertSecondButtonReturn: break
            default: return
            }
        }
        guard doc === host.activeDrawing,
              iw_action(doc.paletteSession,edit ? 701 : 700,0) else {
            host.canvas.report(L10n.t("無法開啟人偶編輯器，請檢查目前圖層與畫布尺寸"))
            return
        }
        let editor = FigureEditor(doc, screen: host.editorWindow.screen)
        editor.present()
        if editor.committed { host.refreshWorkspace() }
        else { host.editorWindow.makeFirstResponder(host.canvas) }
    }

    private init(_ doc: Drawing, screen: NSScreen?) {
        document = doc
        let area = screen?.visibleFrame ?? NSRect(x:0,y:0,width:1152,height:840)
        let frame = NSRect(x:0,y:0,width:min(1200,max(790,area.width-44)),
                           height:min(896,max(465,area.height-76)))
        window = NSWindow(contentRect:frame,styleMask:[.titled,.closable,.resizable],
                          backing:.buffered,defer:false)
        super.init()
        window.title = "Irism  ·  " + L10n.t("人偶編輯器")
        window.isReleasedWhenClosed = false
        window.appearance = NSAppearance(named:.darkAqua)
        window.backgroundColor = Self.color(0x292b2e)
        window.contentMinSize = NSSize(width:790,height:465)
        window.delegate = self
        window.setFrameOrigin(NSPoint(x:area.midX-window.frame.width/2,y:area.midY-window.frame.height/2))
        window.contentView = desk
        preview.editor = self
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.drawsBackground = false
        scroll.documentView = inspector
        inspector.fill = Self.color(0x323437)
        for control: NSControl in [tabs,modes,people,add,remove,undoButton,redoButton,collapse,accept,
                                    cancel,prompt,modify] {
            control.target = self
            control.action = #selector(handle(_:))
            if let b = control as? NSButton { b.bezelStyle = .rounded }
            control.font = .systemFont(ofSize:12)
            desk.addSubview(control)
        }
        for label in [status,note] {
            label.lineBreakMode = .byTruncatingTail
            label.font = .monospacedDigitSystemFont(ofSize:11,weight:.regular)
            desk.addSubview(label)
        }
        note.textColor = Self.color(0x8cdedc)
        status.textColor = Self.color(0xc5cbd3)
        tabs.selectedSegment = 0
        modes.selectedSegment = read(709)
        cancel.keyEquivalent = "\u{1b}"
        accept.keyEquivalent = "\r"
        undoButton.keyEquivalent = "z"
        undoButton.keyEquivalentModifierMask = [.command]
        redoButton.keyEquivalent = "z"
        redoButton.keyEquivalentModifierMask = [.command,.shift]
        prompt.placeholderString = L10n.t("舉起雙手、只改成逆光…")
        prompt.bezelStyle = .roundedBezel
        desk.addSubview(preview)
        desk.addSubview(scroll)
        desk.arrange = { [weak self] in self?.arrange() }
        arrange()
        rebuild()
    }

    /// Hidden-window probe for Tests/WindowSmoke. No menu events or desktop capture.
    static func smoke(_ host: Studio) -> Bool {
        guard let doc = Drawing.blank(720,620,1), iw_action(doc.paletteSession,700,0) else { return false }
        let ui = FigureEditor(doc,screen:host.editorWindow.screen)
        defer {
            if doc.info(700) != 0 { _ = iw_action(doc.paletteSession,703,0) }
            ui.window.delegate = nil
            ui.window.close()
        }
        ui.window.setContentSize(NSSize(width:1140,height:840))
        ui.desk.layoutSubtreeIfNeeded()
        ui.arrange()
        guard ui.motions.smoke(doc) else {return false}
        ui.update()
        for tab in 0..<ui.tabs.segmentCount {
            ui.tabs.selectedSegment = tab
            ui.handle(ui.tabs)
            guard !ui.callbacks.isEmpty, ui.inspector.bounds.height > 0 else { return false }
        }
        func cache() -> NSBitmapImageRep? {
            let view = ui.desk
            view.layoutSubtreeIfNeeded()
            guard let rep = view.bitmapImageRepForCachingDisplay(in:view.bounds) else { return nil }
            view.cacheDisplay(in:view.bounds,to:rep)
            return rep
        }
        ui.modes.selectedSegment = 1
        ui.handle(ui.modes)
        let frame = ui.preview.bounds
        guard frame.width > 100, frame.height > 100, cache() != nil else { return false }
        let start = ui.read(710)
        func event(_ kind: NSEvent.EventType, _ dx: CGFloat) -> NSEvent? {
            let point = ui.preview.convert(NSPoint(x:frame.midX+dx,y:frame.midY),to:nil)
            return NSEvent.mouseEvent(with:kind,location:point,modifierFlags:[],timestamp:0,
                                      windowNumber:ui.window.windowNumber,context:nil,
                                      eventNumber:0,clickCount:1,pressure:1)
        }
        guard let down = event(.leftMouseDown,0), let drag = event(.leftMouseDragged,64),
              let up = event(.leftMouseUp,64) else { return false }
        ui.preview.mouseDown(with:down)
        ui.preview.mouseDragged(with:drag)
        ui.preview.mouseUp(with:up)
        guard !ui.preview.tracking, ui.read(710) != start, ui.undoButton.isEnabled else { return false }
        ui.handle(ui.undoButton)
        guard ui.read(710) == start, ui.redoButton.isEnabled else { return false }
        ui.handle(ui.redoButton)
        guard ui.read(710) != start else { return false }
        ui.tabs.selectedSegment = 0
        ui.handle(ui.tabs)
        guard ui.apply(735,3), ui.read(735) == 3, let image = cache() else { return false }
        if let path = ProcessInfo.processInfo.environment["IRISM_FIGURE_UI"] {
            guard let data = image.representation(using:.png,properties:[:]) else { return false }
            do { try data.write(to:URL(fileURLWithPath:path),options:.atomic) }
            catch { return false }
        }
        return iw_action(doc.paletteSession,703,0) && doc.info(700) == 0 && doc.layers == 1 && !doc.canUndo
    }

    private func present() {
        window.makeKeyAndOrderFront(nil)
        window.makeFirstResponder(preview)
        NSApp.runModal(for: window)
        if !finished {
            preview.cancelDrag()
            _ = iw_action(session,703,0)
        }
        window.orderOut(nil)
        window.delegate = nil
        window.close()
    }

    private func finish(_ save: Bool) {
        guard !finished else { return }
        preview.cancelDrag()
        if save {
            guard iw_action(session,702,0) else {
                note.stringValue = L10n.t("無法套用，請檢查圖層鎖定或畫布尺寸")
                return
            }
            committed = true
        } else { _ = iw_action(session,703,0) }
        finished = true
        NSApp.stopModal()
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool { finish(false); return false }
    func windowDidResignKey(_ notification: Notification) { preview.cancelDrag() }
    func windowDidEndLiveResize(_ notification: Notification) { preview.invalidate(false) }

    private func arrange() {
        let w = desk.bounds.width, h = desk.bounds.height
        let x = compact ? w - 8 : w - width - 30
        tabs.frame = NSRect(x:8,y:6,width:w-128,height:28)
        collapse.frame = NSRect(x:w-116,y:6,width:108,height:28)
        people.frame = NSRect(x:8,y:38,width:128,height:28)
        add.frame = NSRect(x:136,y:38,width:92,height:28)
        remove.frame = NSRect(x:228,y:38,width:92,height:28)
        modes.frame = NSRect(x:336,y:38,width:w-344,height:28)
        preview.frame = NSRect(x:8,y:72,width:x-8,height:h-153)
        scroll.isHidden = compact
        if !compact {
            scroll.frame = NSRect(x:x+6,y:72,width:w-x-14,height:h-153)
            resizeInspector()
        }
        status.frame = NSRect(x:11,y:h-76,width:246,height:16)
        undoButton.frame = NSRect(x:6,y:h-46,width:72,height:30)
        redoButton.frame = NSRect(x:78,y:h-46,width:72,height:30)
        prompt.frame = NSRect(x:160,y:h-44,width:w-454,height:26)
        modify.frame = NSRect(x:w-292,y:h-46,width:102,height:30)
        cancel.frame = NSRect(x:w-180,y:h-46,width:82,height:30)
        accept.frame = NSRect(x:w-98,y:h-46,width:90,height:30)
        note.frame = NSRect(x:266,y:h-76,width:w-276,height:16)
    }

    private static func color(_ value: Int) -> NSColor {
        NSColor(srgbRed:CGFloat((value>>16)&255)/255, green:CGFloat((value>>8)&255)/255,
                blue:CGFloat(value&255)/255,alpha:1)
    }

    private func read(_ op: UInt32) -> Int { Int(Int32(bitPattern:iw_info(session,op))) }

    @discardableResult private func apply(_ op: UInt32, _ n: Int = 0, moving: Bool = false) -> Bool {
        guard !finished, !preview.tracking, let value = Int32(exactly:n) else { return false }
        let ok = iw_action(session,op,value)
        update(moving)
        if !ok { note.stringValue = L10n.t("未套用，請檢查鎖定或動作範圍") }
        return ok
    }

    @objc private func handle(_ sender: NSControl) {
        guard !finished else { return }
        if sender === cancel {
            if preview.tracking { preview.cancelDrag() } else { finish(false) }
            return
        }
        if sender === accept { finish(true); return }
        guard !preview.tracking else { return }
        if sender === tabs {
            compact = false
            collapse.title = L10n.t("收合工具")
            arrange()
            if (0..<6).contains(tabs.selectedSegment) {
                apply(709,[0,0,0,0,1,3][tabs.selectedSegment])
            } else if tabs.selectedSegment == 8 { _ = iw_action(session,709,1) }
            rebuild()
        } else if sender === modes { apply(709,modes.selectedSegment) }
        else if sender === collapse {
            compact.toggle()
            collapse.title = compact ? L10n.t("展開工具") : L10n.t("收合工具")
            arrange()
        } else if sender === people { apply(706,people.indexOfSelectedItem) }
        else if sender === add { apply(707) }
        else if sender === remove { apply(708) }
        else if sender === undoButton { apply(704) }
        else if sender === redoButton { apply(705) }
        else if sender === prompt || sender === modify {
            let phrase = prompt.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
            guard !phrase.isEmpty, !phrase.utf8.contains(0),
                  phrase.withCString({iw_command(session,727,0,$0)}) else {
                note.stringValue = L10n.t("未辨識指令，請一次調整一項")
                return
            }
            prompt.stringValue = ""
            window.makeFirstResponder(preview)
            update()
        } else { callbacks[ObjectIdentifier(sender)]?(sender) }
    }

    private func update(_ moving: Bool = false) {
        if !moving, tabs.selectedSegment == 8, objectLayout != objectState {
            rebuild()
            return
        }
        if !moving, tabs.selectedSegment == 2 {
            let joint = read(730)
            if let i = FigureCatalog.limbJoints.firstIndex(where: { joint == $0 || joint == $0+1 }),
               i != part {
                part = i
                rebuild()
                return
            }
        }
        let count = read(707), active = read(706)
        if people.numberOfItems != count {
            people.removeAllItems()
            for i in 0..<max(0,count) { people.addItem(withTitle:L10n.t("人偶") + "  \(i+1) / \(count)") }
        }
        if active >= 0 && active < count { people.selectItem(at:active) }
        remove.isEnabled = count > 1 || (count == 1 && read(852) > 0)
        modes.selectedSegment = read(709)
        undoButton.isEnabled = read(704) != 0
        redoButton.isEnabled = read(705) != 0
        status.stringValue = String(format:"%d°  /  %d°   ·   %.2f m   ·   FOV %d°",
                                    read(710),read(711),Double(read(712))/100,read(713))
        note.stringValue = read(709) == 0 && read(753) != 0 ? L10n.t("目前關節已鎖定") : ""
        for update in refreshers { update() }
        preview.invalidate(moving)
    }

    // All inspector bindings read from the draft, including changes made by
    // dragging, switching figures, a text command, undo, or a camera gesture.
    private func bind(_ widget: NSControl, _ frame: NSRect,
                      _ body: @escaping (NSControl) -> Void) {
        widget.frame = frame
        widget.target = self
        widget.action = #selector(handle(_:))
        widget.font = .systemFont(ofSize:12)
        callbacks[ObjectIdentifier(widget)] = body
        inspector.addSubview(widget)
    }

    @discardableResult private func label(_ title: String, _ x: CGFloat, _ length: CGFloat,
                                          _ offset: CGFloat = 4) -> NSTextField {
        let field = NSTextField(labelWithString:title)
        field.frame = NSRect(x:x,y:y+offset,width:length,height:18)
        field.font = .systemFont(ofSize:12)
        field.lineBreakMode = .byTruncatingTail
        field.textColor = Self.color(0xe0e5eb)
        field.toolTip = title
        inspector.addSubview(field)
        return field
    }

    private func group(_ title: String) {
        if y > 0 {
            y += 6
            let rule = NSBox(frame:NSRect(x:12,y:y,width:width-24,height:1))
            rule.boxType = .separator
            inspector.addSubview(rule)
            y += 3
        }
        y += 6
        let titleView = label(title,12,width-24)
        titleView.font = .systemFont(ofSize:12,weight:.semibold)
        titleView.textColor = Self.color(0x8cdedc)
        y += 26
    }

    private func actionButton(_ title: String, _ op: UInt32, _ arg: Int = 0) {
        let button = NSButton(title:title,target:nil,action:nil)
        button.bezelStyle = .rounded
        bind(button,NSRect(x:8,y:y,width:width-16,height:28)) { [unowned self] _ in
            self.apply(op,arg)
        }
        y += 30
    }

    private func toggle(_ title: String, _ op: UInt32) {
        let button = NSButton(checkboxWithTitle:title,target:nil,action:nil)
        bind(button,NSRect(x:12,y:y,width:width-24,height:24)) { [unowned self] item in
            self.apply(op,(item as? NSButton)?.state == .on ? 1 : 0)
        }
        refreshers.append { [unowned self] in button.state = self.read(op) != 0 ? .on : .off }
        y += 26
    }

    private func picker(_ title: String, _ op: UInt32, _ choices: [String]) {
        let menu = NSPopUpButton(frame:.zero,pullsDown:false)
        // AppKit removes earlier items with duplicate titles. Provide an
        // explicit item for each value so translated labels cannot shift IDs.
        for title in choices { menu.menu?.addItem(withTitle:title,action:nil,keyEquivalent:"") }
        label(title,12,94,6)
        bind(menu,NSRect(x:106,y:y,width:width-114,height:28)) { [unowned self] item in
            if let i = (item as? NSPopUpButton)?.indexOfSelectedItem, i >= 0 { self.apply(op,i) }
        }
        refreshers.append { [unowned self] in
            let n = self.read(op)
            if choices.indices.contains(n) { menu.selectItem(at:n) }
            else { menu.select(nil) }
        }
        y += 32
    }

    private func slider(_ title: String, _ op: UInt32, unit: String = "", scale: Int = 1,
                        available: @escaping (FigureEditor) -> Bool = { _ in true }) {
        guard let range = FigureCatalog.range(op) else { return }
        slider(title,op,range,unit:unit,scale:scale,available:available)
    }

    private func slider(_ title: String, _ op: UInt32, _ range: ClosedRange<Int>,
                        unit: String = "", scale: Int = 1, available: @escaping (FigureEditor) -> Bool = { _ in true }) {
        let caption = label(title,12,162,2)
        let box = NSTextField(string:"")
        box.alignment = .right
        box.toolTip = "\(Double(range.lowerBound)/Double(scale)) … \(Double(range.upperBound)/Double(scale))"
        bind(box,NSRect(x:178,y:y,width:60,height:21)) { [unowned self] field in
            let raw = field.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
                .replacingOccurrences(of:",",with:".")
            self.window.makeFirstResponder(self.preview)
            if let v = Double(raw), v.isFinite,
               let n = Int(exactly:(v * Double(scale)).rounded()), range.contains(n) {
                self.apply(op,n)
            } else {
                NSSound.beep()
                self.update()
            }
        }
        box.font = .monospacedDigitSystemFont(ofSize:11,weight:.regular)
        label(unit,242,32,2).textColor = Self.color(0xb3b9c0)
        let bar = AxisSlider(frame:.zero)
        bar.minValue = Double(range.lowerBound)
        bar.maxValue = Double(range.upperBound)
        bar.isContinuous = true
        bar.controlSize = .small
        bar.released = { [weak self] in self?.preview.invalidate(false) }
        bind(bar,NSRect(x:11,y:y+22,width:width-22,height:18)) { [unowned self] item in
            let amount = Int(item.doubleValue.rounded())
            if self.read(op) != amount { self.apply(op,amount,moving:bar.sliding) }
        }
        refreshers.append { [unowned self] in
            let n = self.read(op)
            if bar.integerValue != n { bar.integerValue = n }
            if box.currentEditor() == nil {
                box.stringValue = scale == 1 ? String(n) : String(format:"%.2f",Double(n)/Double(scale))
            }
            let enabled = available(self)
            bar.isEnabled = enabled
            box.isEnabled = enabled
            caption.alphaValue = enabled ? 1 : 0.5
        }
        y += 46
    }

    private func stepSize() {
        let values = [1,5,10,25]
        let widget = NSSegmentedControl(labels:values.map { String($0) },
                                        trackingMode:.selectOne,target:nil,action:nil)
        widget.selectedSegment = values.firstIndex(of:increment) ?? 1
        label(L10n.t("步距"),12,76,6)
        bind(widget,NSRect(x:90,y:y,width:width-100,height:26)) { [unowned self] item in
            if let i = (item as? NSSegmentedControl)?.selectedSegment, values.indices.contains(i) {
                self.increment = values[i]
            }
        }
        y += 33
    }

    private func nudge(_ title: String, _ op: UInt32, _ unit: String) {
        label(title,12,66,6)
        let value = label("",78,88,6)
        value.alignment = .right
        value.font = .monospacedDigitSystemFont(ofSize:12,weight:.regular)
        refreshers.append { [unowned self] in value.stringValue = "\(self.read(op)) " + unit }
        for sign in [-1,1] {
            let b = NSButton(title:sign < 0 ? "−" : "+",target:nil,action:nil)
            b.bezelStyle = .rounded
            b.setPeriodicDelay(0.35,interval:0.09)
            b.isContinuous = true
            bind(b,NSRect(x:sign < 0 ? 172 : 220,y:y,width:47,height:28)) { [unowned self] _ in
                self.apply(op,sign * self.increment)
            }
        }
        y += 30
    }

    private func resizeInspector() {
        inspector.setFrameSize(NSSize(width:width,height:max(y+12,scroll.contentSize.height)))
    }

    private func rebuild() {
        callbacks.removeAll()
        refreshers.removeAll()
        for item in inspector.subviews { item.removeFromSuperview() }
        y = 0
        switch tabs.selectedSegment {
        case 1: bodyControls()
        case 2: limbControls()
        case 3: faceControls()
        case 4: cameraControls()
        case 5: lightingControls()
        case 6: displayControls()
        case 7: clothesControls()
        case 8: objectControls()
        default: poseControls()
        }
        resizeInspector()
        inspector.scroll(.zero)
        update()
    }

    private func objectControls() {
        objectLayout = objectState
        let count = read(852)
        let names = [L10n.t("立方體"),L10n.t("球體"),L10n.t("圓柱"),L10n.t("平面"),L10n.t("牆"),
                     L10n.t("長椅"),L10n.t("椅子"),L10n.t("桌子"),L10n.t("候車亭"),L10n.t("窗戶"),
                     L10n.t("階梯"),L10n.t("平台"),L10n.t("雨傘"),L10n.t("書本"),L10n.t("杯子")]
        func loadButton(_ replace: Bool) {
            let button = NSButton(title:replace ? L10n.t("替換模型") : L10n.t("匯入模型"),target:nil,action:nil)
            button.bezelStyle = .rounded
            bind(button,NSRect(x:8,y:y,width:width-16,height:28)) { [unowned self] _ in
                if MacFiles.importModel(session:self.session,replace:replace) { self.rebuild() }
            }
            y += 30
        }
        group("OBJ / GLB   ·   8 MiB")
        toggle(L10n.t("鎖定物件"),755)
        guard read(755) == 0 else { return }
        loadButton(false)
        picker(L10n.t("新增物件"),853,names)
        guard count > 0 else { return }
        if read(723) != 0 { toggle(L10n.t("僅人偶"),723) }
        let kind = read(856)
        group(read(857) != 0 ? L10n.t("已匯入") : names.indices.contains(kind) ? names[kind] : L10n.t("物件"))
        picker(L10n.t("選擇物件"),851,(1...count).map { L10n.t("物件") + " \($0)" })
        loadButton(true)
        if read(857) != 0 { actionButton(L10n.t("移除模型"),855) }
        actionButton(L10n.t("移除物件"),854)
        group(L10n.t("位置"))
        slider("X",860,-4000...4000,unit:"m",scale:100)
        slider("Y",861,-4000...4000,unit:"m",scale:100)
        slider("Z",862,-4000...4000,unit:"m",scale:100)
        group(L10n.t("旋轉"))
        slider(L10n.t("水平角"),863,-180...180,unit:"°")
        slider(L10n.t("俯仰"),864,-180...180,unit:"°")
        slider(L10n.t("傾斜"),865,-180...180,unit:"°")
        group(L10n.t("縮放"))
        slider(L10n.t("等比縮放"),869,2...1600,unit:"%")
        slider("X",866,2...1600,unit:"%")
        slider("Y",867,2...1600,unit:"%")
        slider("Z",868,2...1600,unit:"%")
        group(L10n.t("物件顏色"))
        slider("R",872,0...255)
        slider("G",873,0...255)
        slider("B",874,0...255)
    }

    private func poseControls() {
        group(L10n.t("動作庫"))
        motions.frame=NSRect(x:4,y:y,width:width-8,height:94)
        motions.choose={ [weak self] index in
            guard let self,!self.finished,!self.preview.tracking else {return}
            let ok=iw_command(self.session,728,Int32(index),nil)
            self.update()
            if !ok {self.note.stringValue=L10n.t("未套用，請檢查鎖定或動作範圍")}
        }
        inspector.addSubview(motions)
        motions.arrange()
        y+=98
        group(L10n.t("姿勢預設"))
        picker(L10n.t("全身"),734,FigureCatalog.choices(734))
        picker(L10n.t("手臂"),735,FigureCatalog.choices(735))
        picker(L10n.t("V 字手勢"),748,FigureCatalog.choices(748))
        slider(L10n.t("轉身"),747,unit:"°")
        slider(L10n.t("轉頭"),739,unit:"°")
        group(L10n.t("關節微調"))
        toggle(L10n.t("顯示關節點"),726)
        picker(L10n.t("關節"),730,FigureCatalog.choices(730))
        stepSize()
        nudge("X",731,"mm")
        nudge("Y",732,"mm")
        nudge("Z",733,"mm")
        group(L10n.t("鎖定"))
        toggle(L10n.t("鎖定姿勢"),754)
        actionButton(L10n.t("解除手腳鎖定"),752)
    }

    private func bodyControls() {
        group(L10n.t("人偶"))
        picker(L10n.t("身體"),736,FigureCatalog.choices(736))
        picker(L10n.t("風格"),737,FigureCatalog.choices(737))
        slider(L10n.t("整體大小"),746,unit:"%")
        slider(L10n.t("轉身"),747,unit:"°")
        group(L10n.t("身材比例"))
        slider(L10n.t("頭身"),740,scale:100)
        slider(L10n.t("肩寬"),741,unit:"%")
        slider(L10n.t("臀寬"),742,unit:"%")
        slider(L10n.t("腿長"),743,unit:"%")
        slider(L10n.t("體格"),744,unit:"%")
        slider(L10n.t("胸部"),745,unit:"%",available:{ $0.read(736) == 1 })
    }

    private func limbControls() {
        let limbs = [L10n.t("右手"),L10n.t("左手"),L10n.t("右腳"),L10n.t("左腳")]
        group(L10n.t("手腳微調"))
        let choice = NSSegmentedControl(labels:limbs,trackingMode:.selectOne,target:nil,action:nil)
        choice.selectedSegment = part
        bind(choice,NSRect(x:8,y:y,width:width-16,height:26)) { [unowned self] item in
            guard let i = (item as? NSSegmentedControl)?.selectedSegment, limbs.indices.contains(i) else { return }
            self.part = i
            if FigureCatalog.limbJoints.indices.contains(i) { self.apply(730,FigureCatalog.limbJoints[i]) }
            self.rebuild()
        }
        y += 30
        actionButton(L10n.t("只保留此部位可動"),751,part)
        actionButton(L10n.t("解除手腳鎖定"),752)
        let base = UInt32(760 + part * 6)
        group(limbs[part])
        stepSize()
        nudge("X",base,"mm")
        nudge("Y",base+1,"mm")
        nudge("Z",base+2,"mm")
        nudge(L10n.t("俯仰"),base+3,"°")
        nudge(L10n.t("偏航"),base+4,"°")
        nudge(L10n.t("翻轉"),base+5,"°")
        group(L10n.t("手勢"))
        picker(L10n.t("V 字手勢"),748,FigureCatalog.choices(748))
        picker(L10n.t("握持"),749,FigureCatalog.choices(749))
        group(L10n.t("鎖定手腳"))
        for (i,name) in limbs.enumerated() {
            let button = NSButton(checkboxWithTitle:name,target:nil,action:nil)
            bind(button,NSRect(x:12,y:y,width:width-24,height:24)) { [unowned self] _ in
                self.apply(750,i)
            }
            refreshers.append { [unowned self] in
                button.state = self.read(750) & (1 << i) == 0 ? .off : .on
            }
            y += 25
        }
    }

    private func faceControls() {
        group(L10n.t("臉型"))
        toggle(L10n.t("簡化五官"),738)
        actionButton(L10n.t("重設臉型"),816)
        slider(L10n.t("轉頭"),739,unit:"°")
        let names = [L10n.t("臉寬"),L10n.t("臉長"),L10n.t("臉頰"),L10n.t("下顎"),L10n.t("下巴"),L10n.t("眼睛高度"),L10n.t("眼距"),L10n.t("眼寬"),L10n.t("眼睛開合"),L10n.t("眼角傾斜"),
                     L10n.t("鼻樑高度"),L10n.t("鼻寬"),L10n.t("嘴寬"),L10n.t("嘴巴位置"),L10n.t("鼻子位置"),L10n.t("眉毛")]
        for (i,name) in names.enumerated() {
            if i == 5 { group(L10n.t("眼睛")) }
            if i == 10 { group(L10n.t("鼻、嘴與眉毛")) }
            slider(name,UInt32(800+i),unit:"%")
        }
    }

    private func clothesControls() {
        group(L10n.t("衣著"))
        picker(L10n.t("上裝"),820,FigureCatalog.choices(820))
        picker(L10n.t("下裝"),821,FigureCatalog.choices(821))
        slider(L10n.t("鬆量"),822,unit:"%")
        slider(L10n.t("長度"),823,unit:"%")
        slider(L10n.t("硬挺"),824,unit:"%")
        slider(L10n.t("厚度"),825,unit:"%")
        slider(L10n.t("風力"),826,unit:"%")
        let values = FigureCatalog.pleats
        guard !values.isEmpty else { return }
        let pleats = NSPopUpButton(frame:.zero,pullsDown:false)
        pleats.addItems(withTitles:values.map { String($0) })
        label(L10n.t("褶數"),12,94,6)
        bind(pleats,NSRect(x:106,y:y,width:width-114,height:28)) { [unowned self] item in
            if let index = (item as? NSPopUpButton)?.indexOfSelectedItem, values.indices.contains(index) {
                self.apply(827,values[index])
            }
        }
        refreshers.append { [unowned self] in pleats.selectItem(at:values.firstIndex(of:self.read(827)) ?? 0) }
        y += 32
        actionButton(L10n.t("重設衣著"),828)
        group(L10n.t("版型"))
        let names = [L10n.t("領口"),L10n.t("肩部"),L10n.t("袖長"),L10n.t("袖寬"),L10n.t("袖口"),L10n.t("腰部"),L10n.t("衣長"),L10n.t("下擺"),L10n.t("下裝長度"),L10n.t("裙襬"),L10n.t("褲寬")]
        for (i,name) in names.enumerated() { slider(name,UInt32(830+i),unit:"%") }
    }

    private func cameraControls() {
        group(L10n.t("觀察鏡頭"))
        toggle(L10n.t("鎖定鏡頭"),724)
        let free: (FigureEditor) -> Bool = { $0.read(724) == 0 }
        slider(L10n.t("水平旋轉"),710,unit:"°",available:free)
        slider(L10n.t("俯仰"),711,unit:"°",available:free)
        slider(L10n.t("距離"),712,unit:"m",scale:100,available:free)
        slider(L10n.t("視角"),713,unit:"°",available:free)
        slider(L10n.t("翻轉"),714,unit:"°",available:free)
        actionButton(L10n.t("重設鏡頭"),715)
        group(L10n.t("輔助顯示"))
        toggle(L10n.t("格線"),720)
        toggle(L10n.t("結構線"),721)
        toggle(L10n.t("顯示關節點"),726)
    }

    private func lightingControls() {
        group(L10n.t("光源"))
        toggle(L10n.t("鎖定光源"),725)
        picker(L10n.t("環境"),719,FigureCatalog.choices(719))
        let free: (FigureEditor) -> Bool = { $0.read(725) == 0 }
        slider(L10n.t("光源強度"),716,unit:"%",available:free)
        slider(L10n.t("環境光"),717,unit:"%",available:free)
        slider(L10n.t("冷暖"),718,unit:"%",available:free)
        group(L10n.t("明暗觀察"))
        toggle(L10n.t("灰階"),722)
        toggle(L10n.t("僅顯示人偶"),723)
        toggle(L10n.t("顯示關節點"),726)
    }

    private func displayControls() {
        group(L10n.t("輔助顯示"))
        toggle(L10n.t("格線"),720)
        toggle(L10n.t("結構線"),721)
        toggle(L10n.t("灰階"),722)
        toggle(L10n.t("僅顯示人偶"),723)
        toggle(L10n.t("顯示關節點"),726)
        group(L10n.t("鎖定"))
        toggle(L10n.t("鎖定姿勢"),754)
        toggle(L10n.t("鎖定物件"),755)
        toggle(L10n.t("鎖定鏡頭"),724)
        toggle(L10n.t("鎖定光源"),725)
        actionButton(L10n.t("解除手腳鎖定"),752)
    }

    @MainActor private final class Surface: NSView {
        var arrange: (() -> Void)?
        var fill = FigureEditor.color(0x292b2e)
        override var isOpaque: Bool { true }
        override var isFlipped: Bool { true }
        override func layout() { super.layout(); arrange?() }
        override func draw(_ dirtyRect: NSRect) {
            fill.setFill()
            NSBezierPath(rect:bounds).fill()
        }
    }

    @MainActor private final class AxisSlider: NSSlider {
        var released: (() -> Void)?
        var sliding = false
        override func mouseDown(with event: NSEvent) {
            sliding = true
            super.mouseDown(with:event)
            sliding = false
            released?()
        }
    }

    @MainActor private final class Viewport: NSView {
        weak var editor: FigureEditor?
        private(set) var tracking = false
        private var fast = false
        private var image: CGImage?
        private var area: NSRect = .zero
        private var renderedSize: NSSize = .zero
        private var wheel = 0.0
        override var isOpaque: Bool { true }
        override var acceptsFirstResponder: Bool { true }

        func invalidate(_ moving: Bool) {
            fast = moving
            image = nil
            needsDisplay = true
        }

        override func setFrameSize(_ newSize: NSSize) {
            super.setFrameSize(newSize)
            if renderedSize != newSize { invalidate(inLiveResize) }
        }

        private func render(_ doc: Drawing) -> CGImage? {
            // CPU rendering is expensive at full Retina resolution. Use the
            // Rust preview limit when still and a smaller target while tracking.
            let cap: CGFloat = fast || inLiveResize ? 384 : 768
            let long = max(bounds.width,bounds.height)
            guard long > 0 else { return nil }
            let scale = min(window?.backingScaleFactor ?? 1,cap/long)
            let w = max(96,min(Int(cap),Int((bounds.width*scale).rounded())))
            let h = max(96,min(Int(cap),Int((bounds.height*scale).rounded())))
            let fit = min(bounds.width/CGFloat(w),bounds.height/CGFloat(h))
            area = NSRect(x:(bounds.width-CGFloat(w)*fit)/2,y:(bounds.height-CGFloat(h)*fit)/2,
                          width:CGFloat(w)*fit,height:CGFloat(h)*fit)
            var data = Data(count:4*w*h)
            let ok = data.withUnsafeMutableBytes { (bytes: UnsafeMutableRawBufferPointer) in
                iw_figure_preview(doc.paletteSession,bytes.bindMemory(to:UInt8.self).baseAddress,
                                  .init(bytes.count),UInt32(w),UInt32(h))
            }
            guard ok, let provider = CGDataProvider(data:data as CFData),
                  let space = CGColorSpace(name:CGColorSpace.sRGB) else { return nil }
            return CGImage(width:w,height:h,bitsPerComponent:8,bitsPerPixel:32,bytesPerRow:w*4,
                           space:space,bitmapInfo:CGBitmapInfo(rawValue:CGImageAlphaInfo.noneSkipLast.rawValue),
                           provider:provider,decode:nil,shouldInterpolate:true,intent:.defaultIntent)
        }

        override func draw(_ dirtyRect: NSRect) {
            FigureEditor.color(0x1f2125).setFill()
            NSBezierPath(rect:bounds).fill()
            guard let editor = editor, !editor.finished else { return }
            if image == nil || renderedSize != bounds.size {
                image = render(editor.document)
                renderedSize = bounds.size
            }
            if let frame = image, let cg = NSGraphicsContext.current?.cgContext {
                cg.interpolationQuality = .medium
                cg.draw(frame,in:area)
            } else {
                editor.note.stringValue = L10n.t("無法顯示人偶預覽")
            }
        }

        private func send(_ event: NSEvent, _ phase: UInt32) -> Bool {
            guard let editor = editor, !editor.finished, area.width > 0, area.height > 0 else { return false }
            let p = convert(event.locationInWindow,from:nil)
            if phase == 0 && !area.contains(p) { return false }
            let x = min(1,max(0,(p.x-area.minX)/area.width))
            let y = min(1,max(0,(area.maxY-p.y)/area.height))
            return iw_figure_drag(editor.session,phase,Float(x),Float(y))
        }

        override func mouseDown(with event: NSEvent) {
            guard !tracking else { return }
            window?.makeFirstResponder(self)
            if image == nil { displayIfNeeded() }
            guard image != nil, send(event,0) else { return }
            tracking = true
            editor?.update(true)
        }

        override func mouseDragged(with event: NSEvent) {
            if tracking, send(event,1) { editor?.update(true) }
        }

        override func mouseUp(with event: NSEvent) {
            guard tracking else { return }
            guard send(event,2) else { cancelDrag(); return }
            tracking = false
            editor?.update()
        }

        func cancelDrag() {
            guard tracking, let editor = editor else { return }
            tracking = false
            _ = iw_figure_drag(editor.session,3,0,0)
            editor.update()
        }

        override func cancelOperation(_ sender: Any?) {
            if tracking { cancelDrag() } else { editor?.finish(false) }
        }

        override func scrollWheel(with event: NSEvent) {
            guard !tracking, let editor = editor, !editor.finished, editor.read(724) == 0 else { return }
            let factor = event.hasPreciseScrollingDeltas ? 0.003 : 0.075
            let distance = editor.read(712)
            wheel += -Double(event.scrollingDeltaY) * factor * Double(distance)
            guard wheel.isFinite else { wheel = 0; return }
            let step = Int(max(-4500,min(4500,wheel.rounded(.towardZero))))
            guard step != 0 else { return }
            wheel -= Double(step)
            let next = max(32,min(4500,distance + step))
            if distance != next {
                editor.apply(712,next,moving:true)
                NSObject.cancelPreviousPerformRequests(withTarget:self,selector:#selector(settle(_:)),object:nil)
                perform(#selector(settle(_:)),with:nil,afterDelay:0.14,inModes:[.common])
            }
        }
        @objc private func settle(_ sender: Any?) { if !tracking { invalidate(false) } }
    }
}

// Host for the common editor session. All document changes, including
// committing a draft and choosing a paintable layer, belong to Rust.
@MainActor
final class DraftPanel: NSObject {
    private weak var host: Studio?
    let header = NSView(), floating = NSView(), controls = NSView()
    let prompt = NSTextField(string:"")
    let quantity = NSPopUpButton(frame:.zero,pullsDown:false)
    private let motions=MotionShelf(frame:.zero)
    private let cleanupStrip = NSView()
    private let smart = NSButton()
    private let cleanupSize = NSSlider(value:8,minValue:1,maxValue:256,target:nil,action:nil)
    private let cleanupStrength = NSSlider(value:65,minValue:1,maxValue:100,target:nil,action:nil)
    private let sizeTitle = NSTextField(labelWithString:""), strengthTitle = NSTextField(labelWithString:"")
    var cleanupVisible:Bool {!cleanupStrip.isHidden}
    private let fold = NSButton()
    private var sources = [NSButton]()
    private let adjust = NSButton(), regenerate = NSButton()
    private let modes = NSSegmentedControl(labels:[L10n.t("關節"),L10n.t("環繞鏡頭"),L10n.t("平移鏡頭"),L10n.t("光源")],
                                            trackingMode:.selectOne,target:nil,action:nil)
    private let joint = NSPopUpButton(frame:.zero,pullsDown:false)
    private let subject = NSPopUpButton(frame:.zero,pullsDown:false)
    private let caption = NSTextField(labelWithString:"")
    private var nudgeLabels = [NSTextField]()
    private var nudgeButtons = [NSButton]()
    private var axisSteps = [Int]()
    private var grip = NSButton(), lock = NSButton()
    private let accept = NSButton(), cancel = NSButton(), more = NSButton()
    private var constraint: NSLayoutConstraint?
    private var visible = false
    private weak var owner: Drawing?
    private let accent = NSColor(srgbRed:0.55,green:0.88,blue:0.91,alpha:1)
    private func button(_ b:NSButton, _ label:String, _ action:Int, on parent:NSView) {
        b.title=label
        b.toolTip=label
        b.tag=action
        b.bezelStyle = .rounded
        b.font = .systemFont(ofSize:11,weight:.medium)
        b.target=self
        b.action = #selector(hit(_:))
        parent.addSubview(b)
    }
    func install(_ host:Studio, in body:NSView, after tabs:NSView, shelf:NSView) {
        self.host=host
        let canvas=host.canvas
        for v in [header,floating,controls] {
            v.translatesAutoresizingMaskIntoConstraints=false
            v.wantsLayer=true
            v.layer?.backgroundColor=NSColor(srgbRed:0.15,green:0.16,blue:0.18,alpha:0.98).cgColor
            v.layer?.cornerRadius=v===header ? 0:5
            v.isHidden=true
            body.addSubview(v)
        }
        let height=header.heightAnchor.constraint(equalToConstant:0)
        constraint=height
        NSLayoutConstraint.activate([
            height,header.leadingAnchor.constraint(equalTo:canvas.leadingAnchor),
            header.trailingAnchor.constraint(equalTo:canvas.trailingAnchor),
            header.topAnchor.constraint(equalTo:tabs.bottomAnchor),
            canvas.topAnchor.constraint(equalTo:header.bottomAnchor),
            floating.centerXAnchor.constraint(equalTo:canvas.centerXAnchor),
            floating.bottomAnchor.constraint(equalTo:canvas.bottomAnchor,constant:-6),
            floating.widthAnchor.constraint(lessThanOrEqualTo:canvas.widthAnchor,constant:-8),
            floating.widthAnchor.constraint(lessThanOrEqualToConstant:610),
            floating.heightAnchor.constraint(equalToConstant:62),
            controls.widthAnchor.constraint(equalTo:shelf.widthAnchor),
            controls.heightAnchor.constraint(equalToConstant:249),
            controls.bottomAnchor.constraint(equalTo:shelf.bottomAnchor),
            controls.leadingAnchor.constraint(equalTo:shelf.leadingAnchor)
        ])
        let grow=floating.widthAnchor.constraint(equalToConstant:610)
        grow.priority = .defaultHigh
        grow.isActive=true
        button(fold,"",0,on:header)
        prompt.font = .systemFont(ofSize:13)
        prompt.placeholderString=L10n.t("描述你想畫的畫面…")
        prompt.target=self;prompt.action = #selector(hit(_:));prompt.tag=30
        header.addSubview(prompt)
        button(adjust,L10n.t("調整目前人偶"),1,on:header)
        button(regenerate,L10n.t("重新生成"),2,on:header)
        regenerate.toolTip=L10n.t("重新生成")
        quantity.addItems(withTitles:[L10n.t("三張"),L10n.t("四張")])
        quantity.font = .systemFont(ofSize:11)
        header.addSubview(quantity)
        for (i,k) in [(3,"＋ 3D 人偶"),(5,"明暗小稿"),(6,"參考圖片")] {
            let b=NSButton()
            button(b,L10n.t(k),i,on:header)
            sources.append(b)
        }
        header.addSubview(motions)
        motions.choose={ [weak host] index in
            guard let host,!host.canvas.interacting else {return}
            if !host.canvas.editingRig && !host.openRig(host.activeDrawing.info(1662) != 0) {return}
            guard iw_command(host.activeDrawing.paletteSession,728,Int32(index),nil) else {
                host.canvas.report(L10n.t("未套用，請檢查鎖定或動作範圍"));return
            }
            host.canvas.redrawRig()
            host.editorWindow.makeFirstResponder(host.canvas)
        }
        header.addSubview(cleanupStrip)
        cleanupStrip.isHidden=true
        button(smart,L10n.t("返回畫筆"),50,on:cleanupStrip)
        for (slider,title,op,key) in [(cleanupSize,sizeTitle,379,"修線筆徑"),(cleanupStrength,strengthTitle,392,"局部強度")] {
            slider.target=self;slider.action = #selector(hit(_:));slider.tag=op
            slider.isContinuous=true
            slider.controlSize = .small
            slider.toolTip=L10n.t(key)
            slider.setAccessibilityLabel(L10n.t(key))
            title.font = .systemFont(ofSize:11,weight:.medium)
            title.lineBreakMode = .byTruncatingTail
            cleanupStrip.addSubview(slider);cleanupStrip.addSubview(title)
        }
        modes.target=self;modes.action = #selector(hit(_:));modes.tag=7
        modes.font = .systemFont(ofSize:11);floating.addSubview(modes)
        button(accept,L10n.t("回到畫筆"),8,on:floating)
        accept.contentTintColor=accent
        button(cancel,L10n.t("取消"),9,on:floating)
        button(more,L10n.t("進階編輯"),10,on:floating)
        subject.tag=11;joint.tag=12
        for menu in [subject,joint] {
            menu.target=self;menu.action = #selector(hit(_:));menu.font = .systemFont(ofSize:12)
            controls.addSubview(menu)
        }
        joint.addItems(withTitles:FigureCatalog.choices(730))
        caption.font = .systemFont(ofSize:12,weight:.semibold)
        caption.textColor=accent;controls.addSubview(caption)
        for i in 0..<4 {
            let label=NSTextField(labelWithString:"")
            label.font = .monospacedDigitSystemFont(ofSize:11,weight:.regular)
            label.lineBreakMode = .byTruncatingTail
            controls.addSubview(label)
            nudgeLabels.append(label)
            for j in 0..<2 {
                let b=NSButton()
                button(b,j==0 ? "−":"＋",40+i*2+j,on:controls)
                b.isContinuous=true
                nudgeButtons.append(b)
            }
        }
        button(lock,L10n.t("只保留此部位可動"),13,on:controls)
        button(grip,L10n.t("解除手腳鎖定"),14,on:controls)
        canvas.rigChanged = { [weak self, weak host] in self?.updateRig();host?.rigHistoryChanged() }
        canvas.cancelRig = { [weak host] in _ = host?.leaveRig(false) }
    }
    private func box(_ v:NSView,_ x:CGFloat,_ y:CGFloat,_ width:CGFloat,_ h:CGFloat=24){
        v.frame=NSRect(x:x,y:y,width:max(0,width),height:h)
    }
    func arrange() {
        let width=header.bounds.width
        if cleanupVisible {
            cleanupStrip.frame=header.bounds
            let mainWidth=min(158,width*0.32)
            let segment=min(236,max(0,(width-mainWidth-32)/2))
            box(smart,4,16,mainWidth)
            for (i,slider) in [cleanupSize,cleanupStrength].enumerated() {
                let x = mainWidth+10+CGFloat(i)*(segment+10)
                box(i==0 ? sizeTitle:strengthTitle,x+2,29,segment-4,17)
                box(slider,x,6,segment,20)
            }
            return
        }
        if !header.isHidden {
            box(motions,3,57,width-6,94)
            motions.arrange()
        }
        let compact=width<560
        let y:CGFloat=30
        box(fold,1,y,28)
        let a:CGFloat=compact ? 99:135
        let b:CGFloat=compact ? 89:113
        let n:CGFloat=compact ? 65:83
        box(regenerate,width-b-4,y,b)
        box(adjust,width-b-a-5,y,a)
        box(quantity,width-b-a-n-7,y,n)
        box(prompt,31,y+1,width-b-a-n-42,22)
        let cell=(width-8)/CGFloat(max(1,sources.count))
        for (i,v) in sources.enumerated(){box(v,4+CGFloat(i)*cell,2,cell)}
        let fw=floating.bounds.width
        // Reserve a complete row for camera modes so the localized action
        // buttons keep their full intrinsic title widths on narrow canvases.
        box(modes,5,33,fw-10)
        let close=max(88,ceil(cancel.intrinsicContentSize.width)+6)
        let next=max(106,ceil(accept.intrinsicContentSize.width)+6)
        let available=fw-close-next-14
        more.title=L10n.t("進階編輯")
        if available < more.intrinsicContentSize.width {more.title="…"}
        box(cancel,fw-close-4,4,close)
        box(accept,fw-close-next-6,4,next)
        box(more,4,4,min(available,max(105,ceil(more.intrinsicContentSize.width)+6)))
        let cw=controls.bounds.width
        box(subject,6,217,cw-12)
        box(joint,6,190,cw-12)
        box(caption,10,166,cw-20,18)
        for i in 0..<4 {
            let y=CGFloat(136-i*26)
            box(nudgeLabels[i],10,y+2,cw-83,20)
            box(nudgeButtons[i*2],cw-70,y,31)
            box(nudgeButtons[i*2+1],cw-38,y,31)
        }
        box(lock,6,30,cw-12)
        box(grip,6,4,cw-12)
    }
    func motionSmoke(_ doc:Drawing)->Bool {
        guard !header.isHidden,!motions.isHidden,motions.frame.height>0,motions.smoke(doc) else {return false}
        host?.canvas.redrawRig()
        return true
    }
    var hasCompositionControls:Bool {
        sources.count==3 && sources.allSatisfy{!$0.isHidden} && !prompt.isHidden &&
            !adjust.isHidden && !regenerate.isHidden && !quantity.isHidden
    }
    var cancelFits:Bool {
        !floating.isHidden && cancel.frame.width >= cancel.intrinsicContentSize.width &&
            cancel.frame.minX >= accept.frame.maxX && cancel.frame.maxX <= floating.bounds.width
    }
    func syncCleanup() {
        guard cleanupVisible,let host else {return}
        let d=host.activeDrawing
        smart.contentTintColor = host.canvas.tool == .smartCleanup ? accent:nil
        smart.toolTip=L10n.t("返回畫筆")
        cleanupSize.integerValue=d.info(379)
        cleanupStrength.integerValue=d.info(392)
        sizeTitle.stringValue=L10n.t("修線筆徑")+"  \(cleanupSize.integerValue) px"
        strengthTitle.stringValue=L10n.t("局部強度")+"  \(cleanupStrength.integerValue)%"
        sizeTitle.toolTip=sizeTitle.stringValue
        strengthTitle.toolTip=strengthTitle.stringValue
    }
    func update(_ show:Bool, shelfVisible:Bool,cleanup:Bool){
        guard let host else {return}
        let doc=host.activeDrawing
        if owner !== doc {
            owner=doc;prompt.stringValue=""
        }
        let rig=host.canvas.editingRig
        let cleaning=cleanup && !rig
        cleanupStrip.isHidden = !cleaning
        fold.isHidden=cleaning
        visible=show || rig || cleaning
        let h: CGFloat=visible ? (cleaning ? 56:154):0
        motions.isHidden=cleaning || !visible
        let needsLayout=constraint?.constant != h
        constraint?.constant=h
        header.isHidden = !visible
        floating.isHidden = !rig
        controls.isHidden = !rig || !shelfVisible
        fold.title="×"
        fold.toolTip=L10n.t("關閉")
        fold.isHidden=rig || cleaning
        for b in sources {b.isHidden=false;b.isEnabled = !rig}
        if let first=sources.first {
            first.contentTintColor=accent
            first.isEnabled=true
            first.title=L10n.t(rig ? "新增人偶":"＋ 3D 人偶")
            first.toolTip=first.title
        }
        for v in [adjust,quantity,prompt,regenerate] as [NSView] {v.isHidden=false}
        adjust.isEnabled=rig || doc.info(1661) != 0
        if cleaning {
            for v in header.subviews where v !== cleanupStrip {v.isHidden=true}
            syncCleanup()
        }
        if needsLayout {host.editorWindow.contentView?.layoutSubtreeIfNeeded()}
        arrange()
        if rig {updateRig()}
    }
    func updateRig() {
        guard let host,host.canvas.editingRig else {return}
        let d=host.activeDrawing
        let count=d.info(707)
        if subject.numberOfItems != count {
            subject.removeAllItems()
            for i in 0..<count {subject.addItem(withTitle:L10n.t("人偶")+"  \(i+1) / \(count)")}
        }
        if (0..<count).contains(d.info(706)) {subject.selectItem(at:d.info(706))}
        subject.isEnabled=count>1
        let index=d.info(730)
        if (0..<joint.numberOfItems).contains(index) {joint.selectItem(at:index)}
        let camera=d.info(709)
        modes.selectedSegment=camera
        let part=limb(index)
        var names=["X","Y","Z"]
        axisSteps=[5,5,5]
        var ops=[731,732,733]
        caption.stringValue=joint.title
        if camera==3 {
            caption.stringValue=L10n.t("光源")
            names=[L10n.t("光源強度"),L10n.t("環境光"),L10n.t("冷暖")]
            ops=[716,717,718]
        }else if camera>0 {
            caption.stringValue=L10n.t("鏡頭")
            names=[L10n.t("水平旋轉"),L10n.t("俯仰"),L10n.t("距離"),L10n.t("視角")]
            ops=[710,711,712,713];axisSteps=[5,5,8,2]
        }else if let p=part{
            names.append(L10n.t("俯仰"))
            ops=(0..<4).map{760+p*6+$0}
            axisSteps.append(5)
        }else if index==3{
            names=[L10n.t("轉頭"),L10n.t("臉寬"),L10n.t("臉長")]
            ops=[739,800,801]
        }
        axisOps=ops
        for i in 0..<4{
            nudgeLabels[i].isHidden=i>=ops.count
            for j in 0...1{nudgeButtons[i*2+j].isHidden=i>=ops.count}
            if i<ops.count {
                let val=Int(Int32(bitPattern:iw_info(d.paletteSession,UInt32(ops[i]))))
                nudgeLabels[i].stringValue=names[i]+"   \(val)"
            }
        }
        lock.isHidden=part==nil || camera != 0
        grip.isHidden=camera != 0
    }
    private var axisOps=[Int]()
    private func limb(_ index:Int) -> Int? {
        FigureCatalog.limbJoints.firstIndex(where: { index == $0 || index == $0+1 })
    }
    @objc private func hit(_ b:NSControl) {
        guard let host,!host.canvas.interacting else {return}
        let d=host.activeDrawing
        var op=0,arg=0
        switch b.tag {
        case 50:host.chooseWorkspaceTool(0);return
        case 379,392:host.setCleanupValue(UInt32(b.tag),b.integerValue);return
        case 0:host.closeComposition();return
        case 1:host.adjustFigure(prompt.stringValue);return
        case 2:MacTools.regenerate(host,phrase:prompt.stringValue,count:quantity.indexOfSelectedItem==1 ? 4:3);return
        case 3:
            if host.canvas.editingRig {op=707}
            else {host.openRig(false);return}
        case 5:MacTools.values(host);return
        case 6:host.openReference();return
        case 7:op=709;arg=modes.selectedSegment
        case 8:host.leaveRig(true);return
        case 9:host.leaveRig(false);return
        case 10:host.advancedFigure();return
        case 11:op=706;arg=subject.indexOfSelectedItem
        case 12:op=730;arg=joint.indexOfSelectedItem;_ = iw_action(d.paletteSession,709,0)
        case 13:guard let part=limb(d.info(730)) else {return};op=751;arg=part
        case 14:op=752
        case 30:
            if host.canvas.editingRig {host.adjustFigure(prompt.stringValue)}
            else if !adjust.isEnabled {MacTools.regenerate(host,phrase:prompt.stringValue,count:quantity.indexOfSelectedItem==1 ? 4:3)}
            else {host.editorWindow.makeFirstResponder(adjust)}
            return
        case 40...47:
            let i=(b.tag-40)/2
            guard axisOps.indices.contains(i),axisSteps.indices.contains(i) else {return}
            op=axisOps[i]
            arg=(b.tag%2==0 ? -1:1)*axisSteps[i]
            if !(731...733).contains(op) && !(760...783).contains(op) {
                arg+=Int(Int32(bitPattern:iw_info(d.paletteSession,UInt32(op))))
                if op==710 {arg=(arg+360)%360}
                if let range=FigureCatalog.range(UInt32(op)) {arg=min(range.upperBound,max(range.lowerBound,arg))}
            }
        default:return
        }
        if !iw_action(d.paletteSession,UInt32(op),Int32(arg)) {NSSound.beep()}
        host.editorWindow.invalidateCursorRects(for:host.canvas)
        host.canvas.redrawRig()
        host.editorWindow.makeFirstResponder(host.canvas)
    }
}
