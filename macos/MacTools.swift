import AppKit
import CoreText

/// Resolve the active document for each command. No opaque handle is held by a menu.
@MainActor
enum MacTools {
    @MainActor private final class Entry: NSObject, NSMenuItemValidation {
        weak var studio: Studio?
        let run: (Studio) -> Void
        let available: (Drawing) -> Bool
        let checked: ((Drawing) -> Bool)?

        init(studio: Studio, enabled: @escaping (Drawing) -> Bool,
             checked: ((Drawing) -> Bool)?, run: @escaping (Studio) -> Void) {
            self.studio = studio
            self.available = enabled
            self.checked = checked
            self.run = run
        }
        func validateMenuItem(_ menuItem: NSMenuItem) -> Bool {
            guard let host = studio else { return false }
            if let checked = checked {
                menuItem.state = checked(host.activeDrawing) ? .on : .off
            }
            return !host.canvas.interacting && available(host.activeDrawing)
        }
        @objc func performCommand(_ sender: NSMenuItem) {
            guard let host = studio, validateMenuItem(sender) else { NSSound.beep(); return }
            run(host)
        }
    }

    @MainActor private struct Menu {
        let studio: Studio
        let menu: NSMenu
        func group(_ name: String) -> Menu {
            let item = menu.addItem(withTitle: name, action: nil, keyEquivalent: "")
            let list = NSMenu(title: name)
            item.submenu = list
            return Menu(studio: studio, menu: list)
        }
        func divide() { menu.addItem(.separator()) }
        func item(_ name: String, enabled: @escaping (Drawing) -> Bool = { _ in true },
                  check: ((Drawing) -> Bool)? = nil, _ body: @escaping (Studio) -> Void) {
            let entry = Entry(studio: studio, enabled: enabled, checked: check, run: body)
            let row = menu.addItem(withTitle: name, action: #selector(Entry.performCommand(_:)), keyEquivalent: "")
            row.representedObject = entry // target is weak
            row.target = entry
        }
        func action(_ title: String, _ id: UInt32, _ arg: Int = 0,
                    enabled: @escaping (Drawing) -> Bool = { _ in true },
                    check: ((Drawing) -> Bool)? = nil) {
            item(title, enabled: enabled, check: check) { host in
                _ = MacTools.apply(host, id, arg, title)
            }
        }
        func toggle(_ title: String, _ id: UInt32, status: UInt32,
                    enabled: @escaping (Drawing) -> Bool = { _ in true }) {
            action(title, id, enabled: enabled, check: { $0.info(status) != 0 })
        }
        func number(_ title: String, _ op: UInt32, _ range: ClosedRange<Int>, _ initial: Int,
                    unit: String = "", load: UInt32? = nil,
                    enabled: @escaping (Drawing) -> Bool = { _ in true }) {
            item(title + "…", enabled: enabled) { host in
                let value = load.map { host.activeDrawing.info($0) } ?? initial
                guard let result = MacTools.integer(title, range, value, unit) else { return }
                _ = MacTools.apply(host, op, result, title)
            }
        }
        func tool(_ id: UInt32) {
            item(MacTools.name(id)) { host in host.chooseWorkspaceTool(id) }
        }
        func confirm(_ title: String, _ op: UInt32, _ detail: String,
                     enabled: @escaping (Drawing) -> Bool = { _ in true }) {
            item(title + "…", enabled: enabled) { host in
                let alert = NSAlert()
                alert.messageText = title + "？"
                alert.informativeText = detail
                alert.addButton(withTitle: L10n.t("取消"))
                alert.addButton(withTitle: title)
                if alert.runModal() == .alertSecondButtonReturn {
                    MacTools.apply(host, op, 0, title)
                }
            }
        }
        func choice(_ title: String, _ op: UInt32, _ names: [String], tool: UInt32? = nil, tracked: Bool = true) {
            let options = group(title)
            for (i, text) in names.enumerated() {
                options.item(text, check: { tracked && $0.info(op) == i }) { host in
                    if MacTools.apply(host, op, i, title), let id = tool { host.chooseWorkspaceTool(id) }
                }
            }
        }
        func named(_ title: String, _ op: UInt32, _ initial: String = "") {
            item(title + "…") { host in
                let field = NSTextField(string: initial)
                field.frame = NSRect(x: 0, y: 0, width: 306, height: 24)
                let panel = MacTools.dialog(title, field)
                panel.window.initialFirstResponder = field
                guard panel.runModal() == .alertFirstButtonReturn else { return }
                let name = field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
                if !name.isEmpty { MacTools.command(host, op, 0, name, title) }
            }
        }
    }

    @discardableResult private static func apply(_ host: Studio, _ id: UInt32, _ value: Int, _ title: String,
                                                 refresh: Bool = true) -> Bool {
        let d = host.activeDrawing
        guard let arg = Int32(exactly: value), !host.canvas.interacting,
              iw_action(d.paletteSession, id, arg) else {
            host.canvas.report("\(L10n.t("未套用「"))\(title)\(L10n.t("」，請確認目前圖層或選取範圍"))")
            return false
        }
        if refresh { host.refreshWorkspace() }
        return true
    }

    @discardableResult private static func command(_ host: Studio, _ op: UInt32, _ arg: Int32,
                                                  _ text: String, _ title: String) -> Bool {
        guard !text.utf8.contains(0), !host.canvas.interacting,
              text.withCString({ iw_command(host.activeDrawing.paletteSession, op, arg, $0) }) else {
            host.canvas.report("\(L10n.t("無法執行「"))\(title)」")
            return false
        }
        host.refreshWorkspace()
        return true
    }

    private static func dialog(_ title: String, _ accessory: NSView, _ accept: String = L10n.t("套用")) -> NSAlert {
        let panel = NSAlert()
        panel.messageText = title
        panel.accessoryView = accessory
        panel.addButton(withTitle: accept)
        panel.addButton(withTitle: L10n.t("取消"))
        return panel
    }

    private static func integer(_ title: String, _ range: ClosedRange<Int>, _ initial: Int,
                                _ unit: String = "") -> Int? {
        let box = NSTextField(string: String(max(range.lowerBound, min(range.upperBound, initial))))
        box.frame = NSRect(x: 0, y: 0, width: 300, height: 24)
        let panel = dialog(title, box)
        panel.informativeText = "\(range.lowerBound) ～ \(range.upperBound) \(unit)"
        panel.window.initialFirstResponder = box
        while panel.runModal() == .alertFirstButtonReturn {
            let raw = box.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
            if let n = Int(raw), range.contains(n) { return n }
            panel.informativeText = "\(L10n.t("請輸入")) \(range.lowerBound) ～ \(range.upperBound) \(L10n.t("的整數"))"
            box.selectText(nil)
        }
        return nil
    }

    private static func layerPicker(_ host: Studio, _ op: UInt32, _ title: String) {
        let doc = host.activeDrawing
        let ids = (0..<doc.layers).reversed().filter {
            $0 != doc.active && (op != 205 || (iw_layer_state(doc.paletteSession, UInt32($0)) & 32 != 0))
        }
        guard !ids.isEmpty else { host.canvas.report(L10n.t("沒有可選圖層")); return }
        let combo = NSPopUpButton(frame: NSRect(x: 0,y: 0,width: 320,height: 28), pullsDown: false)
        combo.addItems(withTitles: ids.map { "\($0 + 1)  " + doc.layerTitle($0) })
        let panel = dialog(title, combo)
        if panel.runModal() == .alertFirstButtonReturn && ids.indices.contains(combo.indexOfSelectedItem) {
            apply(host, op, ids[combo.indexOfSelectedItem], title)
        }
    }

    private static let gestures: [String] = [
        L10n.t("直線"),L10n.t("矩形"),L10n.t("橢圓"),L10n.t("漸層"),L10n.t("捏住向量線"),L10n.t("局部校正"),L10n.t("線條換色"),L10n.t("簡化控制點"),
        L10n.t("推移"),L10n.t("膨脹"),L10n.t("收縮"),L10n.t("旋轉扭曲"),L10n.t("漫畫框"),L10n.t("分格"),L10n.t("對話框"),L10n.t("對話框尾巴"),L10n.t("效果線"),
        L10n.t("智慧清稿"),"",L10n.t("隱形分界筆"),L10n.t("智慧鋪色筆"),L10n.t("移動文字"),L10n.t("選取文字")
    ]
    static func name(_ id: UInt32) -> String {
        let i = Int(id) - 8
        return gestures.indices.contains(i) ? gestures[i] : L10n.t("工作室")
    }
    static func preview(_ id: UInt32) -> Drawing.Tool {
        switch id {
        case 9,20,24: return .rectangle
        case 10,22: return .ellipse
        case 13,16...19,25...28: return .lasso
        case 8,11,12,21,23,29: return .translate
        default: return .dropper
        }
    }

    private static func layoutMenus(_ root: Menu) {
        let layers = root.group(L10n.t("圖層與資料夾"))
        layers.named(L10n.t("圖層重新命名"), 200)
        layers.named(L10n.t("建立資料夾並移入目前層"), 201, L10n.t("資料夾"))
        layers.named(L10n.t("新增空白資料夾"), 203, L10n.t("資料夾"))
        layers.action(L10n.t("解散資料夾"), 202, enabled: { $0.info(200) != 0 })
        layers.item(L10n.t("移入資料夾…")) { host in layerPicker(host, 205, L10n.t("移入資料夾")) }
        layers.action(L10n.t("移出資料夾"), 204, enabled: { $0.info(201) != 0 })
        layers.action(L10n.t("移到最上層"), 237)
        layers.action(L10n.t("移到最下層"), 238)
        layers.divide()
        layers.toggle(L10n.t("鎖定位置"), 208, status: 208)
        layers.toggle(L10n.t("設為草稿層"), 239, status: 239)
        layers.action(L10n.t("新增純色層"), 209)
        layers.action(L10n.t("向下合併"), 206)
        layers.action(L10n.t("合併可見層為新圖層"), 207)

        let mask = root.group(L10n.t("圖層蒙版"))
        let masked: (Drawing) -> Bool = { $0.info(210) != 0 }
        mask.action(L10n.t("新增白色蒙版"), 210, enabled: { !masked($0) })
        mask.action(L10n.t("新增黑色蒙版"), 211, enabled: { !masked($0) })
        mask.toggle(L10n.t("編輯蒙版"), 212, status: 212, enabled: masked)
        mask.toggle(L10n.t("啟用蒙版"), 213, status: 213, enabled: masked)
        mask.toggle(L10n.t("連動位置"), 214, status: 214, enabled: masked)
        mask.action(L10n.t("反轉蒙版"), 215, enabled: masked)
        mask.action(L10n.t("從蒙版建立選區"), 216, enabled: masked)
        mask.divide()
        mask.confirm(L10n.t("套用蒙版"), 217, L10n.t("套用至目前圖層並移除蒙版。"), enabled: masked)
        mask.confirm(L10n.t("捨棄蒙版"), 218, L10n.t("移除蒙版，保留圖層原有內容。"), enabled: masked)

        let sel = root.group(L10n.t("選區與拷貝"))
        sel.action(L10n.t("從圖層建立選區"), 219)
        sel.action(L10n.t("重新選取"), 220, enabled: { $0.info(220) != 0 })
        sel.action(L10n.t("選取前景色範圍"), 229)
        sel.number(L10n.t("平滑邊界"), 221, 1...256, 2, unit: "px")
        sel.number(L10n.t("選取邊界"), 222, 1...256, 3, unit: "px")
        sel.number(L10n.t("沿選區描邊"), 223, 1...256, 3, unit: "px")
        sel.action(L10n.t("清除選區內"), 228, enabled: { $0.hasSelection })
        sel.action(L10n.t("清除選區外"), 224, enabled: { $0.hasSelection })
        sel.action(L10n.t("填滿選區外"), 225, enabled: { $0.hasSelection })
        sel.named(L10n.t("儲存選取範圍"), 226, L10n.t("選取範圍"))
        sel.action(L10n.t("載入選取範圍"), 227, enabled: { $0.info(227) != 0 })
        sel.divide()
        sel.action(L10n.t("拷貝目前層"), 230)
        sel.action(L10n.t("拷貝可見合成"), 231)
        sel.action(L10n.t("剪下"), 232)
        sel.action(L10n.t("貼上為新圖層"), 233, enabled: { $0.info(233) != 0 })
        sel.action(L10n.t("清空內部剪貼簿"), 234, enabled: { $0.info(233) != 0 })

        let pages = root.group(L10n.t("頁面與解析度"))
        pages.item(L10n.t("跳至頁面…")) { host in page(host, 240, L10n.t("跳至頁面")) }
        pages.action(L10n.t("在前面插入空白頁"), 247)
        pages.action(L10n.t("新增空白頁"), 241)
        pages.action(L10n.t("複製此頁"), 242)
        pages.named(L10n.t("頁面重新命名"), 245)
        pages.item(L10n.t("移至第幾頁…")) { host in page(host, 244, L10n.t("移至第幾頁")) }
        pages.confirm(L10n.t("刪除此頁"), 243, L10n.t("將一併移除本頁所有圖層。"), enabled: { $0.info(241) > 1 })
        pages.number(L10n.t("解析度"), 246, 1...9600, 300, unit: "dpi", load: 246)
    }

    private static func page(_ host: Studio, _ op: UInt32, _ title: String) {
        let n = host.activeDrawing.info(241)
        let active = host.activeDrawing.info(240) + 1
        if n > 0, let v = integer(title, 1...n, active), v != active {
            apply(host, op, v - 1, title)
        }
    }

    private static func drawMenus(_ root: Menu) {
        let tips = root.group(L10n.t("筆尖與紙紋"))
        for (id, label, lo, hi) in [
            (400,L10n.t("筆尖間距"),1,100),(401,L10n.t("硬度"),0,100),(402,L10n.t("最小筆徑"),0,100),(403,L10n.t("濃度筆壓"),0,100),
            (404,L10n.t("筆壓 Gamma × 100"),10,500),(405,L10n.t("扁平比"),5,100),(406,L10n.t("筆尖角度"),0,359),
            (409,L10n.t("紙紋強度"),0,100),(410,L10n.t("水彩邊界"),0,16)
        ] {
            let op = UInt32(id)
            let unit = id == 410 ? "px" : (id == 406 ? "°" : (id == 404 ? "" : "%"))
            tips.item(label + "…") { host in
                let v = host.activeDrawing.info(op)
                let box = NSTextField(string: v == 1000 ? "" : String(v))
                box.placeholderString = L10n.t("筆刷預設值")
                box.frame = NSRect(x: 0, y: 0, width: 270, height: 24)
                let panel = dialog(label, box)
                panel.informativeText = "\(lo) ～ \(hi) \(unit)　\(L10n.t("留空使用筆刷預設值"))"
                panel.window.initialFirstResponder = box
                while panel.runModal() == .alertFirstButtonReturn {
                    let input = box.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)
                    if input.isEmpty { apply(host, op, -1, label); break }
                    if let n = Int(input), (lo...hi).contains(n) { apply(host, op, n, label); break }
                    NSSound.beep()
                }
            }
        }
        for (id, label, choices) in [(407,L10n.t("抗鋸齒"),[L10n.t("無"),L10n.t("弱"),L10n.t("中"),L10n.t("強")]),(408,L10n.t("疊色"),[L10n.t("關"),L10n.t("開")]),(411,L10n.t("傾角"),[L10n.t("關"),L10n.t("開")])] {
            let list = tips.group(label)
            let op = UInt32(id)
            list.action(L10n.t("筆刷預設值"), op, -1, check: { $0.info(op) == 1000 })
            for (i,title) in choices.enumerated() {
                list.action(title, op, i, check: { $0.info(op) == i })
            }
        }
        tips.divide()
        tips.action(L10n.t("重設筆尖、流量和手震修正"), 420)
        let vec = root.group(L10n.t("向量線稿"))
        vec.item(L10n.t("新增向量圖層")) { host in
            if apply(host, 260, 0, L10n.t("新增向量圖層")) { host.chooseWorkspaceTool(0) }
        }
        vec.tool(12)
        vec.choice(L10n.t("局部校正"), 263, [L10n.t("加粗"),L10n.t("變細"),L10n.t("平滑"),L10n.t("銳化"),L10n.t("局部擦除")],tool: 13)
        vec.number(L10n.t("校正半徑"), 262, 1...256, 24, unit: "px",load: 262)
        vec.tool(14)
        vec.tool(15)
        vec.choice(L10n.t("向量橡皮擦"), 266, [L10n.t("局部"),L10n.t("擦至交點"),L10n.t("整條線")])
        vec.choice(L10n.t("整層替換筆尖"), 264, [L10n.t("圓筆"),L10n.t("平筆"),L10n.t("鉛筆"),L10n.t("噴槍")],tracked: false)
        vec.number(L10n.t("整層線寬"), 265, 10...400, 120, unit: "%")
        vec.confirm(L10n.t("點陣化向量圖層"), 261, L10n.t("點陣化後無法調整向量節點。"), enabled: { $0.info(260) != 0 })

        let shapes = root.group(L10n.t("圖形與漸層"))
        for id: UInt32 in 8...11 { shapes.tool(id) }
        shapes.number(L10n.t("線寬"),340,1...256,4,unit:"px",load:340)
        shapes.number(L10n.t("圖形不透明度"),350,1...255,255,load:350)
        shapes.choice(L10n.t("圖形"),341,[L10n.t("外框"),L10n.t("填滿")])
        shapes.item(L10n.t("用前景色設定漸層末色")) { host in
            apply(host,342,Int(gw_wheel_value(host.activeDrawing.paletteSession,1)),L10n.t("漸層末色"))
        }
        shapes.choice(L10n.t("漸層類型"),343,[L10n.t("線性"),L10n.t("放射")],tool:11)

        let comic = root.group(L10n.t("漫畫與效果線"))
        comic.tool(20)
        comic.tool(21)
        comic.number(L10n.t("分格間距"),344,0...256,16,unit:"px",load:344)
        comic.action(L10n.t("移除最後一次分格"),351)
        comic.action(L10n.t("以框線遮罩下層"),353)
        comic.divide()
        comic.choice(L10n.t("對話框"),345,[L10n.t("橢圓"),L10n.t("圓角"),L10n.t("爆炸")],tool:22)
        comic.choice(L10n.t("對話框底色"),346,[L10n.t("透明"),L10n.t("白色")])
        comic.tool(23)
        comic.action(L10n.t("移除尾巴"),352)
        comic.divide()
        comic.choice(L10n.t("效果線"),347,[L10n.t("集中線"),L10n.t("速度線")],tool:24)
        comic.number(L10n.t("線條數量"),348,2...512,40,load:348)
        comic.number(L10n.t("速度線跨度"),349,1...4096,150,unit:"px",load:349)
        comic.number(L10n.t("線寬"),340,1...256,4,unit:"px",load:340)

        adjustmentMenus(root, section: "liquify")
    }

    private static func paintMenus(_ root: Menu) {
        let cleanup = root.group(L10n.t("智慧清稿"))
        cleanup.tool(25)
        cleanup.number(L10n.t("修線筆徑"),379,1...256,8,unit:"px",load:379)
        cleanup.number(L10n.t("局部強度"),392,1...100,65,unit:"%",load:392)

        let flats = root.group(L10n.t("輔助鋪色"))
        let hasFlats: (Drawing) -> Bool = { $0.info(380) != 0 }
        flats.action(L10n.t("依線稿建立底色層"),380)
        flats.item(L10n.t("指定參照線稿…"),enabled:hasFlats) { host in
            layerPicker(host,390,L10n.t("指定參照線稿"))
        }
        flats.action(L10n.t("選取參照線稿"),381,enabled:{ $0.info(381) != 0 })
        flats.number(L10n.t("封閉間隙"),382,0...12,3,unit:"px",load:382,enabled:hasFlats)
        flats.number(L10n.t("修邊"),383,0...6,2,unit:"px",load:383,enabled:hasFlats)
        flats.divide()
        flats.choice(L10n.t("隱形分界筆"),385,[L10n.t("描繪"),L10n.t("擦除")],tool:27)
        flats.choice(L10n.t("智慧鋪色筆"),386,[L10n.t("連續填色"),L10n.t("圍住塗抹"),L10n.t("提示色"),L10n.t("透明提示")],tool:28)
        flats.number(L10n.t("分界筆徑"),379,1...256,8,unit:"px",load:379)
        flats.item(L10n.t("顯示分界與提示色"),check:{ $0.info(391) != 0 }) { host in
            apply(host,391,host.activeDrawing.info(391) == 0 ? 1 : 0,L10n.t("顯示分界"))
        }
        flats.action(L10n.t("依提示重填"),387,enabled:hasFlats)
        flats.action(L10n.t("填入選取範圍"),389,enabled:{ $0.hasSelection && hasFlats($0) })
        flats.confirm(L10n.t("清空分界"),384,L10n.t("移除此底色層的分界線。"),enabled:hasFlats)
        flats.confirm(L10n.t("清空提示色"),388,L10n.t("移除此底色層的手繪提示。"),enabled:hasFlats)

        adjustmentMenus(root, section: "tone")
        adjustmentMenus(root, section: "filters")
    }

    private struct AdjustmentGroup: Decodable {
        struct Field: Decodable {
            let title: String
            let min, max, initial: Int
        }
        struct Entry: Decodable {
            let op, tool: UInt32
            let kind, title, unit: String
            let options: [String]
            let fields: [Field]
        }
        let section, title: String
        let items: [Entry]
    }

    private static let adjustmentCatalog: [AdjustmentGroup] = {
        let lang = UInt32(L10n.current)
        let size = Int(iw_filter_schema(lang, nil, 0))
        guard (1...1_048_576).contains(size) else { return [] }
        var data = Data(count: size)
        let count = data.withUnsafeMutableBytes { (bytes: UnsafeMutableRawBufferPointer) in
            iw_filter_schema(lang, bytes.bindMemory(to: UInt8.self).baseAddress, .init(bytes.count))
        }
        guard Int(count) == size else { return [] }
        return (try? JSONDecoder().decode([AdjustmentGroup].self, from: data)) ?? []
    }()

    private static func adjustmentMenus(_ root: Menu, section: String) {
        for group in adjustmentCatalog where group.section == section {
            let menu = root.group(group.title)
            for entry in group.items {
                switch entry.kind {
                case "tool":
                    menu.item(entry.title) { $0.chooseWorkspaceTool(entry.op) }
                case "choice":
                    menu.choice(entry.title, entry.op, entry.options, tool: entry.tool)
                case "setting", "number":
                    guard let f = entry.fields.first, f.min <= f.max else { continue }
                    menu.number(entry.title, entry.op, f.min...f.max, f.initial,
                                unit: entry.unit, load: entry.kind == "setting" ? entry.op : nil)
                case "dialog":
                    menu.item(entry.title + "…") { editAdjustment($0, entry) }
                case "command":
                    menu.action(entry.title, entry.op)
                default:
                    break
                }
            }
        }
    }

    private static func editAdjustment(_ host: Studio, _ entry: AdjustmentGroup.Entry) {
        let specs = entry.fields
        guard (1...8).contains(specs.count) else { return }
        let form = NSView(frame: NSRect(x: 0, y: 0, width: 390, height: CGFloat(specs.count) * 34))
        var fields: [NSTextField] = []
        for (index, spec) in specs.enumerated() {
            let y = CGFloat(specs.count - index - 1) * 34
            let title = NSTextField(labelWithString: spec.title)
            title.frame = NSRect(x: 0, y: y + 4, width: 190, height: 20)
            title.toolTip = spec.title
            let range = NSTextField(labelWithString: "\(spec.min) … \(spec.max)")
            range.textColor = .secondaryLabelColor
            range.alignment = .right
            range.frame = NSRect(x: 190, y: y + 4, width: 108, height: 20)
            let field = NSTextField(string: String(spec.initial))
            field.frame = NSRect(x: 308, y: y + 2, width: 82, height: 24)
            field.setAccessibilityLabel(spec.title)
            fields.last?.nextKeyView = field
            fields.append(field)
            form.addSubview(title)
            form.addSubview(range)
            form.addSubview(field)
        }
        let alert = dialog(entry.title, form)
        alert.window.initialFirstResponder = fields.first
        while alert.runModal() == .alertFirstButtonReturn {
            var parts: [String] = []
            for (field, spec) in zip(fields, specs) {
                guard let value = Int(field.stringValue.trimmingCharacters(in: .whitespacesAndNewlines)),
                      value >= spec.min, value <= spec.max else {
                    alert.informativeText = "\(spec.title)   \(spec.min) … \(spec.max)"
                    alert.window.initialFirstResponder = field
                    field.selectText(nil)
                    break
                }
                parts.append(String(value))
            }
            if parts.count == specs.count {
                command(host, entry.op, 0, parts.joined(separator: " "), entry.title)
                return
            }
        }
    }

    /// Called synchronously by Rust with a complete paragraph or a shaped line.
    private nonisolated static func typeMeasure(_ context: UnsafeMutableRawPointer?,
            _ data: UnsafePointer<UInt16>?, _ count: UInt32, _ widths: UnsafeMutablePointer<Int32>?) -> Int32 {
        guard let context = context, let data = data else { return -1 }
        let sample = Unmanaged<NSAttributedString>.fromOpaque(context).takeUnretainedValue()
        let attributes = sample.attributes(at:0, effectiveRange:nil)
        let text = String(decoding: UnsafeBufferPointer(start:data,count:Int(count)), as:UTF16.self)
        let run = NSAttributedString(string:text, attributes:attributes)
        let line = CTLineCreateWithAttributedString(run as CFAttributedString)
        let w = CTLineGetTypographicBounds(line,nil,nil,nil)
        guard w >= 0, w < 1e9 else { return -1 }
        if let widths = widths {
            let origin = CTLineGetOffsetForStringIndex(line,0,nil)
            for i in 0..<Int(count) {
                let x = abs(CTLineGetOffsetForStringIndex(line,i+1,nil)-origin)
                guard x < 1e9 else { return -1 }
                widths[i] = Int32(ceil(x))
            }
        }
        return Int32(ceil(w))
    }

    private static func textDialog(_ host: Studio, edit: Bool) {
        let doc = host.activeDrawing
        let view = NSView(frame: NSRect(x: 0, y: 0, width: 420, height: 244))
        let scroll = NSScrollView(frame: NSRect(x: 0, y: 114, width: 420, height: 130))
        scroll.borderType = .bezelBorder
        scroll.hasVerticalScroller = true
        let input = NSTextView(frame: NSRect(origin: .zero, size: scroll.contentSize))
        input.isRichText = false
        input.allowsUndo = true
        input.font = .systemFont(ofSize: 17)
        input.isVerticallyResizable = true
        input.isHorizontallyResizable = false
        input.autoresizingMask = [.width]
        input.textContainer?.widthTracksTextView = true
        if edit {
            var bytes = [UInt8](repeating: 0, count: 32769)
            let n = bytes.withUnsafeMutableBufferPointer {
                iw_text_content(doc.paletteSession, $0.baseAddress, .init($0.count))
            }
            input.string = String(decoding: bytes.prefix(min(bytes.count,Int(n))),as: UTF8.self)
        }
        scroll.documentView = input
        view.addSubview(scroll)
        let faces = NSPopUpButton(frame: NSRect(x: 0,y: 3,width: 215,height: 28),pullsDown:false)
        let fm = NSFontManager.shared
        faces.addItem(withTitle: L10n.t("系統字體"))
        faces.addItems(withTitles: fm.availableFontFamilies.filter { $0.utf16.count <= 31 })
        faces.selectItem(at: 0)
        var missingFamily: String?
        if edit {
            var name = [UInt16](repeating:0, count:32)
            let n = name.withUnsafeMutableBufferPointer {
                iw_type_family(doc.paletteSession,$0.baseAddress,.init($0.count))
            }
            let family = String(decoding:name.prefix(Int(n)),as:UTF16.self)
            if faces.itemTitles.contains(family) { faces.selectItem(withTitle:family) }
            else if !family.isEmpty { missingFamily = family }
        }
        let size = NSTextField(string: String(doc.info(edit ? 473 : 470)))
        size.frame = NSRect(x: 224,y: 5,width: 64,height: 24)
        let unit = NSTextField(labelWithString: "px")
        unit.frame = NSRect(x: 292,y: 7,width: 30,height: 20)
        let bold = NSButton(checkboxWithTitle: L10n.t("粗體"), target: nil, action: nil)
        bold.frame = NSRect(x: 335,y: 4,width: 85,height: 26)
        bold.state = doc.info(edit ? 474 : 471) == 0 ? .off : .on
        let italic = NSButton(checkboxWithTitle:L10n.t("斜體"),target:nil,action:nil)
        italic.state = edit && doc.info(478) != 0 ? .on : .off
        italic.frame = NSRect(x:335,y:39,width:85,height:26)
        let align = NSSegmentedControl(labels:[L10n.t("左對齊"),L10n.t("置中"),L10n.t("右對齊")],
                                        trackingMode:.selectOne,target:nil,action:nil)
        align.selectedSegment = edit ? doc.info(477) : 0
        align.frame = NSRect(x:0,y:39,width:316,height:28)
        let spacing = NSTextField(string:String(edit ? doc.info(475) : 125))
        let wrap = NSTextField(string:String(edit ? doc.info(476) : 0))
        let spacingLabel = NSTextField(labelWithString:L10n.t("行距 %"))
        let wrapLabel = NSTextField(labelWithString:L10n.t("換行寬度 px"))
        spacingLabel.frame = NSRect(x:0,y:77,width:118,height:22)
        spacing.frame = NSRect(x:120,y:76,width:66,height:24)
        wrapLabel.frame = NSRect(x:200,y:77,width:148,height:22)
        wrap.frame = NSRect(x:350,y:76,width:70,height:24)
        for child: NSView in [faces,size,unit,bold,italic,align,spacing,spacingLabel,wrap,wrapLabel] { view.addSubview(child) }
        let panel = dialog(edit ? L10n.t("編輯文字") : L10n.t("新增文字圖層"),view,edit ? L10n.t("更新") : L10n.t("置中插入"))
        if edit { panel.informativeText = L10n.t("以所選字體和目前前景色更新。") }
        panel.window.initialFirstResponder = input
        while panel.runModal() == .alertFirstButtonReturn {
            let text = input.string
            guard let px = Int(size.stringValue), (4...1024).contains(px),
                  !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty,
                  !text.utf8.contains(0), text.utf16.count <= 8192 else {
                panel.informativeText = L10n.t("請填寫文字及 4 ～ 1024 px 的字級。文字上限 8192 個 UTF-16 單元。")
                continue
            }
            let thick = bold.state == .on
            let slant = italic.state == .on
            guard let leading = Int32(spacing.stringValue), (50...400).contains(leading),
                  let limit = Int32(wrap.stringValue), (0...32000).contains(limit) else {
                panel.informativeText = "50–400 % · 0–32000 px"
                continue
            }
            let fallback = NSFont.systemFont(ofSize: CGFloat(px),weight: thick ? .bold : .regular)
            var typeface = fallback
            if faces.indexOfSelectedItem > 0, let family = faces.titleOfSelectedItem {
                guard let chosen = fm.font(withFamily:family, traits:thick ? .boldFontMask : [],
                                           weight:thick ? 9 : 5, size:CGFloat(px)) else {
                    panel.informativeText = L10n.t("這個字體不提供目前的字重，請換一個字體或取消粗體。")
                    continue
                }
                typeface = chosen
            }
            if slant { typeface = fm.convert(typeface,toHaveTrait:.italicFontMask) }
            let attrs: [NSAttributedString.Key: Any] = [.font:typeface, .foregroundColor:NSColor.white]
            let retained = NSAttributedString(string:" ",attributes:attrs)
            let ascent = Int32(ceil(typeface.ascender))
            let spec: [Int32] = [Int32(px),leading,limit,Int32(align.selectedSegment),ascent,
                ascent + Int32(ceil(abs(typeface.descender))),edit ? Int32(doc.info(479)) : 0]
            var words = [Int32](repeating:0,count:Int(IW_TYPE_WORDS))
            let units = Array(text.utf16)
            let written = withExtendedLifetime(retained) {
                iw_type_plan(units,units.count,spec,Unmanaged.passUnretained(retained).toOpaque(),
                             { MacTools.typeMeasure($0,$1,$2,$3) },&words,Int(IW_TYPE_WORDS))
            }
            guard written >= 3 else {
                panel.informativeText = L10n.t("字圖過大，請減小字級或分成多層。")
                continue
            }
            let w = Int(words[0]), h = Int(words[1])
            var bytes = [UInt8](repeating: 0, count: w*h*4)
            let ok = bytes.withUnsafeMutableBytes { (buf: UnsafeMutableRawBufferPointer) -> Bool in
                let info = CGBitmapInfo.byteOrder32Big.rawValue | CGImageAlphaInfo.premultipliedLast.rawValue
                guard let ctx = CGContext(data: buf.baseAddress,width: w,height: h,bitsPerComponent:8,
                                          bytesPerRow:w*4,space:CGColorSpaceCreateDeviceRGB(),bitmapInfo:info)
                else { return false }
                var cursor = 3
                for _ in 0..<Int(words[2]) {
                    guard cursor+3 <= written else { return false }
                    let x = Int(words[cursor]), baseline = Int(words[cursor+1]), n = Int(words[cursor+2])
                    cursor += 3
                    guard n > 0, cursor+n <= written else { return false }
                    let str = String(decoding:words[cursor..<cursor+n].map { UInt16($0) },as:UTF16.self)
                    let run = NSAttributedString(string:str,attributes:attrs)
                    ctx.textPosition = CGPoint(x:x,y:h-baseline)
                    CTLineDraw(CTLineCreateWithAttributedString(run as CFAttributedString),ctx)
                    cursor += n
                }
                ctx.flush()
                return true
            }
            guard ok, doc === host.activeDrawing else { return }
            // Preserve the font request if this Mac had to draw with fallback.
            let retainedFamily = faces.indexOfSelectedItem == 0 ? missingFamily : nil
            let family = retainedFamily ?? typeface.familyName ?? "sans-serif"
            let safeFamily = family.utf16.count <= 31 ? family : "sans-serif"
            guard safeFamily.withCString({ iw_command(doc.paletteSession,470,Int32(px),$0) }),
                  iw_action(doc.paletteSession,471,thick ? 1 : 0),
                  iw_action(doc.paletteSession,edit ? 474 : 473,0),
                  "\(limit) \(align.selectedSegment) \(slant ? 1 : 0)".withCString({
                    iw_command(doc.paletteSession,475,leading,$0)
                  }) else {
                host.canvas.report(L10n.t("請選取可編輯的文字圖層，並確認圖層未鎖定。"))
                return
            }
            let result = bytes.withUnsafeBufferPointer { buffer in
                text.withCString { ptr in
                    iw_place_rgba(doc.paletteSession, buffer.baseAddress,.init(buffer.count),
                                  UInt32(w),UInt32(h),Int32.min,Int32.min,ptr)
                }
            }
            if result {
                host.refreshWorkspace()
                host.chooseWorkspaceTool(29)
            } else { host.canvas.report(L10n.t("無法放入文字，原稿已保留")) }
            return
        }
    }

    @MainActor private final class Candidates: NSView {
        let document: Drawing
        var images: [NSImage] = [], ratios: [String] = []
        var selected: Int { document.info(442) }
        var large = false
        private var path: [Float] = []
        private var moving = -1
        var tool = 0, band = 0, diameter: Float = 24
        var changed: (() -> Void)?
        override var isFlipped: Bool { true }
        override var acceptsFirstResponder: Bool { true }

        init(_ doc: Drawing,_ area: NSRect) {
            document = doc
            super.init(frame: area)
        }
        required init?(coder: NSCoder) { return nil }
        @discardableResult func reload() -> Bool {
            let n = min(4,document.info(430))
            guard n > 0 else { return false }
            let w = max(1,min(512,document.info(454))), h = max(1,min(512,document.info(455)))
            let size = NSSize(width:CGFloat(w) / 2,height:CGFloat(h) / 2)
            var next: [NSImage] = []
            var stats: [String] = []
            for i in 0..<n {
                guard let image = MacTools.thumbnail(document,i,size) else { return false }
                next.append(image)
                let raw = document.info(450 + UInt32(i))
                stats.append("\(raw & 255) / \((raw >> 8) & 255) / \((raw >> 16) & 255)%")
            }
            images = next
            ratios = stats
            needsDisplay = true
            return true
        }
        func card(_ i: Int) -> NSRect {
            let cols = large ? 1 : images.count == 4 ? 2 : max(1,images.count)
            let w = bounds.width / CGFloat(cols)
            let h = bounds.height / (large || images.count != 4 ? 1 : 2)
            return NSRect(x:large ? 0 : CGFloat(i%cols)*w, y:large ? 0 : CGFloat(i/cols)*h, width:w,height:h)
                .insetBy(dx:3,dy:3)
        }
        func rect(_ i:Int) -> NSRect {
            let tile = card(i).insetBy(dx:8,dy:24)
            let img = images[i].size
            let factor = min(tile.width/img.width,tile.height/img.height)
            let width = img.width*factor, height = img.height*factor
            return NSRect(x:tile.midX-width/2,y:tile.midY-height/2,width:width,height:height)
        }
        override func draw(_ dirtyRect:NSRect) {
            NSColor(white:0.115,alpha:1).setFill()
            dirtyRect.fill()
            for i in images.indices where !large || selected == i {
                let tile = card(i), target = rect(i)
                let shape = NSBezierPath(roundedRect:tile,xRadius:4,yRadius:4)
                NSColor(white:0.18,alpha:1).setFill()
                shape.fill()
                (selected==i ? InkDesk.accent : InkDesk.hint).setStroke()
                shape.lineWidth = selected==i ? 2 : 0.5
                shape.stroke()
                let head = ["A","B","C","D"][i] + "     " + ratios[i]
                head.draw(at:NSPoint(x:tile.minX+8,y:tile.minY+4),withAttributes:[
                    .font:NSFont.monospacedDigitSystemFont(ofSize:12,weight:.medium),
                    .foregroundColor:selected==i ? InkDesk.accent : InkDesk.ink])
                images[i].draw(in:target,from:.zero,operation:.copy,fraction:1,respectFlipped:true,hints:nil)
                if moving == i, path.count >= 2 {
                    NSGraphicsContext.saveGraphicsState()
                    NSBezierPath(rect:target).addClip()
                    let line = NSBezierPath()
                    for j in stride(from:0,to:path.count,by:2) {
                        let at = NSPoint(x:target.minX+CGFloat(path[j])*target.width,
                                         y:target.minY+CGFloat(path[j+1])*target.height)
                        if j==0 { line.move(to:at) }
                        line.line(to:at)
                    }
                    line.lineWidth = tool==1 ? 1.5 : max(1,CGFloat(diameter)*target.width/(2*images[i].size.width))
                    line.lineCapStyle = .round
                    line.lineJoinStyle = .round
                    NSColor(white:0.20 + CGFloat(band)*0.30,alpha:0.9).setStroke()
                    line.stroke()
                    NSGraphicsContext.restoreGraphicsState()
                }
            }
        }
        private func append(_ event:NSEvent) {
            guard images.indices.contains(moving),path.count<16384 else { return }
            let p = convert(event.locationInWindow, from:nil)
            let a = rect(moving)
            path.append(Float(min(1,max(0,(p.x-a.minX)/a.width))))
            path.append(Float(min(1,max(0,(p.y-a.minY)/a.height))))
            needsDisplay = true
        }
        override func mouseDown(with event:NSEvent) {
            window?.makeFirstResponder(self)
            let point=convert(event.locationInWindow,from:nil)
            guard let i = images.indices.first(where: { (!large || selected == $0) && card($0).contains(point) }),
                  iw_action(document.paletteSession,442,Int32(i)) else { return }
            needsDisplay = true
            if document.info(435)==2 && rect(i).contains(point) {
                moving = i; path.removeAll(keepingCapacity:true);append(event)
            } else if event.clickCount==2 { large.toggle() }
            changed?()
        }
        override func mouseDragged(with event:NSEvent) { append(event) }
        override func mouseUp(with event:NSEvent) {
            guard moving >= 0 else { return }
            append(event)
            defer { cancelOperation(nil) }
            guard selected==moving else {return}
            if path.withUnsafeBufferPointer({ b in
                iw_value_mark(document.paletteSession, UInt32(tool), UInt32(band),diameter,b.baseAddress,b.count/2)
            }) { reload(); changed?() }
        }
        override func cancelOperation(_ sender:Any?) { moving = -1;path.removeAll(keepingCapacity:true);needsDisplay = true }
        override func keyDown(with event:NSEvent) {
            guard let key=event.charactersIgnoringModifiers?.lowercased() else {return}
            switch key {
            case "a","b","c","d":
                if let index=["a","b","c","d"].firstIndex(of:key), images.indices.contains(index) {
                    _=iw_action(document.paletteSession,442,Int32(index))
                }
            case "1","2","3":
                band=(Int(key) ?? 1)-1
                _=iw_action(document.paletteSession,435,2);reload()
            case "f":large.toggle()
            case "z" where event.modifierFlags.contains(.command):
                _=iw_action(document.paletteSession,event.modifierFlags.contains(.shift) ? 447:446,0);reload()
            default:super.keyDown(with:event);return
            }
            needsDisplay = true
            changed?()
        }
    }

    @MainActor private final class ValueTools: NSObject {
        let grid: Candidates
        let view: NSView
        let task = NSPopUpButton(), tone = NSPopUpButton(), recipe = NSPopUpButton()
        let tool = NSPopUpButton(), shades = NSPopUpButton()
        let text=NSTextField(string:""), low=NSTextField(string:""), high=NSTextField(string:"")
        let undo=NSButton(), redo=NSButton(), copy=NSButton(), clear=NSButton(), zoom=NSButton()
        let width=NSSlider(value:24,minValue:1,maxValue:128,target:nil,action:nil)
        init(_ doc: Drawing) {
            let height = min(510,max(315,(NSScreen.main?.visibleFrame.height ?? 770)-280))
            let w = min(824,max(650,(NSScreen.main?.visibleFrame.width ?? 1080)-184))
            grid=Candidates(doc,NSRect(x:0,y:109,width:w,height:height-147))
            view=NSView(frame:NSRect(x:0,y:0,width:w,height:height))
            super.init()
            view.addSubview(grid)
            func add(_ b:NSControl, _ x:CGFloat,_ y:CGFloat,_ size:CGFloat,_ op:Int) {
                b.frame = NSRect(x:x,y:y,width:size,height:26)
                b.tag = op
                if op>=0 { b.target=self;b.action = #selector(handle(_:)) }
                b.font = .systemFont(ofSize:12)
                view.addSubview(b)
            }
            func button(_ b:NSButton,_ title:String,_ x:CGFloat,_ y:CGFloat,_ size:CGFloat,_ op:Int) {
                b.title = title;b.bezelStyle = .rounded;add(b,x,y,size,op)
            }
            tone.addItems(withTitles:FigureCatalog.choices(435))
            add(tone,0,height-30,126,435)
            button(zoom,L10n.t("放大此案"),132,height-30,144,1)
            button(undo,L10n.t("復原"),w-188,height-30,90,446)
            button(redo,L10n.t("重做"),w-93,height-30,92,447)
            shades.addItems(withTitles:[L10n.t("暗"),L10n.t("中"),L10n.t("亮")])
            add(shades,0,80,82,2)
            tool.addItems(withTitles:[L10n.t("筆刷"),L10n.t("套索"),L10n.t("填色"),L10n.t("還原區域")])
            add(tool,87,80,124,3)
            add(width,222,80,w-506,4)
            button(copy,L10n.t("複製至下一案"),w-275,80,141,449)
            button(clear,L10n.t("清除加筆"),w-132,80,130,448)
            add(NSTextField(labelWithString:L10n.t("暗部上限")),0,49,104,-1)
            add(low,109,49,54,443)
            add(NSTextField(labelWithString:L10n.t("亮部起點")),176,49,116,-1)
            add(high,298,49,54,444)
            recipe.addItems(withTitles:[L10n.t("自適應分界"),L10n.t("取樣色"),L10n.t("暗調"),L10n.t("亮調")])
            add(recipe,363,49,w-470,-1)
            button(NSButton(),L10n.t("套用"),w-100,49,98,445)
            task.addItems(withTitles:[L10n.t("插入 3D 參考層"),L10n.t("插入三階明暗稿"),L10n.t("固定姿勢與鏡位換光"),L10n.t("依文字調整候選")])
            add(task,0,5,245,-1)
            text.placeholderString=L10n.t("調整候選，例如「只改成逆光」")
            add(text,249,5,w-249,-1)
            if doc.info(456) != 0 {
                task.removeAllItems()
                task.addItem(withTitle:L10n.t("插入三階明暗稿"))
                task.isEnabled=false
                text.isHidden=true
            }
            grid.changed = { [weak self] in self?.sync() }
            sync()
        }
        func sync() {
            let doc=grid.document
            tone.selectItem(at:doc.info(435))
            zoom.title = L10n.t(grid.large ? "並排比較" : "放大此案")
            shades.selectItem(at:grid.band)
            low.integerValue=doc.info(443);high.integerValue=doc.info(444)
            undo.isEnabled=doc.info(446) != 0;redo.isEnabled=doc.info(447) != 0
            copy.isEnabled=doc.info(430)>1;clear.isEnabled=doc.info(448) != 0
        }
        @objc func handle(_ sender:NSControl) {
            let op=sender.tag
            let doc=grid.document
            var arg=0
            switch op {
            case 1: grid.large.toggle();grid.needsDisplay=true;sync();return
            case 2,3:
                grid.band=shades.indexOfSelectedItem;grid.tool=tool.indexOfSelectedItem
                _=iw_action(doc.paletteSession,435,2)
                grid.reload();sync();return
            case 4: grid.diameter=width.floatValue;return
            case 435:arg=tone.indexOfSelectedItem
            case 443,444:
                guard let n=Int(sender.stringValue),(1...255).contains(n) else {sync();return}
                arg=n
            case 445:arg=recipe.indexOfSelectedItem
            case 449:arg=(grid.selected+1) % max(1,doc.info(430))
            default:break
            }
            if iw_action(doc.paletteSession,UInt32(op),Int32(arg)) {grid.reload()}
            sync()
        }
    }

    static func verifyValueTools(_ doc:Drawing) -> Bool {
        let tools=ValueTools(doc)
        let start=doc.info(442)
        guard tools.grid.reload(), tools.grid.images.count>=2 else { return false }
        tools.tone.selectItem(at:2); tools.handle(tools.tone)
        let points:[Float]=[0.2,0.2,0.6,0.6,0.7,0.3]
        guard points.withUnsafeBufferPointer({iw_value_mark(doc.paletteSession,1,0,15,$0.baseAddress,3)}),
              doc.info(446)==1,doc.info(435)==2 else {return false}
        tools.handle(tools.undo)
        guard tools.redo.isEnabled else {return false}
        tools.handle(tools.redo);tools.handle(tools.copy)
        tools.handle(tools.undo);tools.handle(tools.undo)
        return doc.info(442)==start && doc.info(448)==0 && iw_action(doc.paletteSession,435,0)
    }

    private static func thumbnail(_ doc: Drawing, _ index: Int, _ size: NSSize) -> NSImage? {
        let w = Int(size.width * 2), h = Int(size.height * 2)
        var bytes = Data(count: w*h*4)
        let good = bytes.withUnsafeMutableBytes { (raw: UnsafeMutableRawBufferPointer) in
            iw_preview(doc.paletteSession,UInt32(index),raw.bindMemory(to:UInt8.self).baseAddress,
                       .init(raw.count),UInt32(w),UInt32(h))
        }
        guard good, let provider = CGDataProvider(data: bytes as CFData),
              let space = CGColorSpace(name: CGColorSpace.sRGB),
              let cg = CGImage(width:w,height:h,bitsPerComponent:8,bitsPerPixel:32,bytesPerRow:w*4,
                               space:space,bitmapInfo:CGBitmapInfo(rawValue:CGImageAlphaInfo.noneSkipLast.rawValue),
                               provider:provider,decode:nil,shouldInterpolate:true,intent:.defaultIntent)
        else { return nil }
        return NSImage(cgImage:cg,size:size)
    }

    private static func allowReplaceStudies(_ doc:Drawing) -> Bool {
        guard doc.info(448) != 0 else { return true }
        let a=NSAlert()
        a.messageText=L10n.t("替換目前的明暗小稿？")
        a.informativeText=L10n.t("未插入畫布的加筆會遺失。")
        a.addButton(withTitle:L10n.t("取消"))
        a.addButton(withTitle:L10n.t("繼續"))
        return a.runModal() == .alertSecondButtonReturn
    }
    static func values(_ host: Studio){
        let doc=host.activeDrawing
        let sheet=NSAlert()
        sheet.messageText=L10n.t("明暗小稿")
        sheet.addButton(withTitle:L10n.t("從目前畫面"))
        sheet.addButton(withTitle:L10n.t("從空白開始"))
        sheet.addButton(withTitle:L10n.t("取消"))
        let answer=sheet.runModal()
        guard answer == .alertFirstButtonReturn || answer == .alertSecondButtonReturn,
              allowReplaceStudies(doc), doc === host.activeDrawing else {return}
        guard iw_action(doc.paletteSession,456,answer == .alertSecondButtonReturn ? 1:0) else {
            host.canvas.report(L10n.t("無法繪製構圖預覽"));return
        }
        compare(host)
    }
    private static func plan(_ host: Studio) {
        let box = NSView(frame: NSRect(x:0,y:0,width:450,height:68))
        let text = NSTextField(string: "")
        text.placeholderString = L10n.t("人物靠近鏡頭比出 V 字手勢，低角度、側逆光")
        text.frame = NSRect(x:0,y:36,width:450,height:26)
        let count = NSSegmentedControl(labels:[L10n.t("三張"),L10n.t("四張")],trackingMode:.selectOne,target:nil,action:nil)
        count.selectedSegment = 0
        count.frame = NSRect(x:0,y:0,width:150,height:26)
        box.addSubview(text)
        box.addSubview(count)
        let panel = dialog(L10n.t("構圖提案 · 本機規則"),box,L10n.t("比較構圖"))
        panel.window.initialFirstResponder = text
        guard panel.runModal() == .alertFirstButtonReturn else { return }
        let phrase = text.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
        guard !phrase.isEmpty else {return}
        let amount:Int32=count.selectedSegment == 1 ? 4 : 3
        regenerate(host,phrase:phrase,count:amount)
    }

    static func regenerate(_ host: Studio, phrase:String, count:Int32) {
        let input=phrase.trimmingCharacters(in:.whitespacesAndNewlines)
        guard !input.isEmpty,!input.utf8.contains(0) else {host.canvas.report(L10n.t("請輸入描述"));return}
        let document=host.activeDrawing
        guard allowReplaceStudies(document),host.activeDrawing === document else {return}
        guard makeCompositions(document,phrase:input,count:count) else {
            host.canvas.report(L10n.t("無法更新構圖，請檢查描述或候選"))
            return
        }
        host.refreshWorkspace()
        compare(host)
    }

    static func makeCompositions(_ document:Drawing,phrase:String,count:Int32)->Bool {
        let text=phrase.trimmingCharacters(in:.whitespacesAndNewlines)
        guard count==3 || count==4,!text.isEmpty,!text.utf8.contains(0) else {return false}
        return text.withCString {iw_command(document.paletteSession,430,count,$0)}
    }

    static func verifyCompositionRules(_ document:Drawing)->Bool {
        let version=document.revision,layers=document.layers
        guard !makeCompositions(document,phrase:" ",count:3),
              !makeCompositions(document,phrase:"人物",count:2) else {return false}
        let grid=Candidates(document,NSRect(x:0,y:0,width:680,height:360))
        for (phrase,count) in [("人物靠近鏡頭比出 V 字手勢，低角度、側逆光",3),("手を振る人物、ローアングル、逆光",4)] {
            guard makeCompositions(document,phrase:phrase,count:Int32(count)),
                  document.info(430)==count,document.info(456)==0,
                  grid.reload(),grid.images.count==count,
                  grid.images.allSatisfy({$0.size.width>0 && $0.size.height>0}),
                  document.revision==version,document.layers==layers,
                  iw_action(document.paletteSession,434,0),document.info(430)==0 else {return false}
        }
        return document.revision==version && document.layers==layers
    }

    private static func compare(_ host: Studio) {
        let doc = host.activeDrawing
        var selected = doc.info(442)
        var note = ""
        while doc === host.activeDrawing {
            let n = min(4,doc.info(430))
            guard n > 0 else { return }
            let controls = ValueTools(doc)
            let grid = controls.grid, view = controls.view
            let task = controls.task, phrase = controls.text
            phrase.stringValue=note
            guard grid.reload() else {host.canvas.report(L10n.t("無法繪製構圖預覽"));return}
            let valuesOnly=doc.info(456) != 0
            let heading=L10n.t("構圖候選 · 本機規則")
            let panel = dialog(valuesOnly ? L10n.t("明暗小稿") : heading,view)
            panel.window.initialFirstResponder = grid
            guard panel.runModal() == .alertFirstButtonReturn else { return }
            selected = grid.selected
            if task.indexOfSelectedItem >= 2 && !allowReplaceStudies(doc) { continue }
            note = phrase.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
            switch task.indexOfSelectedItem {
            case 0,1:
                let figure = !valuesOnly && task.indexOfSelectedItem == 0
                guard apply(host,figure ? 431:433,selected,L10n.t("插入構圖")) else {continue}
                if figure {host.openRig(true)}
                return
            case 2:
                guard apply(host,432,selected,L10n.t("更換光源")) else { return }
                selected = doc.info(442)
            case 3:
                if note.isEmpty { NSSound.beep(); continue }
                guard command(host,436,Int32(selected),note,L10n.t("調整候選")) else { return }
                note = ""
            default: return
            }
        }
    }

    struct ActionGroup: Decodable {
        let id, title: String
        let items: [ActionRow]
    }

    struct ActionRow: Decodable {
        let key, title, kind: String
        let op: UInt32
        let options: [String]?
        let min, max, initial: Int?
        let negative: Bool?
    }

    @MainActor private final class Finder: NSObject, NSTableViewDataSource, NSTableViewDelegate, NSSearchFieldDelegate {
        var all: [(String, () -> Void)] = []
        var filtered: [Int] = []
        let filter = NSSearchField(frame: NSRect(x: 0,y: 300,width: 450,height: 26))
        let table = NSTableView(frame: NSRect(x: 0,y: 0,width: 440,height: 292))
        func refresh() {
            let tokens = filter.stringValue.split(whereSeparator: { $0.isWhitespace }).map(String.init)
            filtered = all.indices.filter { i in tokens.allSatisfy { all[i].0.localizedStandardContains($0) } }
            table.reloadData()
            if !filtered.isEmpty {
                table.selectRowIndexes(IndexSet(integer: 0), byExtendingSelection: false)
                table.scrollRowToVisible(0)
            }
        }
        func controlTextDidChange(_ obj: Notification) { refresh() }
        func control(_ control: NSControl, textView: NSTextView, doCommandBy selector: Selector) -> Bool {
            if selector == #selector(NSResponder.insertNewline(_:)) {
                choose()
                return true
            }
            let step = selector == #selector(NSResponder.moveDown(_:)) ? 1 :
                selector == #selector(NSResponder.moveUp(_:)) ? -1 : 0
            guard step != 0, !filtered.isEmpty else { return false }
            let i = min(filtered.count - 1, max(0, table.selectedRow + step))
            table.selectRowIndexes(IndexSet(integer: i), byExtendingSelection: false)
            table.scrollRowToVisible(i)
            return true
        }
        @objc func choose() {
            if filtered.indices.contains(table.selectedRow) { NSApp.stopModal(withCode: .alertFirstButtonReturn) }
        }
        func numberOfRows(in tableView: NSTableView) -> Int { filtered.count }
        func tableView(_ tableView: NSTableView, viewFor tableColumn: NSTableColumn?, row: Int) -> NSView? {
            guard filtered.indices.contains(row) else { return nil }
            let title = NSTextField(labelWithString: all[filtered[row]].0)
            title.lineBreakMode = .byTruncatingMiddle
            title.toolTip = title.stringValue
            return title
        }
        func search(_ studio: Studio, _ groups: [ActionGroup]) {
            let title = L10n.t("搜尋指令")
            var installed = Set<String>()
            for group in groups {
                for row in group.items {
                    installed.insert(row.title)
                    all.append((group.title + "   ›   " + row.title, { MacTools.execute(studio, row) }))
                }
            }
            // Preserve menu validation for host-specific actions such as File dialogs.
            func collect(_ menu: NSMenu, _ parent: String) {
                for item in menu.items where !item.isHidden && !item.isSeparatorItem {
                    if let child = item.submenu {
                        collect(child, item.title)
                    } else if item.action != nil && (item.target === studio || item.target is Entry)
                                && item.title != title && installed.insert(item.title).inserted {
                        all.append((parent + "   ›   " + item.title, {
                            menu.update()
                            guard item.isEnabled, let index = menu.items.firstIndex(of: item) else { NSSound.beep();return }
                            menu.performActionForItem(at: index)
                        }))
                    }
                }
            }
            if let main = NSApp.mainMenu {
                for entry in main.items.dropFirst() { if let child = entry.submenu { collect(child, entry.title) } }
            }
            let view = NSView(frame: NSRect(x: 0,y: 0,width: 450,height: 328))
            filter.delegate = self
            filter.placeholderString = title
            filter.sendsSearchStringImmediately = true
            view.addSubview(filter)
            let scroll = NSScrollView(frame: NSRect(x: 0,y: 0,width: 450,height: 290))
            scroll.hasVerticalScroller = true
            table.headerView = nil
            table.style = .fullWidth
            table.rowHeight = 24
            table.target = self
            table.doubleAction = #selector(choose)
            table.delegate = self
            table.dataSource = self
            let column = NSTableColumn(identifier: NSUserInterfaceItemIdentifier("action"))
            column.width = 418
            table.addTableColumn(column)
            scroll.documentView = table
            view.addSubview(scroll)
            refresh()
            let alert = MacTools.dialog(title, view)
            alert.window.initialFirstResponder = filter
            guard alert.runModal() == .alertFirstButtonReturn,
                  filtered.indices.contains(table.selectedRow), !studio.canvas.interacting else { return }
            all[filtered[table.selectedRow]].1()
        }
    }

    private static func execute(_ host: Studio, _ a: ActionRow) {
        let doc = host.activeDrawing
        let current = doc.info(a.op)
        let title = a.title
        var value = 0
        switch a.kind {
        case "profile":
            let panel=NSOpenPanel()
            panel.title=title;panel.allowedFileTypes=["icc","icm"]
            panel.allowsMultipleSelection=false;panel.canChooseDirectories=false
            if panel.runModal() == .OK, let file=panel.url,file.isFileURL {
                if !command(host,a.op,0,file.path,title){host.canvas.report(L10n.t("請確認 ICC 色彩模式與檔案大小。"))}
            }
            return
        case "tool":
            host.chooseWorkspaceTool(a.op); return
        case "range":
            guard let lo = a.min, let hi = a.max, lo <= hi,
                let n = integer(title, lo...hi, min(hi,max(lo,a.initial ?? current))) else { return }
            value = a.negative == true ? -n : n
        case "page":
            page(host, a.op, title); return
        case "target":
            layerPicker(host, a.op, title); return
        case "text", "color":
            let initial = a.kind == "color" ? String(format:"#%06X",current & 0xffffff) :
                a.op == 200 ? doc.layerName(doc.active) : ""
            let box = NSTextField(string: initial)
            box.frame = NSRect(x:0,y:0,width:300,height:24)
            let alert = dialog(title, box)
            alert.window.initialFirstResponder = box
            guard alert.runModal() == .alertFirstButtonReturn else { return }
            let text = box.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
            if a.kind == "text" {
                if !text.isEmpty { command(host,a.op,0,text,title) }
                return
            }
            let rgb = text.hasPrefix("#") ? String(text.dropFirst()) : text
            guard rgb.count == 6, rgb.allSatisfy({$0.isHexDigit}), let c = Int(rgb,radix:16) else {
                host.canvas.report("#RRGGBB"); return
            }
            value = c
        case "confirm":
            let alert = NSAlert()
            alert.messageText = title
            alert.addButton(withTitle:L10n.t("取消"))
            alert.addButton(withTitle:title)
            guard alert.runModal() == .alertSecondButtonReturn else { return }
        case "ink":
            value = Int(gw_wheel_value(doc.paletteSession,1))
        case "choice":
            guard let items = a.options, !items.isEmpty else { return }
            let picker = NSPopUpButton(frame: NSRect(x: 0,y: 0,width: 310,height: 26),pullsDown:false)
            picker.addItems(withTitles:items)
            if items.indices.contains(current) { picker.selectItem(at:current) }
            guard dialog(title,picker).runModal() == .alertFirstButtonReturn else { return }
            value = picker.indexOfSelectedItem
        case "action": break
        default: return
        }
        if apply(host,a.op,value,title) {
            if a.op == 260 { host.chooseWorkspaceTool(0) }
            if a.op == 380 { host.chooseWorkspaceTool(5) }
        }
    }

    static func layerGroups(_ host:Studio,_ menu:NSMenu,_ groups:[ActionGroup],profiles:Bool=false) {
        let root=Menu(studio:host,menu:menu)
        root.divide()
        let allowed=profiles ? ["profile"] : ["multi","batch","style"]
        for group in groups where allowed.contains(group.id) {
            let list=root.group(group.title)
            for a in group.items { list.item(a.title) { studio in MacTools.execute(studio,a) } }
        }
    }

    static func find(_ host: Studio, _ groups: [ActionGroup]) {
        guard !host.canvas.interacting else { return }
        Finder().search(host,groups)
    }

    static func install(on studio: Studio, menu: NSMenu) {
        let root = Menu(studio:studio,menu:menu)
        let compose = root.group(L10n.t("構圖與打光"))
        compose.item(L10n.t("＋ 3D 人偶")) { host in host.openRig(false) }
        compose.item(L10n.t("明暗小稿")) { host in values(host) }
        compose.item(L10n.t("重新生成")) { host in plan(host) }
        compose.item(L10n.t("比較候選…"),enabled:{ $0.info(430) != 0 }) { host in compare(host) }
        compose.item(L10n.t("調整目前人偶"),enabled:{$0.info(1661) != 0 || $0.info(1660) != 0}) { host in
            let field=NSTextField(string:"")
            field.frame=NSRect(x:0,y:0,width:362,height:24)
            field.placeholderString=L10n.t("舉起雙手、只改成逆光…")
            let ask=dialog(L10n.t("調整目前人偶"),field)
            ask.window.initialFirstResponder=field
            if ask.runModal() == .alertFirstButtonReturn { host.adjustFigure(field.stringValue) }
        }
        compose.item(L10n.t("清空構圖候選"),enabled:{ $0.info(430) != 0 }) { host in
            if allowReplaceStudies(host.activeDrawing) { apply(host,434,0,L10n.t("清空構圖候選")) }
        }
        root.divide()
        drawMenus(root)
        let text = root.group(L10n.t("文字"))
        text.item(L10n.t("新增文字…")) { host in textDialog(host,edit:false) }
        text.item(L10n.t("編輯目前文字…"),enabled:{ $0.info(472) != 0 }) { host in textDialog(host,edit:true) }
        text.tool(29)
        text.tool(30)
        text.confirm(L10n.t("點陣化文字圖層"),472,L10n.t("點陣化後無法編輯原文。"),enabled:{ $0.info(472) != 0 })
        root.divide()
        paintMenus(root)
        root.divide()
        layoutMenus(root)
        root.divide()
        MacFiles.install(on:studio,menu:menu)
    }
}
