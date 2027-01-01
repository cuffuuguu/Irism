import AppKit

/// Modeless inspector. The core owns labels, ranges, state, visibility, edits
/// and previews. The panel only keeps UI bindings and a weak session owner.
@MainActor
final class WorkspacePanel: NSObject, NSWindowDelegate, NSSearchFieldDelegate {
    // Stable host-facing flags in panels.h. Row slots, not translated strings
    // or operation ranges, identify controls in the shared controller.
    private enum Flag {
        static let visible: UInt32 = 1, continuous: UInt32 = 2, preview: UInt32 = 4
        static let swatch: UInt32 = 8, launcher: UInt32 = 16, draft: UInt32 = 32
        static let needsConfirmation: UInt32 = 64, ready: UInt32 = 128, close: UInt32 = 256
        static let apply: UInt32 = 512, disabled: UInt32 = 1024
        static let success: UInt32 = 1, picked: UInt32 = 2, bucket: UInt32 = 4
    }
    private enum Kind: String, Decodable { case command, range, toggle, choice, text }
    private struct Item: Decodable {
        let slot: UInt32
        let group: String
        let title: String
        let op: UInt32
        let kind: Kind
        let arg: Int?
        let min: Int?
        let max: Int?
        let step: Int?
        let options: [String]?
        let preview: UInt32?
    }

    private static func load(_ lang: Int) -> [Item] {
        let n = Int(iw_schema(UInt32(lang),nil,0))
        guard (1...8_388_608).contains(n) else { return [] }
        var bytes = Data(count:n+1)
        let count = bytes.withUnsafeMutableBytes { (raw: UnsafeMutableRawBufferPointer) in
            iw_schema(UInt32(lang),raw.bindMemory(to:UInt8.self).baseAddress,.init(raw.count))
        }
        guard Int(count) == n else { return [] }
        bytes.count = n
        return (try? JSONDecoder().decode([Item].self,from:bytes)) ?? []
    }

    private static let items = load(L10n.current)
    private static let headings: [String] = {
        var seen = Set<String>()
        return items.compactMap { seen.insert($0.group).inserted ? $0.group : nil }
    }()
    static func labels(_ op: UInt32) -> [String] {
        items.first { $0.op == op && $0.kind == .choice }?.options ?? []
    }

    private static var visible: WorkspacePanel?
    private weak var studio: Studio?
    private weak var document: Drawing?
    private let panel: NSPanel
    private let background = Surface(frame:.zero)
    private let list = Surface(frame:.zero)
    private let details = Surface(frame:.zero)
    private let search = NSSearchField(frame:.zero)
    private let rail = NSScrollView(frame:.zero)
    private let controls = NSScrollView(frame:.zero)
    private let heading = NSTextField(labelWithString:"")
    private let status = NSTextField(labelWithString:"")
    private let back = NSButton(title:L10n.t("復原"),target:nil,action:nil)
    private let forward = NSButton(title:L10n.t("重做"),target:nil,action:nil)
    private let view = Preview(frame:.zero)
    private var changing = false
    private var selected = 0
    private var current: [Int] = []
    private var rows: [Row] = []
    private var setters: [() -> Void] = []
    private var layoutRows: [(CGFloat) -> Void] = []
    private var contentHeight: CGFloat = 0
    private var previewID: UInt32 = 0
    private var lastRevision: Int?
    private var lastLayer: Int?
    private var lastSelection = false
    private var lastColour: UInt32?
    private var available = Set<String>()

    static func show(_ host: Studio) {
        guard !host.canvas.interacting, !host.activeDrawing.drawing else { NSSound.beep(); return }
        if let active = visible, active.studio === host {
            active.synchronize(force:true)
            active.panel.makeKeyAndOrderFront(nil)
            return
        }
        guard !items.isEmpty else { host.canvas.report(L10n.t("無法執行這項操作")); return }
        if let other = visible {
            guard other.allowDiscard() else { return }
            other.panel.close()
        }
        let ui = WorkspacePanel(host)
        visible = ui
        host.editorWindow.addChildWindow(ui.panel,ordered:.above)
        ui.panel.makeKeyAndOrderFront(nil)
    }

    static func refresh(_ host: Studio) {
        guard let ui = visible, ui.studio === host, !ui.changing else { return }
        ui.synchronize()
    }

    static func allowDocumentChange(_ host: Studio) -> Bool {
        guard let ui = visible, ui.studio === host else { return true }
        guard ui.allowDiscard() else { return false }
        ui.abandon()
        ui.synchronize(force:true)
        return true
    }

    private func allowDiscard() -> Bool {
        guard !view.tracking, !changing else { return false }
        guard let doc = document else { return true }
        if iw_panel_leave(doc.paletteSession,false) { return true }
        let warning = NSAlert()
        warning.messageText = heading.stringValue + " · " + L10n.t("放棄修改") + "?"
        warning.addButton(withTitle:L10n.t("繼續編輯"))
        warning.addButton(withTitle:L10n.t("放棄"))
        return warning.runModal() == .alertSecondButtonReturn
            && iw_panel_leave(doc.paletteSession,true)
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool { allowDiscard() }
    func windowDidResignKey(_ notification: Notification) { view.cancelDrag() }

    func windowWillClose(_ notification: Notification) {
        abandon()
        panel.parent?.removeChildWindow(panel)
        panel.delegate = nil
        if WorkspacePanel.visible === self { WorkspacePanel.visible = nil }
    }

    func windowDidBecomeKey(_ notification: Notification) { synchronize() }
    func windowDidEndLiveResize(_ notification: Notification) { view.invalidate(false) }

    private static func rgb(_ value: Int) -> NSColor {
        NSColor(srgbRed:CGFloat((value>>16)&255)/255,green:CGFloat((value>>8)&255)/255,
                blue:CGFloat(value&255)/255,alpha:1)
    }

    @MainActor private final class Surface: NSView {
        var fill = WorkspacePanel.rgb(0x292b2e)
        var arrange: (() -> Void)?
        override var isFlipped: Bool { true }
        override var isOpaque: Bool { true }
        override func draw(_ dirtyRect: NSRect) {
            fill.setFill()
            NSBezierPath(rect:bounds).fill()
        }
        override func layout() { super.layout(); arrange?() }
    }

    @MainActor private final class Row: NSButton {
        override func draw(_ dirtyRect: NSRect) {
            let active = state == .on
            let down = cell?.isHighlighted == true
            (active || down ? WorkspacePanel.rgb(0x39535e) : WorkspacePanel.rgb(0x323437)).setFill()
            NSBezierPath(rect:bounds).fill()
            if active {
                WorkspacePanel.rgb(0x8cdedc).setFill()
                NSBezierPath(rect:NSRect(x:0,y:0,width:3,height:bounds.height)).fill()
            }
            let attrs = NSMutableParagraphStyle()
            attrs.lineBreakMode = .byTruncatingTail
            let ink = WorkspacePanel.rgb(active ? 0xc2f9fa : 0xe0e5eb)
            let weight: NSFont.Weight = active ? .semibold : .regular
            let rect = NSRect(x:12,y:bounds.midY-8,width:bounds.width-18,height:17)
            (title as NSString).draw(in:rect,withAttributes:[
                .font:NSFont.systemFont(ofSize:12,weight:weight),.foregroundColor:ink,.paragraphStyle:attrs])
        }
    }

    private init(_ host: Studio) {
        studio = host
        let screen = host.editorWindow.screen?.visibleFrame ?? NSRect(x:0,y:0,width:1200,height:760)
        let size = NSRect(x:0,y:0,width:min(646,max(500,screen.width-48)),
                          height:min(714,max(434,screen.height-88)))
        panel = NSPanel(contentRect:size,styleMask:[.titled,.closable,.resizable,.utilityWindow],
                        backing:.buffered,defer:false)
        super.init()
        panel.isReleasedWhenClosed = false
        panel.delegate = self
        panel.title = L10n.t("進階工具")
        panel.isFloatingPanel = true
        panel.hidesOnDeactivate = true
        panel.appearance = NSAppearance(named:.darkAqua)
        panel.contentMinSize = NSSize(width:500,height:434)
        panel.contentView = background
        let x = min(host.editorWindow.frame.maxX,screen.maxX)-panel.frame.width-14
        panel.setFrameOrigin(NSPoint(x:max(screen.minX,x),y:screen.midY-panel.frame.height/2))
        search.placeholderString = L10n.t("工具")
        search.delegate = self
        heading.font = .systemFont(ofSize:14,weight:.semibold)
        heading.textColor = Self.rgb(0x8cdedc)
        status.font = .systemFont(ofSize:11)
        for field in [heading,status] { field.lineBreakMode = .byTruncatingTail }
        for button in [back,forward] {
            button.bezelStyle = .rounded
            button.target = self
            button.action = #selector(history(_:))
            button.font = .systemFont(ofSize:12)
        }
        for widget in [rail,controls] {
            widget.hasVerticalScroller = true
            widget.autohidesScrollers = true
            widget.drawsBackground = false
        }
        rail.documentView = list
        controls.documentView = details
        details.fill = Self.rgb(0x323437)
        list.fill = details.fill
        view.owner = self
        for widget: NSView in [search,heading,rail,controls,view,back,forward,status] {
            background.addSubview(widget)
        }
        background.arrange = { [weak self] in self?.layoutContents() }
        synchronize(force:true)
    }

    private func layoutContents() {
        let w = background.bounds.width, h = background.bounds.height
        let railWidth = max(150,min(240,round(w*0.31)))
        let x = railWidth + 14
        let right = max(1,w-x-8)
        search.frame = NSRect(x:8,y:9,width:railWidth,height:24)
        heading.frame = NSRect(x:x+5,y:11,width:right-10,height:24)
        rail.frame = NSRect(x:8,y:42,width:railWidth,height:max(1,h-87))
        let lw = max(1,rail.contentSize.width)
        let height: CGFloat = 34
        for (index,row) in rows.enumerated() {
            row.frame = NSRect(x:0,y:height*CGFloat(index),width:lw,height:height-1)
        }
        list.setFrameSize(NSSize(width:lw,height:max(rail.contentSize.height,CGFloat(rows.count)*height)))
        view.isHidden = previewID == 0
        let ph: CGFloat = previewID == 0 ? 0 : max(122,min(round(h*0.38),right))
        view.frame = NSRect(x:x,y:42,width:right,height:ph)
        let top: CGFloat = ph == 0 ? 42 : 48+ph
        controls.frame = NSRect(x:x,y:top,width:right,height:max(1,h-top-45))
        let cw = max(1,controls.contentSize.width)
        details.setFrameSize(NSSize(width:cw,height:max(controls.contentSize.height,contentHeight)))
        for row in layoutRows { row(cw) }
        back.frame = NSRect(x:6,y:h-38,width:railWidth/2,height:28)
        forward.frame = NSRect(x:6+railWidth/2,y:h-38,width:railWidth/2,height:28)
        status.frame = NSRect(x:x+5,y:h-33,width:right-10,height:19)
    }

    func controlTextDidChange(_ note: Notification) { populateRail() }

    private func populateRail() {
        for row in rows { row.removeFromSuperview() }
        rows.removeAll()
        let text = search.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
        for (i,title) in Self.headings.enumerated() {
            guard available.contains(title) else { continue }
            if !text.isEmpty, !title.localizedStandardContains(text),
               !Self.items.contains(where:{ $0.group == title && $0.title.localizedStandardContains(text) }) {
                continue
            }
            let row = Row(frame:.zero)
            row.setButtonType(.pushOnPushOff)
            row.title = title
            row.toolTip = title
            row.tag = i
            row.target = self
            row.action = #selector(selectGroup(_:))
            row.state = i == selected ? .on : .off
            rows.append(row)
            list.addSubview(row)
        }
        layoutContents()
        list.scroll(.zero)
    }

    @objc private func selectGroup(_ sender: NSButton) {
        guard Self.headings.indices.contains(sender.tag), !view.tracking else { return }
        if selected != sender.tag {
            guard allowDiscard() else {
                for row in rows { row.state = row.tag == selected ? .on : .off }
                return
            }
            abandon()
            selected = sender.tag
            current = []
            previewID = 0
        }
        for row in rows { row.state = row.tag == selected ? .on : .off }
        synchronize(force:true)
        details.scroll(.zero)
    }

    private func read(_ op: UInt32) -> Int {
        guard let doc = document else { return 0 }
        return Int(Int32(bitPattern:iw_info(doc.paletteSession,op)))
    }
    private func state(_ item: Item? = nil) -> UInt32 {
        guard let doc = document else { return 0 }
        return iw_panel_state(doc.paletteSession, item?.slot ?? 0)
    }

    private func abandon(confirmed: Bool = false) {
        view.cancelDrag()
        guard let doc = document else { return }
        _ = iw_panel_leave(doc.paletteSession,confirmed)
    }

    private func synchronize(force: Bool = false, moving: Bool = false) {
        guard let doc = studio?.activeDrawing, Self.headings.indices.contains(selected) else { return }
        let changed = document !== doc
        if changed {
            abandon()
            document = doc
            lastRevision = nil
        }
        let flags = Self.items.map { state($0) }
        let eligible = Self.items.indices.filter { flags[$0] & Flag.visible != 0 }
        if changed, state() & Flag.draft != 0,
           let row = eligible.first(where:{ flags[$0] & Flag.preview != 0 }),
           let restored = Self.headings.firstIndex(of:Self.items[row].group) {
            selected = restored
        }
        let names = Set(eligible.map { Self.items[$0].group })
        if !names.contains(Self.headings[selected]), let first = Self.headings.firstIndex(where: { names.contains($0) }) {
            selected = first
        }
        if available != names { available = names; populateRail() }
        let title = Self.headings[selected]
        let indices = eligible.filter { Self.items[$0].group == title }
        let next = indices.first(where: { flags[$0] & Flag.preview != 0 })
            .flatMap { Self.items[$0].preview } ?? 0
        let rebuild = changed || indices != current || next != previewID || heading.stringValue != title
        if rebuild {
            heading.stringValue = title
            heading.toolTip = title
            current = indices
            previewID = next
            rebuildControls()
        }
        let colour = gw_wheel_value(doc.paletteSession,0)
        let changedImage = lastRevision != doc.revision || lastLayer != doc.active ||
                           lastSelection != doc.hasSelection || lastColour != colour
        lastColour = colour
        lastRevision = doc.revision
        lastLayer = doc.active
        lastSelection = doc.hasSelection
        if rebuild || force || changedImage {
            status.stringValue = doc.layerTitle(doc.active)
            status.toolTip = status.stringValue
            status.textColor = Self.rgb(0xbac3cd)
            view.invalidate(moving)
        }
        let draft = state() & Flag.draft != 0
        back.isEnabled = !draft && doc.canUndo
        forward.isEnabled = !draft && doc.canRedo
        for setter in setters { setter() }
    }

    private var ready: Bool {
        guard !changing, let host = studio, let doc = document else { return false }
        return host.activeDrawing === doc && !host.canvas.interacting && state() & Flag.ready != 0
    }

    @objc private func history(_ sender: NSButton) {
        guard ready, let doc = document, !view.tracking, sender.isEnabled else { return }
        changing = true
        let ok = doc.perform(sender === back ? .undo : .redo)
        if ok { studio?.refreshWorkspace() }
        changing = false
        synchronize(force:true)
        if !ok { deny() }
    }

    private func deny() {
        status.stringValue = L10n.t("目前的圖層或選取範圍無法執行此操作")
        status.toolTip = status.stringValue
        status.textColor = Self.rgb(0xf1b477)
    }

    private var textFields: [Int:NSTextField] = [:]

    @discardableResult
    private func run(_ command: Item, _ value: Int, text: String = "", moving: Bool = false) -> Bool {
        guard ready, !view.tracking, let doc = document, let n = Int32(exactly:value),
              !text.utf8.contains(0), text.utf8.count <= 65536 else { deny(); return false }
        changing = true
        let result = text.withCString { iw_panel_dispatch(doc.paletteSession,command.slot,n,$0) }
        let ok = result & Flag.success != 0
        if ok && !moving {
            if result & Flag.picked != 0 { studio?.canvas.spectrum.workspacePicked() }
            if result & Flag.bucket != 0 { studio?.chooseWorkspaceTool(Drawing.Tool.bucket.rawValue) }
            studio?.refreshWorkspace()
        }
        changing = false
        if ok && result & Flag.close != 0 {
            panel.close()
        } else {
            synchronize(force:true,moving:moving)
            if !ok { deny() }
            else if !moving {
                status.stringValue = L10n.t("已套用") + "   ·   " + command.title
                status.toolTip = status.stringValue
            }
        }
        return ok
    }

    @objc private func operate(_ sender: NSControl) {
        let i = sender.tag
        guard current.contains(i), sender.superview === details else { return }
        let entry = Self.items[i]
        switch entry.kind {
        case .choice:
            guard let button = sender as? NSPopUpButton, button.indexOfSelectedItem >= 0 else { return }
            run(entry,(entry.min ?? 0)+button.indexOfSelectedItem)
        case .toggle:
            guard let button = sender as? NSButton else { return }
            run(entry,button.state == .on ? 1 : 0)
        case .range:
            let lo = entry.min ?? 0, hi = entry.max ?? 100
            guard lo < hi else { return }
            if let slider = sender as? Scale {
                let step = max(1,entry.step ?? 1)
                let tick = Int(((slider.doubleValue-Double(lo))/Double(step)).rounded())
                let n = max(lo,min(hi,lo+tick*step))
                if n != read(entry.op) { run(entry,n,moving:slider.sliding) }
            } else if let stepper = sender as? NSStepper {
                run(entry,stepper.integerValue)
            } else {
                let raw = sender.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
                panel.makeFirstResponder(nil)
                guard let n = Int(raw), (lo...hi).contains(n),
                      (n-lo) % max(1,entry.step ?? 1) == 0 || n == hi else {
                    synchronize(force:true)
                    status.stringValue = "\(entry.title)   \(lo) … \(hi)"
                    NSSound.beep()
                    return
                }
                run(entry,n)
            }
        case .text:
            let text = textFields[i]?.stringValue ?? ""
            run(entry,entry.arg ?? 0,text:text)
        case .command:
            run(entry,entry.arg ?? 0)
        }
    }

    private func attach(_ widget: NSControl, _ i: Int) {
        widget.tag = i
        widget.target = self
        widget.action = #selector(operate(_:))
        widget.font = .systemFont(ofSize:12)
        widget.toolTip = Self.items[i].title
        details.addSubview(widget)
    }

    private func label(_ text: String) -> NSTextField {
        let caption = NSTextField(labelWithString:text)
        caption.lineBreakMode = .byTruncatingTail
        caption.font = .systemFont(ofSize:12)
        caption.textColor = Self.rgb(0xe1e6ee)
        caption.toolTip = text
        details.addSubview(caption)
        return caption
    }

    private func rebuildControls() {
        let origin = controls.contentView.bounds.origin
        setters.removeAll()
        textFields.removeAll()
        layoutRows.removeAll()
        for widget in details.subviews { widget.removeFromSuperview() }
        var y: CGFloat = 8
        var position = 0
        while position < current.count {
            let i = current[position]
            let item = Self.items[i]
            let top = y
            position += 1
            switch item.kind {
            case .command:
                var pair = [i]
                if position < current.count {
                    let j = current[position]
                    let other = Self.items[j]
                    if other.kind == .command && compact(item.title) && compact(other.title) {
                        pair.append(j)
                        position += 1
                    }
                }
                for (column,key) in pair.enumerated() {
                    let command = Self.items[key]
                    let b = NSButton(title:command.title,target:nil,action:nil)
                    b.bezelStyle = .rounded
                    attach(b,key)
                    let flags = state(command)
                    if flags & Flag.launcher != 0 { b.bezelColor = Self.rgb(0x337378) }
                    else if flags & Flag.apply != 0 { b.bezelColor = Self.rgb(0x39535e) }
                    setters.append { [unowned self] in
                        b.isEnabled = self.state(command) & Flag.disabled == 0
                    }
                    layoutRows.append { w in
                        let len = (w-16)/CGFloat(pair.count)
                        b.frame = NSRect(x:8+CGFloat(column)*len,y:top,width:len,height:29)
                    }
                }
                y += 32
            case .toggle:
                let b = NSButton(checkboxWithTitle:item.title,target:nil,action:nil)
                attach(b,i)
                layoutRows.append { w in b.frame = NSRect(x:12,y:top,width:w-24,height:26) }
                setters.append { [unowned self] in b.state = self.read(item.op) != 0 ? .on : .off }
                y += 29
            case .choice:
                guard let choices = item.options, !choices.isEmpty else { continue }
                let caption = label(item.title)
                let picker = NSPopUpButton(frame:.zero,pullsDown:false)
                let menu = NSMenu()
                menu.autoenablesItems = false
                for choice in choices { menu.addItem(withTitle:choice,action:nil,keyEquivalent:"") }
                picker.menu = menu
                attach(picker,i)
                let stacked = !compact(item.title) || choices.contains(where: { !compact($0) })
                layoutRows.append { w in
                    let left = stacked ? w-24 : round(w*0.39)
                    caption.frame = NSRect(x:12,y:top+(stacked ? 1:6),width:left,height:18)
                    let x = stacked ? 8 : left+16
                    picker.frame = NSRect(x:x,y:top+(stacked ? 20:0),width:w-x-8,height:28)
                }
                setters.append { [unowned self] in
                    let n = self.read(item.op)-(item.min ?? 0)
                    if choices.indices.contains(n) { picker.selectItem(at:n) }
                    else { picker.select(nil) }
                }
                y += stacked ? 53 : 34
            case .text:
                let field = NSTextField(string:"")
                field.placeholderString = item.title
                let b = NSButton(title:item.title,target:nil,action:nil)
                b.bezelStyle = .rounded
                attach(field,i)
                attach(b,i)
                textFields[i] = field
                layoutRows.append { w in
                    field.frame = NSRect(x:12,y:top+2,width:w-24,height:25)
                    b.frame = NSRect(x:8,y:top+29,width:w-16,height:28)
                }
                y += 65
            case .range:
                addRange(item,i,top)
                y += 52
            }
        }
        contentHeight = y+8
        layoutContents()
        details.scroll(NSPoint(x:0,y:min(origin.y,max(0,contentHeight-controls.contentSize.height))))
    }

    private func compact(_ text: String) -> Bool {
        (text as NSString).size(withAttributes:[.font:NSFont.systemFont(ofSize:12)]).width <= 109
    }

    private func addRange(_ item: Item,_ i: Int,_ top: CGFloat) {
        let lo = item.min ?? 0, hi = item.max ?? 100
        guard lo < hi else { return }
        let caption = label(item.title)
        let field = NSTextField(string:"")
        field.alignment = .right
        attach(field,i)
        field.font = .monospacedDigitSystemFont(ofSize:11,weight:.regular)
        field.toolTip = "\(lo) … \(hi)"
        let stepper = NSStepper(frame:.zero)
        stepper.minValue = Double(lo)
        stepper.maxValue = Double(hi)
        stepper.increment = Double(max(1,item.step ?? 1))
        stepper.valueWraps = false
        stepper.controlSize = .small
        attach(stepper,i)
        let bar = Scale(frame:.zero)
        bar.controlSize = .small
        bar.minValue = Double(lo)
        bar.maxValue = Double(hi)
        // A range outside a preview group can alter document history.
        // Send one edit on release, never a stack of destructive intermediate edits.
        bar.isContinuous = state(item) & Flag.continuous != 0
        bar.owner = self
        attach(bar,i)
        layoutRows.append { w in
            caption.frame = NSRect(x:12,y:top+3,width:w-127,height:20)
            field.frame = NSRect(x:w-106,y:top,width:73,height:23)
            stepper.frame = NSRect(x:w-29,y:top,width:18,height:23)
            bar.frame = NSRect(x:11,y:top+24,width:w-22,height:21)
        }
        setters.append { [unowned self] in
            let n = self.read(item.op)
            if !bar.sliding && bar.integerValue != n { bar.integerValue = n }
            if stepper.integerValue != n { stepper.integerValue = n }
            if field.currentEditor() == nil { field.stringValue = String(n) }
        }
    }

    @MainActor private final class Scale: NSSlider {
        weak var owner: WorkspacePanel?
        var sliding = false
        override func mouseDown(with event: NSEvent) {
            sliding = isContinuous
            super.mouseDown(with:event)
            guard sliding else { return }
            sliding = false
            owner?.settled()
        }
    }

    private func settled() {
        guard ready else { return }
        changing = true
        if current.contains(where:{ state(Self.items[$0]) & Flag.swatch != 0 }) {
            studio?.canvas.spectrum.workspacePicked()
        }
        studio?.refreshWorkspace()
        changing = false
        synchronize(force:true)
    }

    @MainActor private final class Preview: NSView {
        weak var owner: WorkspacePanel?
        private(set) var tracking = false
        private var image: CGImage?
        private var fast = false
        private var area: CGRect = .zero
        override var isOpaque: Bool { true }
        override var acceptsFirstResponder: Bool { true }

        func invalidate(_ moving: Bool) {
            fast = moving
            image = nil
            needsDisplay = true
        }

        override func setFrameSize(_ newSize: NSSize) {
            let changed = newSize != frame.size
            super.setFrameSize(newSize)
            if changed { invalidate(inLiveResize) }
        }

        private func render(_ doc: Drawing,_ id: UInt32) -> CGImage? {
            let limit: CGFloat = fast || inLiveResize ? 384 : 768
            let scale = min(window?.backingScaleFactor ?? 1,limit/max(1,max(bounds.width,bounds.height)))
            let w = max(96,Int((bounds.width*scale).rounded()))
            let h = max(96,Int((bounds.height*scale).rounded()))
            let fit = min(bounds.width/CGFloat(w),bounds.height/CGFloat(h))
            area = NSRect(x:(bounds.width-CGFloat(w)*fit)/2,y:(bounds.height-CGFloat(h)*fit)/2,
                          width:CGFloat(w)*fit,height:CGFloat(h)*fit)
            var data = Data(count:w*h*4)
            let ok = data.withUnsafeMutableBytes { (bytes: UnsafeMutableRawBufferPointer) in
                iw_panel_preview(doc.paletteSession,id,bytes.bindMemory(to:UInt8.self).baseAddress,
                                 .init(bytes.count),UInt32(w),UInt32(h))
            }
            guard ok, let provider = CGDataProvider(data:data as CFData),
                  let space = CGColorSpace(name:CGColorSpace.sRGB) else { return nil }
            return CGImage(width:w,height:h,bitsPerComponent:8,bitsPerPixel:32,bytesPerRow:w*4,
                           space:space,bitmapInfo:CGBitmapInfo(rawValue:CGImageAlphaInfo.noneSkipLast.rawValue),
                           provider:provider,decode:nil,shouldInterpolate:true,intent:.defaultIntent)
        }
        override func draw(_ dirtyRect: NSRect) {
            WorkspacePanel.rgb(0x202226).setFill()
            NSBezierPath(rect:bounds).fill()
            guard let ui = owner, ui.previewID != 0, let doc = ui.document else { return }
            if image == nil { image = render(doc,ui.previewID) }
            if let frame = image, let cg = NSGraphicsContext.current?.cgContext {
                cg.interpolationQuality = .medium
                cg.draw(frame,in:area)
            } else {
                let text = L10n.t("無法顯示預覽") as NSString
                text.draw(at:NSPoint(x:14,y:14),withAttributes:[.foregroundColor:NSColor.white])
            }
        }

        private func send(_ event: NSEvent, _ phase: UInt32) -> Bool {
            guard let ui = owner, ui.ready, let doc = ui.document, ui.previewID != 0,
                  area.width > 0, area.height > 0 else { return false }
            let p = convert(event.locationInWindow,from:nil)
            if phase == 0 && !area.contains(p) { return false }
            let x = min(1,max(0,(p.x-area.minX)/area.width))
            let y = min(1,max(0,(area.maxY-p.y)/area.height))
            return iw_panel_drag(doc.paletteSession,ui.previewID,phase,Float(x),Float(y))
        }

        override func mouseDown(with event: NSEvent) {
            guard !tracking else { return }
            window?.makeFirstResponder(self)
            if image == nil { displayIfNeeded() }
            guard image != nil, send(event,0) else { return }
            tracking = true
            owner?.synchronize(force:true,moving:true)
        }

        override func mouseDragged(with event: NSEvent) {
            if tracking, send(event,1) { owner?.synchronize(force:true,moving:true) }
        }

        override func mouseUp(with event: NSEvent) {
            guard tracking else { return }
            guard send(event,2) else { cancelDrag(); return }
            tracking = false
            owner?.settled()
        }

        func cancelDrag() {
            guard tracking, let ui = owner else { return }
            tracking = false
            if let doc = ui.document { _ = iw_panel_drag(doc.paletteSession,ui.previewID,3,0,0) }
            invalidate(false)
        }

        override func cancelOperation(_ sender: Any?) {
            if tracking { cancelDrag(); owner?.synchronize(force:true) }
            else { owner?.panel.performClose(nil) }
        }

        var rendered: Bool { image != nil }
    }

    /// Called only by the AppKit probe. No desktop capture or file-selection dialog.
    static func smoke(_ host: Studio) -> Bool {
        guard !items.isEmpty, !labels(30).isEmpty, !labels(42).isEmpty,
              iw_panel_state(host.activeDrawing.paletteSession,0) & Flag.draft == 0 else { return false }
        for language in 0...4 {
            let localized = load(language)
            guard localized.count == items.count else { return false }
            for (a,b) in zip(localized,items) {
                guard a.slot == b.slot, a.op == b.op, a.kind == b.kind, a.options?.count == b.options?.count,
                      !a.title.isEmpty, !a.group.isEmpty else { return false }
            }
        }
        let ui = WorkspacePanel(host)
        defer { ui.abandon(confirmed:true); ui.panel.delegate = nil; ui.panel.close() }
        let originalRevision = host.activeDrawing.revision
        let originalWidth = host.activeDrawing.width
        ui.panel.setContentSize(NSSize(width:676,height:716))
        ui.background.layoutSubtreeIfNeeded()
        ui.layoutContents()
        for row in ui.rows { ui.selectGroup(row) }
        func choose(_ item: Item) -> Bool {
            guard let tab = ui.rows.first(where:{ $0.title == item.group }) else { return false }
            ui.selectGroup(tab)
            tab.scrollToVisible(tab.bounds)
            return true
        }
        func snapshot() -> NSBitmapImageRep? {
            let v = ui.background
            v.layoutSubtreeIfNeeded()
            guard let rep = v.bitmapImageRepForCachingDisplay(in:v.bounds) else { return nil }
            v.cacheDisplay(in:v.bounds,to:rep)
            return rep
        }
        guard let begin = items.first(where:{ ui.state($0) & Flag.launcher != 0 && $0.arg == 1 }),
              choose(begin), ui.run(begin,1), ui.state() & Flag.draft != 0,
              ui.previewID != 0, ui.previewID == (begin.preview ?? 0),
              let field = ui.details.subviews.compactMap({ $0 as? NSTextField }).first(where:{
                  $0.target === ui && items.indices.contains($0.tag) && items[$0.tag].op == 1101
              }) else { return false }
        let targetWidth = originalWidth + 8
        field.stringValue = String(targetWidth)
        ui.operate(field)
        guard ui.read(1101) == targetWidth, host.activeDrawing.width == originalWidth,
              snapshot() != nil, ui.view.rendered else { return false }
        guard ui.state() & Flag.needsConfirmation != 0,
              !iw_panel_leave(host.activeDrawing.paletteSession,false) else { return false }
        ui.abandon(confirmed:true)
        guard let wheel = items.first(where:{ ui.state($0) & Flag.swatch != 0 }),
              choose(wheel), ui.state() & Flag.draft == 0,
              ui.previewID != 0, ui.previewID == (wheel.preview ?? 0),
              let bitmap = snapshot(), ui.view.rendered else { return false }
        if let path = ProcessInfo.processInfo.environment["IRISM_PANEL_UI"] {
            guard let bytes = bitmap.representation(using:.png,properties:[:]) else { return false }
            do { try bytes.write(to:URL(fileURLWithPath:path),options:.atomic) }
            catch { return false }
        }
        return originalRevision == host.activeDrawing.revision && host.activeDrawing.width == originalWidth
    }
}
