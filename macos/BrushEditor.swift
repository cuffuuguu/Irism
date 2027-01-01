import AppKit
import UniformTypeIdentifiers

/// The editor changes workspace overrides. Its preview is rendered separately
/// by the core without touching the document or its undo stack.
@MainActor
final class BrushEditor: NSObject, NSWindowDelegate {
    static func show(_ host: Studio) {
        guard !host.canvas.interacting, !host.activeDrawing.drawing,
              host.activeDrawing.info(700) == 0 else { NSSound.beep(); return }
        BrushEditor(host).run()
    }

    /// Exercise each page with a test document without presenting a modal
    /// window or replacing existing settings.
    static func smoke(_ host: Studio) -> Bool {
        let d = host.activeDrawing
        guard d.info(943) == 0, !d.drawing else { return false }
        let rev = d.revision
        let canUndo = d.canUndo
        let editor = BrushEditor(host)
        guard editor.prepare(), let pressure = byID[404], byID.count >= 49 else { return false }
        defer {
            if d.info(943) & 128 != 0 { editor.write(942, 7) }
            editor.restore()
            NSObject.cancelPreviousPerformRequests(withTarget: editor)
        }
        editor.preset.selectItem(withTag: 10)
        editor.changeTip()
        guard editor.brush == 10 else { return false }
        for page in pages.indices {
            editor.page = page
            editor.rebuild()
            for c in pages[page].1 where c.options == nil {
                guard let field = editor.fields[c.id], editor.sliders[c.id] != nil,
                      c.parse(c.display(c.range.lowerBound)) == c.range.lowerBound,
                      c.parse(c.display(c.range.upperBound)) == c.range.upperBound else { return false }
                if c.id == 404 {
                    field.stringValue = "1.35"
                    editor.typeNumber(field)
                    guard d.info(404) == 135, editor.write(940, 7), editor.write(420, 0),
                          d.info(404) == pressure.defaultInfo, editor.write(941, 7), d.info(404) == 135 else { return false }
                }
            }
        }
        editor.renderPreview()
        return editor.preview.image != nil && rev == d.revision && canUndo == d.canUndo
    }

    // Parameter ranges, UI labels and override sentinels belong to the paint
    // core. Only document-local size, opacity and material pickers are native.
    private struct Parameter: Decodable {
        let op, page, min, max, step, scale, offset, reset, defaultInfo: Int
        let title, group, unit, kind, requires: String
        let options: [String]
    }

    private struct Control {
        let id: Int
        let name: String
        let range: ClosedRange<Int>
        let unit: String
        let scale, offset, step, reset: Int
        let options: [String]?
        let defaultInfo: Int?
        let requires: String

        init(_ id: Int, _ name: String, _ range: ClosedRange<Int> = 0...100,
             _ unit: String = "%", options: [String]? = nil, parameter: Parameter? = nil) {
            self.id = id
            self.name = name
            self.range = range
            self.unit = unit
            self.scale = parameter?.scale ?? 1
            self.offset = parameter?.offset ?? 0
            self.step = parameter?.step ?? 1
            self.reset = parameter?.reset ?? -1
            self.options = options
            self.defaultInfo = parameter?.defaultInfo ?? (id == 945 || id == 946 ? 0 : nil)
            self.requires = parameter?.requires ?? "any"
        }

        func display(_ number: Int) -> String {
            let n = number + offset
            return scale == 1 ? String(n) : String(format: scale == 10 ? "%.1f" : "%.2f", Double(n) / Double(scale))
        }

        func parse(_ text: String) -> Int? {
            let raw = text.trimmingCharacters(in: .whitespacesAndNewlines)
            if raw.isEmpty && defaultInfo != nil { return reset }
            guard let n = Double(raw.replacingOccurrences(of: ",", with: ".")), n.isFinite,
                  let v = Int(exactly: (n * Double(scale) - Double(offset)).rounded()),
                  range.contains(v) else { return nil }
            return v
        }
    }

    private static func loadPages() -> [(String, [Control])] {
        let language = UInt32(L10n.current)
        let n = Int(iw_brush_schema(language,nil,0))
        guard (1...262144).contains(n) else { return [] }
        var bytes = Data(count:n+1)
        let count = bytes.withUnsafeMutableBytes { (raw: UnsafeMutableRawBufferPointer) in
            iw_brush_schema(language,raw.bindMemory(to:UInt8.self).baseAddress,.init(raw.count))
        }
        guard Int(count) == n else { return [] }
        bytes.count = n
        guard let entries = try? JSONDecoder().decode([Parameter].self,from:bytes) else { return [] }
        var titles = Array(repeating:"",count:8)
        var groups = Array(repeating:[Control](),count:8)
        groups[0] = [Control(1,L10n.t("筆刷尺寸"),1...2048,"px"),Control(2,L10n.t("不透明度"),1...100)]
        groups[6] = [Control(945,L10n.t("副筆尖"),options:[])]
        groups[7] = [Control(946,L10n.t("紙紋素材"),options:[])]
        var seen = Set<Int>()
        for item in entries {
            guard groups.indices.contains(item.page), !item.title.isEmpty, !item.group.isEmpty,
                  item.op > 2, item.op != 945, item.op != 946, seen.insert(item.op).inserted,
                  item.min >= 0, item.max >= item.min, item.max <= 1_000_000, item.step > 0,
                  (item.max - item.min) % item.step == 0, [1,10,100].contains(item.scale),
                  item.reset < 0, Int32(exactly:item.reset) != nil, Int32(exactly:item.offset) != nil,
                  ["range","toggle","choice"].contains(item.kind),
                  item.kind == "range" || item.options.count == (item.max-item.min)/item.step+1
            else { return [] }
            titles[item.page] = item.group
            groups[item.page].append(Control(item.op,item.title,item.min...item.max,item.unit,
                options:item.kind == "range" ? nil : item.options,parameter:item))
        }
        guard !titles.contains(""), groups.allSatisfy({ $0.count <= 8 }) else { return [] }
        return titles.indices.map { (titles[$0],groups[$0]) }
    }

    private static let pages = loadPages()
    private static let byID = Dictionary(uniqueKeysWithValues:pages.flatMap { $0.1 }.map { ($0.id,$0) })

    private let host: Studio
    private let doc: Drawing
    private var brush: UInt32
    private var size: Int
    private var opacity: Int
    private var addedTip = false
    private var original = [Int: Int]()
    private let panel = NSPanel(contentRect: NSRect(x: 0, y: 0, width: 680, height: 534),
                                styleMask: [.titled, .closable], backing: .buffered, defer: false)
    private let preset = NSPopUpButton(frame: NSRect(x: 16, y: 489, width: 275, height: 28), pullsDown: false)
    private let preview = NSImageView(frame: NSRect(x: 320, y: 449, width: 336, height: 72))
    private let rows = NSView(frame: NSRect(x: 20, y: 97, width: 640, height: 300))
    private let slots = NSPopUpButton(frame: NSRect(x: 15, y: 54, width: 210, height: 28), pullsDown: false)
    private let note = NSTextField(labelWithString: "")
    private var loadButton: NSButton!
    private var deleteButton: NSButton!
    private var exportButton: NSButton!
    private var page = 0
    private var sliders = [Int: NSSlider]()
    private var fields = [Int: NSTextField]()
    private var resets = [Int: NSButton]()
    private var renderPending = false

    private init(_ host: Studio) {
        self.host = host
        let d = host.activeDrawing
        doc = d
        brush = d.brushID
        size = max(1, min(2048, Int(d.size.rounded())))
        opacity = max(1, Int((Double(d.opacity) * 100 / 255).rounded()))
        super.init()
        for (_, entries) in Self.pages {
            for c in entries { original[c.id] = read(c.id) }
        }
    }

    private func prepare() -> Bool {
        guard !Self.pages.isEmpty, let content = panel.contentView else { NSSound.beep(); return false }
        panel.title = L10n.t("筆刷編輯器")
        panel.delegate = self
        panel.isReleasedWhenClosed = false
        content.addSubview(preset)
        preset.target = self
        preset.action = #selector(changeTip)
        button(L10n.t("建立筆尖…"), #selector(makeTip), x: 13, y: 448, width: 137)
        exportButton = button(L10n.t("匯出筆刷…"), #selector(exportTip), x: 150, y: 448, width: 143)
        content.addSubview(preview)
        preview.imageScaling = .scaleProportionallyUpOrDown
        preview.toolTip = L10n.t("筆跡預覽")
        let tabs = NSSegmentedControl(labels: Self.pages.map { $0.0 }, trackingMode: .selectOne,
                                      target: self, action: #selector(selectPage(_:)))
        tabs.frame = NSRect(x: 16, y: 407, width: 648, height: 28)
        tabs.segmentDistribution = .fillEqually
        tabs.selectedSegment = page
        content.addSubview(tabs)
        content.addSubview(rows)
        let divider = NSBox(frame: NSRect(x: 16, y: 89, width: 648, height: 1))
        divider.boxType = .separator
        content.addSubview(divider)
        content.addSubview(slots)
        slots.target = self
        slots.action = #selector(slotChanged)
        slots.toolTip = L10n.t("本次工作階段的筆觸設定")
        button(L10n.t("儲存"), #selector(saveSlot), x: 232, y: 50, width: 90)
        loadButton = button(L10n.t("載入"), #selector(loadSlot), x: 322, y: 50, width: 90)
        deleteButton = button(L10n.t("刪除"), #selector(deleteSlot), x: 412, y: 50, width: 90)
        button(L10n.t("恢復預設"), #selector(defaults), x: 530, y: 50, width: 136)
        note.frame = NSRect(x: 20, y: 15, width: 392, height: 22)
        note.font = .systemFont(ofSize: 11)
        note.lineBreakMode = .byTruncatingTail
        content.addSubview(note)
        button(L10n.t("還原調整"), #selector(restore), x: 415, y: 9, width: 138)
        button(L10n.t("完成"), #selector(finish), x: 553, y: 9, width: 113).keyEquivalent = "\r"
        fillPresets()
        refreshSlots()
        rebuild()
        return true
    }

    private func run() {
        guard prepare() else { return }
        panel.center()
        NSApp.runModal(for: panel)
        NSObject.cancelPreviousPerformRequests(withTarget: self)
        panel.orderOut(nil)
        host.applyEditedBrush(brush, size: size, opacityPercent: opacity, rebuild: addedTip)
    }

    @objc private func finish() {
        guard panel.makeFirstResponder(nil) else { return }
        NSApp.stopModal()
    }

    func windowShouldClose(_ sender: NSWindow) -> Bool {
        finish()
        return false
    }

    @discardableResult
    private func button(_ title: String, _ selector: Selector, x: CGFloat, y: CGFloat, width: CGFloat) -> NSButton {
        let b = NSButton(title: title, target: self, action: selector)
        b.frame = NSRect(x: x, y: y, width: width, height: 32)
        panel.contentView?.addSubview(b)
        return b
    }

    private func report(_ s: String) {
        note.stringValue = s
        note.toolTip = s
    }

    private func read(_ id: Int) -> Int {
        if id == 1 { return size }
        if id == 2 { return opacity }
        let value = doc.info(UInt32(id))
        if let c = Self.byID[id], value == c.defaultInfo { return c.reset }
        return value
    }

    @discardableResult
    private func write(_ id: Int, _ value: Int) -> Bool {
        if id == 1 { size = value }
        else if id == 2 { opacity = value }
        else if !iw_action(doc.paletteSession, UInt32(id), Int32(value)) {
            report(L10n.t("無法套用筆刷設定"))
            return false
        }
        return true
    }

    private func supports(_ id: UInt32, _ mask: Int) -> Bool {
        mask == 0 || (id >= 10 && doc.info(940 + id) & mask == mask)
    }

    private func enabled(_ c: Control) -> Bool {
        if c.id == 945 { return supports(brush,1) }
        if c.id == 946 { return supports(brush,2) }
        switch c.requires {
        case "any": return true
        case "paint": return brush < 2 || brush >= 10
        case "material": return supports(brush,1)
        case "dual": return supports(brush,8)
        case "grain": return supports(brush,16)
        case "ribbon": return supports(brush,32)
        default: return false
        }
    }

    private func tips(_ menu: NSPopUpButton, requiring mask: Int = 0) {
        for t in Drawing.Tip.allCases where supports(t.rawValue, mask) {
            menu.addItem(withTitle: t.title)
            menu.lastItem?.tag = Int(t.rawValue)
        }
        for i in 0..<doc.info(17) {
            guard supports(UInt32(20 + i), mask) else { continue }
            menu.addItem(withTitle: doc.extraName(UInt32(i + 20)))
            menu.lastItem?.tag = i + 20
        }
    }

    private func fillPresets() {
        preset.removeAllItems()
        tips(preset)
        preset.selectItem(withTag: Int(brush))
    }

    @objc private func changeTip() {
        guard let selected = preset.selectedItem else { return }
        brush = UInt32(selected.tag)
        size = defaultSize
        rebuild()
    }

    private var defaultSize: Int {
        doc.defaultDiameter(brush)
    }

    @objc private func selectPage(_ sender: NSSegmentedControl) {
        guard Self.pages.indices.contains(sender.selectedSegment) else { return }
        page = sender.selectedSegment
        rebuild()
    }

    private func rebuild() {
        rows.subviews.forEach { $0.removeFromSuperview() }
        sliders.removeAll()
        fields.removeAll()
        resets.removeAll()
        let controls = Self.pages[page].1
        let needsMaterial = controls.contains { ($0.id == 945 || $0.id == 946) && !enabled($0) }
        report(needsMaterial ? L10n.t("請使用含筆尖素材的內建或自製筆刷") : "")
        exportButton.isEnabled = supports(brush, 4)
        exportButton.toolTip = L10n.t("僅限內建或自製筆刷，不包含尺寸與不透明度")
        for (i, c) in controls.enumerated() {
            let disabled = !enabled(c)
            let y = CGFloat(268 - 37 * i)
            let title = NSTextField(labelWithString: c.name)
            title.frame = NSRect(x: 2, y: y + 2, width: 184, height: 22)
            title.lineBreakMode = .byTruncatingTail
            title.toolTip = c.name
            title.isEnabled = !disabled
            rows.addSubview(title)
            if let options = c.options {
                let picker = NSPopUpButton(frame: NSRect(x: 187, y: y, width: 405, height: 26), pullsDown: false)
                picker.tag = c.id
                picker.addItem(withTitle: L10n.t("筆刷預設值"))
                picker.lastItem?.tag = c.reset
                if options.isEmpty { tips(picker, requiring: c.id == 945 ? 1 : 3) }
                else {
                    for (n, label) in options.enumerated() {
                        picker.addItem(withTitle: label)
                        picker.lastItem?.tag = c.range.lowerBound + n*c.step
                    }
                }
                picker.selectItem(withTag: read(c.id))
                picker.target = self
                picker.action = #selector(choose(_:))
                picker.setAccessibilityLabel(c.name)
                picker.isEnabled = !disabled
                rows.addSubview(picker)
                continue
            }
            // Leave a dedicated step for the inherited value. Diameter uses
            // a logarithmic track so small pens stay easy to tune.
            let limit = c.id == 1 ? log2(Double(c.range.upperBound)) : Double(c.range.upperBound)
            let low = c.id == 1 ? 0.0 : Double(c.range.lowerBound - (c.defaultInfo == nil ? 0 : c.step))
            let slider = NSSlider(value: low, minValue: low, maxValue: limit,
                                  target: self, action: #selector(slide(_:)))
            slider.isContinuous = true
            slider.tag = c.id
            slider.frame = NSRect(x: 188, y: y + 1, width: 285, height: 24)
            slider.isEnabled = !disabled
            slider.setAccessibilityLabel(c.name)
            rows.addSubview(slider)
            sliders[c.id] = slider
            let field = NSTextField(string: "")
            field.frame = NSRect(x: 482, y: y + 1, width: 74, height: 24)
            field.tag = c.id
            field.alignment = .right
            field.target = self
            field.action = #selector(typeNumber(_:))
            (field.cell as? NSTextFieldCell)?.sendsActionOnEndEditing = true
            field.placeholderString = L10n.t("預設")
            field.isEnabled = !disabled
            field.setAccessibilityLabel(c.name)
            field.toolTip = c.display(c.range.lowerBound) + " – " + c.display(c.range.upperBound) + " " + c.unit
            fields[c.id] = field
            rows.addSubview(field)
            let unit = NSTextField(labelWithString: c.unit)
            unit.frame = NSRect(x: 562, y: y + 3, width: 30, height: 20)
            unit.textColor = .secondaryLabelColor
            rows.addSubview(unit)
            let reset = NSButton(title: "↺", target: self, action: #selector(reset(_:)))
            reset.tag = c.id
            reset.toolTip = L10n.t("恢復預設")
            reset.frame = NSRect(x: 596, y: y - 3, width: 44, height: 32)
            rows.addSubview(reset)
            resets[c.id] = reset
            sync(c)
        }
        schedulePreview()
    }

    private func sync(_ c: Control) {
        let value = read(c.id)
        fields[c.id]?.stringValue = value < 0 ? "" : c.display(value)
        if let slider = sliders[c.id] {
            slider.doubleValue = value < 0 ? slider.minValue : (c.id == 1 ? log2(Double(value)) : Double(value))
            resets[c.id]?.isEnabled = value >= 0 && slider.isEnabled
        }
    }

    @objc private func slide(_ sender: NSSlider) {
        guard let c = Self.pages[page].1.first(where: { $0.id == sender.tag }) else { return }
        let raw = c.id == 1 ? exp2(sender.doubleValue) : sender.doubleValue
        let value = c.range.lowerBound + Int(((raw-Double(c.range.lowerBound))/Double(c.step)).rounded())*c.step
        write(c.id, value < c.range.lowerBound ? c.reset : value)
        sync(c)
        schedulePreview()
    }

    @objc private func typeNumber(_ sender: NSTextField) {
        guard let c = Self.pages[page].1.first(where: { $0.id == sender.tag }) else { return }
        if let value = c.parse(sender.stringValue) {
            write(c.id, value)
            schedulePreview()
        } else { NSSound.beep(); report(sender.toolTip ?? c.name) }
        sync(c)
    }

    @objc private func reset(_ sender: NSButton) {
        guard let c = Self.pages[page].1.first(where: { $0.id == sender.tag }) else { return }
        write(c.id, c.id == 1 ? defaultSize : (c.id == 2 ? 100 : c.reset))
        sync(c)
        schedulePreview()
    }

    @objc private func choose(_ sender: NSPopUpButton) {
        guard let item = sender.selectedItem else { return }
        if !write(sender.tag, item.tag) {
            sender.selectItem(withTag: read(sender.tag))
            return
        }
        if sender.tag == 945 || sender.tag == 946 { rebuild(); return }
        exportButton.isEnabled = supports(brush, 4)
        report("")
        schedulePreview()
    }

    @objc private func restore() {
        for (id, value) in original { write(id, value) }
        brush = doc.brushID
        preset.selectItem(withTag: Int(brush))
        rebuild()
    }

    @objc private func defaults() {
        if write(420, 0) {
            size = defaultSize
            opacity = 100
            rebuild()
        }
    }

    private func refreshSlots() {
        let selected = max(0, slots.indexOfSelectedItem)
        let mask = doc.info(943)
        slots.removeAllItems()
        for n in 0..<8 {
            let mark = (mask & (1 << n)) != 0 ? "● " : "○ "
            slots.addItem(withTitle: mark + L10n.t("筆觸設定") + " \(n + 1)")
        }
        slots.selectItem(at: selected)
        slotChanged()
    }

    @objc private func slotChanged() {
        let occupied = (doc.info(943) & (1 << slots.indexOfSelectedItem)) != 0
        loadButton.isEnabled = occupied
        deleteButton.isEnabled = occupied
    }

    private func confirm(_ operation: String) -> Bool {
        let alert = NSAlert()
        alert.messageText = operation
        alert.informativeText = slots.title
        alert.addButton(withTitle: L10n.t("取消"))
        alert.addButton(withTitle: operation)
        return alert.runModal() == .alertSecondButtonReturn
    }

    @objc private func saveSlot() {
        if loadButton.isEnabled && !confirm(L10n.t("覆寫設定")) { return }
        if write(940, slots.indexOfSelectedItem) {
            refreshSlots()
            report(L10n.t("本次工作階段的筆觸設定"))
        }
    }

    @objc private func loadSlot() {
        if write(941, slots.indexOfSelectedItem) { rebuild() }
    }

    @objc private func deleteSlot() {
        if confirm(L10n.t("刪除設定")) && write(942, slots.indexOfSelectedItem) { refreshSlots() }
    }

    @objc private func makeTip() {
        let alert = NSAlert()
        alert.messageText = L10n.t("從選取範圍或目前圖層建立筆尖")
        let form = NSView(frame: NSRect(x: 0, y: 0, width: 320, height: 64))
        let field = NSTextField(string: "")
        field.placeholderString = L10n.t("筆尖名稱")
        field.frame = NSRect(x: 0, y: 38, width: 320, height: 24)
        let mode = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 320, height: 26), pullsDown: false)
        mode.addItems(withTitles: [L10n.t("自動"), L10n.t("透明度"), L10n.t("深色"), L10n.t("彩色")])
        form.addSubview(field)
        form.addSubview(mode)
        alert.accessoryView = form
        alert.addButton(withTitle: L10n.t("建立"))
        alert.addButton(withTitle: L10n.t("取消"))
        alert.window.initialFirstResponder = field
        guard alert.runModal() == .alertFirstButtonReturn else { return }
        let label = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !label.utf8.contains(0), label.withCString({
            iw_command(doc.paletteSession, 944, Int32(mode.indexOfSelectedItem), $0)
        }) else { report(L10n.t("無法建立筆尖，請確認圖層與選取範圍")); return }
        addedTip = true
        brush = UInt32(19 + doc.info(17))
        fillPresets()
        size = defaultSize
        rebuild()
    }

    @objc private func exportTip() {
        let save = NSSavePanel()
        save.allowedContentTypes = [UTType(filenameExtension: "irbrush") ?? .data]
        save.nameFieldStringValue = "Irism.irbrush"
        save.message = L10n.t("僅限內建或自製筆刷，不包含尺寸與不透明度")
        guard save.runModal() == .OK, let url = save.url, url.isFileURL else { return }
        guard !FileManager.default.fileExists(atPath: url.path) else {
            report(L10n.t("請選擇新的檔名"))
            return
        }
        if url.path.withCString({ iw_command(doc.paletteSession, 947, Int32(brush), $0) }) {
            report(url.lastPathComponent)
        } else { report(L10n.t("無法匯出筆刷，請確認素材與檔名")) }
    }

    private func schedulePreview() {
        guard !renderPending else { return }
        renderPending = true
        perform(#selector(renderPreview), with: nil, afterDelay: 0.05, inModes: [.common])
    }

    @objc private func renderPreview() {
        renderPending = false
        var data = Data(count: 224 * 48 * 4)
        let alpha = UInt8((opacity * 255 + 50) / 100)
        let ok = data.withUnsafeMutableBytes { (bytes: UnsafeMutableRawBufferPointer) in
            iw_brush_preview(doc.paletteSession, brush, Float(size), alpha,
                             bytes.bindMemory(to: UInt8.self).baseAddress, .init(bytes.count))
        }
        guard ok, let source = CGDataProvider(data: data as CFData),
              let rgb = CGColorSpace(name: CGColorSpace.sRGB),
              let image = CGImage(width: 224, height: 48, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: 896,
                                  space: rgb, bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
                                  provider: source, decode: nil, shouldInterpolate: true, intent: .defaultIntent)
        else { preview.image = nil; report(L10n.t("無法預覽筆跡")); return }
        preview.image = NSImage(cgImage: image, size: preview.frame.size)
    }
}
