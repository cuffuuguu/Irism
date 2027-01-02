import AppKit
import Darwin
import UniformTypeIdentifiers

/// Only entries in this private store are candidates for retention.
private enum VersionStore {
    enum Kind: String { case saved, manual, recovery }
    struct Entry {
        let kind: Kind
        let title: String
        let url: URL
        let date: Date
        let bytes: Int64
    }

    static var folder: URL? {
        Drawing.Recovery.folder?.deletingLastPathComponent().appendingPathComponent("Versions", isDirectory: true)
    }

    static func newFile(in directory: URL, kind: Kind, title: String) throws -> URL {
        let fm = FileManager.default
        try fm.createDirectory(at: directory, withIntermediateDirectories: true,
                               attributes: [.posixPermissions: 0o700])
        guard try directory.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink != true else {
            throw CocoaError(.fileWriteNoPermission)
        }
        let base = (title as NSString).lastPathComponent as NSString
        let raw = base.pathExtension.lowercased() == "irsp" ? base.deletingPathExtension : base as String
        var name = ""
        for c in raw where c != ":" && !c.isNewline && c != "\t" {
            if name.utf8.count + String(c).utf8.count > 96 { break }
            name.append(c)
        }
        return directory.appendingPathComponent("\(kind.rawValue)-\(UUID().uuidString)-\(name).irsp")
    }

    static func entry(_ url: URL, recovery: Bool = false) -> Entry? {
        let extra = recovery && ["bak", "pending"].contains(url.pathExtension)
        let primary = extra ? url.deletingPathExtension() : url
        guard url.isFileURL, primary.pathExtension == "irsp",
              let props = try? url.resourceValues(forKeys: [.contentModificationDateKey, .fileSizeKey,
                                                              .isRegularFileKey, .isSymbolicLinkKey]),
              props.isRegularFile == true, props.isSymbolicLink != true,
              let date = props.contentModificationDate, let size = props.fileSize, size > 0 else { return nil }
        let stem = primary.deletingPathExtension().lastPathComponent
        let kind: Kind
        let title: String
        if recovery {
            guard UUID(uuidString: stem) != nil else { return nil }
            kind = .recovery
            title = String(stem.prefix(8)) + (extra ? " · " + url.pathExtension : "")
        } else {
            guard let split = stem.firstIndex(of: "-"),
                  let parsed = Kind(rawValue: String(stem[..<split])), parsed != .recovery else { return nil }
            let tail = stem[stem.index(after: split)...]
            guard UUID(uuidString: String(tail.prefix(36))) != nil,
                  tail.dropFirst(36).first == "-" else { return nil }
            kind = parsed
            title = String(tail.dropFirst(37))
        }
        return Entry(kind: kind, title: title, url: url, date: date, bytes: Int64(size))
    }

    static func list(in directory: URL?, recovery: Bool = false) -> [Entry] {
        guard let dir = directory,
              (try? dir.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) != true,
              let files = try? FileManager.default.contentsOfDirectory(at: dir,
                    includingPropertiesForKeys: [.contentModificationDateKey, .fileSizeKey, .isRegularFileKey,
                                                 .isSymbolicLinkKey], options: [.skipsHiddenFiles]) else { return [] }
        return files.compactMap { entry($0, recovery: recovery) }.sorted { $0.date > $1.date }
    }

    /// Run on Studio's serial writer only after the IRSP save has succeeded.
    /// Never hard-link the original or prune manual versions and recovery files.
    static func archive(_ source: URL, in directory: URL) throws {
        guard source.isFileURL, source.pathExtension.lowercased() == "irsp",
              let attrs = try? source.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]),
              attrs.isRegularFile == true, attrs.isSymbolicLink != true,
              let size = attrs.fileSize, size > 0 else { throw CocoaError(.fileReadCorruptFile) }
        let fm = FileManager.default
        let dest = try newFile(in: directory, kind: .saved, title: source.lastPathComponent)
        let temp = directory.appendingPathComponent(".\(UUID().uuidString).irsp")
        try fm.copyItem(at: source, to: temp)
        defer { try? fm.removeItem(at: temp) }
        let staged = try temp.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard staged.isRegularFile == true, staged.isSymbolicLink != true,
              staged.fileSize == size, fm.contentsEqual(atPath: source.path, andPath: temp.path) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        try fm.moveItem(at: temp, to: dest)
        let older = list(in: directory).filter { $0.kind == .saved && $0.url.lastPathComponent != dest.lastPathComponent }
        for (index, file) in older.enumerated() where !iw_recovery_archive(UInt32(clamping: index + 1), false, false) {
            guard file.url.standardizedFileURL != source.standardizedFileURL else { continue }
            try? fm.removeItem(at: file.url)
        }
    }
}

/// Conversion only produces copies. Export never resets the IRSP dirty flag.
@MainActor
enum MacFiles {
    private enum Command: Int {
        case importCopy, place, brushes
        case psd, psb, clip
        case png, jpeg, webp, tiff, keepVersion, browseVersions, photoPose, cmykTiff, cmykJpeg

        var title: String {
            switch self {
            case .importCopy: return L10n.t("開啟外部稿件副本…")
            case .place: return L10n.t("置入圖片為新圖層…")
            case .brushes: return L10n.t("匯入筆刷或筆刷組…")
            case .psd: return L10n.t("匯出 PSD 副本…")
            case .psb: return L10n.t("匯出 PSB 副本…")
            case .clip: return L10n.t("匯出 CLIP 副本…")
            case .png: return L10n.t("匯出透明 PNG…")
            case .jpeg: return L10n.t("匯出白底 JPEG…")
            case .webp: return L10n.t("匯出透明 WebP…")
            case .tiff: return L10n.t("匯出透明 TIFF…")
            case .cmykTiff: return L10n.t("匯出 CMYK TIFF…")
            case .cmykJpeg: return L10n.t("匯出 CMYK JPEG…")
            case .keepVersion: return L10n.t("保留目前版本")
            case .browseVersions: return L10n.t("瀏覽歷史版本…")
            case .photoPose: return L10n.t("透過照片設定姿勢…")
            }
        }
    }

    static func install(on studio: Studio, menu: NSMenu) {
        let group = NSMenu(title: L10n.t("檔案交換"))
        let parent = NSMenuItem(title: group.title, action: nil, keyEquivalent: "")
        parent.submenu = group
        menu.addItem(parent)
        func row(_ command: Command) {
            let item = group.addItem(withTitle: command.title,
                                     action: #selector(Studio.exchangeFile(_:)), keyEquivalent: "")
            item.tag = command.rawValue
            item.target = studio
        }
        row(.importCopy)
        row(.place)
        row(.photoPose)
        row(.brushes)
        group.addItem(.separator())
        row(.psd)
        row(.psb)
        if studio.activeDrawing.info(499) == 1 { row(.clip) }
        group.addItem(.separator())
        row(.png)
        row(.jpeg)
        row(.webp)
        row(.tiff)
        row(.cmykTiff)
        row(.cmykJpeg)
        group.addItem(.separator())
        row(.keepVersion)
        row(.browseVersions)
    }

    fileprivate static func run(on studio: Studio, item: NSMenuItem) {
        guard let command = Command(rawValue: item.tag) else { return }
        studio.canvas.finish()
        switch command {
        case .importCopy: openCopy(studio)
        case .place: place(studio)
        case .brushes: brushes(studio)
        case .psd: save(studio, format: 1, ext: "psd")
        case .psb: save(studio, format: 2, ext: "psb")
        case .clip: save(studio, format: 3, ext: "clip")
        case .png: save(studio, format: 4, ext: "png")
        case .jpeg: save(studio, format: 5, ext: "jpg")
        case .webp: save(studio, format: 6, ext: "webp")
        case .tiff: save(studio, format: 7, ext: "tiff")
        case .cmykTiff:save(studio,format:9,ext:"tiff")
        case .cmykJpeg:save(studio,format:10,ext:"jpg")
        case .keepVersion: keepVersion(studio)
        case .browseVersions: browseVersions(studio)
        case .photoPose: photoPose(studio)
        }
    }

    private static func problem(_ title: String, _ detail: String) {
        let panel = NSAlert()
        panel.messageText = title
        panel.informativeText = detail
        panel.runModal()
    }

    private static func accept(_ title: String, _ detail: String, action: String) -> Bool {
        let panel = NSAlert()
        panel.alertStyle = .warning
        panel.messageText = title
        panel.informativeText = detail
        panel.addButton(withTitle: L10n.t("取消"))
        panel.addButton(withTitle: action)
        return panel.runModal() == .alertSecondButtonReturn
    }

    private static func select(_ title: String, types: [String], message: String) -> URL? {
        let panel = NSOpenPanel()
        panel.title = title
        panel.message = message
        panel.allowsMultipleSelection = false
        panel.canChooseDirectories = false
        panel.allowedContentTypes = types.map { UTType(filenameExtension: $0) ?? .data }
        guard panel.runModal() == .OK, let url = panel.url else { return nil }
        guard url.isFileURL, types.contains(url.pathExtension.lowercased()),
              (try? url.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true else {
            problem(L10n.t("無法讀取此檔案"), L10n.t("請選擇可讀取的本機檔案。"))
            return nil
        }
        return url
    }

    private static func openCopy(_ studio: Studio) {
        let clip = studio.activeDrawing.info(499) == 1
        let types = ["psd","psb","procreate"] + (clip ? ["clip"] : [])
        let formats = clip ? "PSD、PSB、CLIP、Procreate" : "PSD、PSB、Procreate"
        guard let url = select(L10n.t("開啟外部稿件副本"), types: types,
                               message: formats + " \(L10n.t("轉換可能有損。請保留原稿。"))")
        else { return }
        openCopy(studio, url)
    }

    static func openCopy(_ studio: Studio, _ url: URL) {
        var flags: UInt32 = 0
        let handle = url.path.withCString { iw_import($0, false, &flags) }
        guard let next = Drawing(handle, name: url.deletingPathExtension().lastPathComponent + L10n.t("（轉換副本）")) else {
            problem(L10n.t("無法轉換這份稿件"), L10n.t("目前畫布已保留。檔案可能超出容量上限、已損毀或包含不支援的資料。"))
            return
        }
        var notes = ["\(next.width) × \(next.height) px · \(next.layers) \(L10n.t("層"))"]
        if flags & 4 != 0 {
            notes.append(L10n.t("只能取得縮圖，無法保留原始解析度及圖層。"))
        } else if flags & 2 != 0 {
            notes.append(L10n.t("只取得合成圖，無法保留原圖層。"))
        }
        if flags & 8 != 0 { notes.append(L10n.t("部分圖層、文字或蒙版可能點陣化或合併。")) }
        if flags & 16 != 0 { notes.append(L10n.t("色彩描述檔、精度或混合效果可能改變。")) }
        if flags & 32 != 0 { notes.append(L10n.t("部分內容可能遺失，請檢查畫布外的圖像。")) }
        notes.append(L10n.t("保留原稿，檢查轉換結果後請以 ⌘S 另存 IRSP。"))
        guard accept(L10n.t("開啟可能有損的副本？"), notes.joined(separator: "\n"), action: L10n.t("開啟副本")) else { return }
        studio.installImported(next)
    }

    static func place(_ studio: Studio) {
        guard let url = select(L10n.t("置入圖片為新圖層…"), types: ["png","jpg","jpeg","webp","tif","tiff"],
                               message: L10n.t("原始檔案不會改變。")) else { return }
        _ = placeImage(studio, url)
    }

    static func placeImage(_ studio: Studio, _ url: URL) -> Bool {
        guard !studio.canvas.interacting else { return false }
        let session = studio.activeDrawing.paletteSession
        guard url.path.withCString({ iw_place(session, $0) }) else {
            problem(L10n.t("無法置入圖片"), L10n.t("請確認圖片尺寸、圖層數和鎖定狀態。"))
            return false
        }
        studio.refreshWorkspace()
        return true
    }

    static func photoPose(_ studio: Studio) {
        let note = L10n.t("選擇單人照片，檔案上限 32 MiB。每邊 32 至 8,192 px，總面積不超過 1,600 萬像素。")
        guard let url = select(Command.photoPose.title, types: ["png","jpg","jpeg","webp","tif","tiff"], message: note) else { return }
        guard let size = try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize,
              (1...(32 * 1024 * 1024)).contains(size) else {
            problem(L10n.t("無法讀取此檔案"), note)
            return
        }
        PhotoPose.show(studio, url)
    }

    @discardableResult
    static func importModel(session: UnsafeMutableRawPointer, replace: Bool) -> Bool {
        guard iw_info(session, 700) != 0 else { return false }
        let prompt = replace ? L10n.t("替換所選模型") : L10n.t("匯入 3D 模型")
        let note = L10n.t("OBJ 或內嵌資料的未壓縮 GLB。僅匯入靜態網格，不含材質、貼圖或骨架。")
        guard let url = select(prompt, types: ["obj", "glb"], message: note) else { return false }
        guard let size = try? url.resourceValues(forKeys: [.fileSizeKey]).fileSize,
              (1...(8 * 1024 * 1024)).contains(size),
              url.path.withCString({ iw_command(session, 850, replace ? 1 : 0, $0) }) else {
            problem(L10n.t("無法匯入模型"), L10n.t("請確認格式與選取物件。上限為 8 MiB、32,768 個頂點及 49,152 個三角形。"))
            return false
        }
        return true
    }

    static func brushes(_ studio: Studio) {
        guard let url = select(L10n.t("匯入筆刷或筆刷組"),
                               types: ["irbrush","irbrushset","sut","abr","brush","brushset","png"],
                               message: L10n.t("加入筆刷庫，保留原有筆刷。外部格式僅支援部分設定。"))
        else { return }
        loadBrushFile(studio,url)
    }
    static func loadBrushFile(_ studio:Studio,_ url:URL) {
        let doc = studio.activeDrawing
        let before = doc.info(17)
        guard url.path.withCString({ iw_load_brushes(doc.paletteSession, $0) }) else {
            let reason: String
            switch doc.info(421) {
            case 2: reason = L10n.t("這份筆刷含有無法安全解碼的格式或設定。")
            case 3: reason = L10n.t("單檔上限 8 MiB，解壓後上限 16 MiB，每組最多 128 支。")
            default: reason = L10n.t("請確認檔案完整且可讀取。")
            }
            problem(L10n.t("未匯入筆刷"), reason + " \(L10n.t("原有筆刷已保留。"))")
            return
        }
        studio.reloadImportedBrushes(starting:before)
        if doc.info(421) == 1 {
            problem(L10n.t("部分筆刷無法完整轉換"),
                    "\(L10n.t("已載入")) \(doc.info(17) - before) \(L10n.t("支，"))\(doc.info(422)) \(L10n.t("支設定有差異，略過")) \(doc.info(423)) \(L10n.t("支。請先試畫。"))")
        }
    }

    nonisolated static func savedVersion(at url: URL) {
        do {
            guard let root = VersionStore.folder else { throw CocoaError(.fileWriteNoPermission) }
            try VersionStore.archive(url, in: root)
        } catch {
            DispatchQueue.main.async {
                problem(L10n.t("已另存 IRSP，但未能建立歷史版本"), L10n.t("請確認暫存空間與資料夾權限。"))
            }
        }
    }

    private static func keepVersion(_ studio: Studio) {
        let doc = studio.activeDrawing
        guard let root = VersionStore.folder, let copy = doc.snapshot() else {
            problem(L10n.t("無法建立副本"), L10n.t("請先完成目前操作。"))
            return
        }
        let title = doc.name
        studio.exportExtra {
            do {
                let dest = try VersionStore.newFile(in: root, kind: .manual, title: title)
                try copy.write(to: dest, png: false)
                return true
            } catch { return false }
        }
    }

    static func browseVersions(_ studio: Studio, recoveryOnly: Bool = false) {
        let archive = recoveryOnly ? [] : VersionStore.list(in: VersionStore.folder)
        let drafts = VersionStore.list(in: Drawing.Recovery.folder, recovery: true).filter { !studio.ownsDraft($0.url) }
        let items = (archive + drafts).sorted { $0.date > $1.date }
        let note = L10n.t("另存 IRSP 時會在本機保留最近 12 份自動版本。手動版本不會自動清除。開啟舊版時會建立副本。")
        guard !items.isEmpty else {
            if recoveryOnly { problem(L10n.t("沒有復原稿"), L10n.t("尚未產生復原檔案。")) }
            else { problem(L10n.t("尚無歷史版本"), note) }
            return
        }
        let panel = NSAlert()
        panel.messageText = recoveryOnly ? L10n.t("復原草稿") : L10n.t("歷史版本")
        panel.informativeText = note
        let picker = NSPopUpButton(frame: NSRect(x: 0, y: 0, width: 510, height: 28), pullsDown: false)
        picker.autoenablesItems = false
        for entry in items {
            let kind: String
            switch entry.kind {
            case .manual: kind = L10n.t("手動")
            case .saved: kind = L10n.t("自動")
            case .recovery: kind = L10n.t("復原草稿")
            }
            let date = DateFormatter.localizedString(from: entry.date, dateStyle: .short, timeStyle: .medium)
            let bytes = ByteCountFormatter.string(fromByteCount: entry.bytes, countStyle: .file)
            let line = "\(kind) · \(date) · \(bytes) · \(entry.title)"
            // Preserve distinct versions with identical titles and timestamps.
            picker.menu?.addItem(NSMenuItem(title: line, action: nil, keyEquivalent: ""))
        }
        picker.selectItem(at: 0)
        panel.accessoryView = picker
        panel.addButton(withTitle: L10n.t("開啟副本"))
        panel.addButton(withTitle: L10n.t("取消"))
        panel.addButton(withTitle: L10n.t("在 Finder 中顯示"))
        let result = panel.runModal()
        guard items.indices.contains(picker.indexOfSelectedItem) else { return }
        let item = items[picker.indexOfSelectedItem]
        if result == .alertThirdButtonReturn {
            NSWorkspace.shared.activateFileViewerSelecting([item.url])
            return
        }
        guard result == .alertFirstButtonReturn else { return }
        let chosen = URL(fileURLWithPath: item.url.path)
        guard let live = VersionStore.entry(chosen, recovery: item.kind == .recovery),
              live.date == item.date, live.bytes == item.bytes,
              let restored = restore(live) else {
            problem(L10n.t("無法開啟這份檔案"), L10n.t("此版本已變更、遺失或毀損。目前畫布已保留。"))
            return
        }
        studio.installImported(restored)
    }

    private static func restore(_ item: VersionStore.Entry) -> Drawing? {
        let title = item.title + L10n.t("（歷史副本）")
        if item.url.pathExtension == "irsp" {
            return Drawing(item.url.path.withCString { iw_restore($0, false) }, name: title)
        }
        // A complete .pending or .bak can survive a power loss during rotation.
        guard item.kind == .recovery, let file = try? FileHandle(forReadingFrom: item.url) else { return nil }
        defer { try? file.close() }
        guard (try? file.read(upToCount: 4)) == Data("IRSP".utf8) else { return nil }
        return Drawing(item.url.path.withCString { gw_open($0, false) }, name: title)
    }

    private static func save(_ studio: Studio, format: UInt32, ext: String) {
        let doc = studio.activeDrawing
        let type = [5: "JPEG", 6: "WebP",9:"CMYK TIFF",10:"CMYK JPEG"][Int(format)] ?? ext.uppercased()
        guard iw_can_write(doc.paletteSession, format) else {
            problem("\(L10n.t("目前無法匯出")) \(type)", L10n.t("請以 ⌘S 另存 IRSP 保留圖層。也可以將目前畫面匯出為 PNG。"))
            return
        }
        var warning = format >= 4
            ? L10n.t("只匯出目前頁的合成圖片，不保留可編輯圖層。請另外保留 IRSP 原稿。")
            : L10n.t("僅匯出目前頁，不含明暗稿等輔助層及 3D 參考層。特效、文字、向量或蒙版可能點陣化或合併，色彩與混合效果可能改變。請另外保留 IRSP 原稿。")
        if format == 9 || format == 10 { warning += "\n" + L10n.t("輸出目前頁的合併副本，透明區域將轉為白底。") }
        if format == 5 || format == 10 { warning += "\n" + L10n.t("JPEG 採有損壓縮，透明區域將轉為白色。") }
        guard accept("\(L10n.t("匯出")) \(type) \(L10n.t("副本？"))", warning, action: L10n.t("選擇位置")) else { return }
        let panel = NSSavePanel()
        panel.title = "\(L10n.t("匯出")) \(type) \(L10n.t("副本"))"
        panel.message = L10n.t("請使用新的檔名，無法覆寫既有檔案。")
        panel.allowedContentTypes = [UTType(filenameExtension: ext) ?? .data]
        panel.nameFieldStringValue = (doc.name as NSString).deletingPathExtension + L10n.t("-副本.") + ext
        guard panel.runModal() == .OK, let url = panel.url else { return }
        let chosen = url.pathExtension.lowercased()
        guard url.isFileURL, matches(format, chosen),
              !FileManager.default.fileExists(atPath: url.path) else {
            problem(L10n.t("無法使用此檔名"), "\(L10n.t("請另取一個未使用的檔名，副檔名為 ."))\(ext)。")
            return
        }
        guard doc === studio.activeDrawing, let copy = doc.snapshot() else {
            problem(L10n.t("無法建立副本"), L10n.t("請先完成目前操作。"))
            return
        }
        studio.exportExtra {
            writeNew(copy, to: url, format: format, ext: chosen)
        }
    }

    nonisolated private static func matches(_ format: UInt32, _ ext: String) -> Bool {
        switch format {
        case 1: return ext == "psd"
        case 2: return ext == "psb"
        case 3: return ext == "clip"
        case 4: return ext == "png"
        case 5,10: return ext == "jpg" || ext == "jpeg"
        case 6: return ext == "webp"
        case 7,9: return ext == "tif" || ext == "tiff"
        default: return false
        }
    }

    /// Export uses the same exclusive, same-volume publication rule as IRSP.
    /// No destination is removed, even if it appeared after the save panel.
    nonisolated static func writeNew(_ copy: Drawing.Copy, to url: URL, format: UInt32, ext: String) -> Bool {
        let fm = FileManager.default
        guard url.isFileURL, url.pathExtension.lowercased() == ext,
              matches(format, ext),
              !fm.fileExists(atPath: url.path) else { return false }
        let temp = url.deletingLastPathComponent().appendingPathComponent(".irism-" + UUID().uuidString)
        do {
            try fm.createDirectory(at: temp, withIntermediateDirectories: false,
                                   attributes: [.posixPermissions: 0o700])
        } catch {
            return false
        }
        defer { try? fm.removeItem(at: temp) }
        let file = temp.appendingPathComponent("copy." + ext)
        guard let detached = copy.take(),
              file.path.withCString({ iw_export(detached, $0, format) }) else { return false }
        return file.withUnsafeFileSystemRepresentation { src in
            url.withUnsafeFileSystemRepresentation { dst in
                guard let src = src, let dst = dst else { return false }
                return renamex_np(src, dst, UInt32(RENAME_EXCL)) == 0
            }
        }
    }

    /// Exercise the real copying and import paths without invoking native panels.
    static func smoke(in folder: URL) throws {
        func check(_ ok: Bool, line: Int = #line) throws {
            if !ok { throw NSError(domain: "IrismExchangeSmoke", code: line) }
        }
        let fm = FileManager.default
        let test = folder.appendingPathComponent(UUID().uuidString, isDirectory: true)
        try fm.createDirectory(at: test, withIntermediateDirectories: false)
        defer { try? fm.removeItem(at: test) }
        guard let d = Drawing.blank(64, 48, 2) else { throw CocoaError(.coderInvalidValue) }
        for (index, rgb) in [UInt32(0x14639b), 0x1050c8].enumerated() {
            if d.active != index { try check(d.perform(.select, layer: index)) }
            try check(gw_wheel_set(d.paletteSession, 0, rgb))
            try check(d.edit(.all) && d.edit(.fill) && d.edit(.deselect))
        }
        guard let pixels = d.pixels(), let image = d.snapshot() else { throw CocoaError(.fileWriteUnknown) }
        let png = test.appendingPathComponent("測試.png")
        try image.write(to: png, png: true)
        try check(png.path.withCString { iw_place(d.paletteSession, $0) })
        try check(d.layers == 3 && d.perform(.undo) && d.layers == 2 && d.pixels() == pixels)
        let formats = d.info(499) == 1 ? ["psd", "psb", "clip"] : ["psd", "psb"]
        for (index, ext) in formats.enumerated() {
            let format = UInt32(index + 1)
            let url = test.appendingPathComponent("副本." + ext)
            try check(iw_can_write(d.paletteSession, format))
            guard let copy = d.snapshot(), let duplicate = d.snapshot() else { throw CocoaError(.fileWriteUnknown) }
            try check(writeNew(copy, to: url, format: format, ext: ext))
            let saved = try Data(contentsOf: url)
            try check(!writeNew(duplicate, to: url, format: format, ext: ext))
            try check(try Data(contentsOf: url) == saved)
            var flags: UInt32 = 0
            let loaded = url.path.withCString { iw_import($0, false, &flags) }
            guard let reopened = Drawing(loaded, name: url.lastPathComponent) else {
                throw CocoaError(.fileReadCorruptFile)
            }
            try check(flags & 7 == 1 && reopened.layers == 2 && reopened.pixels() == pixels)
            print("PASS  Exchange \(ext), two layers, no overwrite")
        }
        for (offset, ext) in ["png", "jpg", "webp", "tiff"].enumerated() {
            let format = UInt32(offset + 4)
            let url = test.appendingPathComponent("render." + ext)
            try check(iw_can_write(d.paletteSession, format))
            guard let snapshot = d.snapshot(), let duplicate = d.snapshot() else { throw CocoaError(.fileWriteUnknown) }
            try check(writeNew(snapshot, to: url, format: format, ext: ext))
            let data = try Data(contentsOf: url)
            try check(data.count > 12)
            switch format {
            case 4: try check(data.starts(with: [0x89, 0x50, 0x4e, 0x47]))
            case 5: try check(data.starts(with: [0xff, 0xd8, 0xff]))
            case 6:
                try check(data.starts(with: "RIFF".utf8) && data.dropFirst(8).starts(with: "WEBP".utf8))
            default:
                try check(data.starts(with: [0x49, 0x49, 42, 0]) || data.starts(with: [0x4d, 0x4d, 0, 42]))
            }
            try check(!writeNew(duplicate, to: url, format: format, ext: ext))
            try check(try Data(contentsOf: url) == data)
        }
        print("PASS  PNG, JPEG, WebP, TIFF signatures, no overwrite")

        let store = test.appendingPathComponent("Versions", isDirectory: true)
        let original = test.appendingPathComponent("source.irsp")
        let manual = try VersionStore.newFile(in: store, kind: .manual, title: "draft")
        guard let first = d.snapshot(), let second = d.snapshot() else { throw CocoaError(.fileWriteUnknown) }
        try first.write(to: original, png: false)
        try second.write(to: manual, png: false)
        let existing = store.appendingPathComponent("unmanaged.irsp")
        try fm.copyItem(at: original, to: existing)
        let originalBytes = try Data(contentsOf: original)
        for _ in 0..<13 { try VersionStore.archive(original, in: store) }
        let rows = VersionStore.list(in: store)
        try check(rows.filter { $0.kind == .saved }.count == 12 && rows.count == 13)
        try check(rows.contains { $0.kind == .manual && $0.title == "draft" })
        try check(try Data(contentsOf: original) == originalBytes)
        try check(try Data(contentsOf: existing) == originalBytes)
        guard let previous = rows.first(where: { $0.kind == .saved }),
              let reopened = Drawing.load(previous.url), let saved = Drawing.load(manual) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        try check(reopened.layers == 2 && reopened.pixels() == pixels && saved.pixels() == pixels)
        print("PASS  Version retention, reopen manual and automatic IRSP, keep originals")

        guard let recoveryDoc = Drawing.blank(48, 48, 1) else { throw CocoaError(.coderInvalidValue) }
        let record = OpenDrawing(recoveryDoc, recover: false)
        record.enableRecovery(in: test)
        guard let r = record.recovery, let slot = record.slot else { throw CocoaError(.fileWriteUnknown) }
        let sessionA = recoveryDoc.paletteSession
        try check(iw_recovery_state(r, sessionA) == 0 && iw_recovery_state(r, d.paletteSession) == 32)
        try check(recoveryDoc.begin(5, 5, 0.8))
        try check(iw_recovery_begin(r, sessionA, true) == 0)
        recoveryDoc.move(32, 30, 0.8)
        try check(recoveryDoc.perform(.end))
        let ticket = iw_recovery_begin(r, sessionA, true)
        try check(ticket > 0 && iw_recovery_begin(r, sessionA, true) == 0)
        guard let snap = recoveryDoc.snapshot() else { throw CocoaError(.fileWriteUnknown) }
        let status = try snap.writeRecovery(in: slot)
        try check(status == 1 && iw_recovery_finish(r, ticket, status))
        try check(!iw_recovery_finish(r, ticket, status) && iw_recovery_state(r, sessionA) == 0)
        try check(recoveryDoc.dirty && iw_recovery_delay(r, sessionA) == UInt32.max)
        try fm.copyItem(at: slot.url, to: slot.url.appendingPathExtension("pending"))
        let drafts = VersionStore.list(in: test, recovery: true)
        try check(drafts.count == 2)
        for draft in drafts { try check(restore(draft)?.pixels() == recoveryDoc.pixels()) }
        slot.discard()
        try check(VersionStore.list(in: test, recovery: true).isEmpty)
        print("PASS  Recovery ownership, duplicate tickets, parked strokes and pending IRSP")

        guard let scene = Drawing.blank(720, 620, 1) else { throw CocoaError(.coderInvalidValue) }
        let mesh = test.appendingPathComponent("tetrahedron.obj")
        let obj = "v -1 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 -1\nf 1 2 3\nf 2 4 3\nf 4 1 3\nf 1 4 2\n"
        try Data(obj.utf8).write(to: mesh, options: .withoutOverwriting)
        let session = scene.paletteSession
        try check(iw_action(session, 700, 0))
        let before = scene.info(852)
        try check(mesh.path.withCString { iw_command(session, 850, 0, $0) })
        try check(scene.info(852) == before + 1 && scene.info(857) == 1 && scene.info(858) == 4)
        try check(!png.path.withCString { iw_command(session, 850, 1, $0) })
        try check(scene.info(858) == 4 && iw_action(session, 703, 0) && !scene.dirty)
        print("PASS  OBJ import, invalid replacement refused, draft discarded")
    }
}

extension Studio {
    @objc fileprivate func exchangeFile(_ item: NSMenuItem) {
        MacFiles.run(on: self, item: item)
    }
}
