import AppKit

@main
struct IrismMac {
    @MainActor static func main() {
        if CommandLine.arguments.count == 3, CommandLine.arguments[1] == "--smoke" {
            do {
                let folder = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
                try smoke(in: folder)
                print("PASS  Mac bridge, 16 brushes, layer edits, selection, move, light palette, dirty frame, pressure, history, recovery, IRSP, PNG, no overwrite")
                return
            } catch {
                fputs("Smoke test failed: \(error)\n", stderr)
                exit(1)
            }
        }
        let app = NSApplication.shared
        app.setActivationPolicy(.regular)
        guard let doc = Drawing.blank(1800, 1800, 1) else { exit(1) }
        let studio = Studio(document: doc)
        app.delegate = studio
        withExtendedLifetime(studio) { app.run() }
    }

    // Run the production code path on an isolated synthetic document.
    @MainActor private static func smoke(in folder: URL) throws {
        func check(_ condition: Bool, line: Int = #line) throws {
            if !condition { throw NSError(domain: "IrismMacSmoke", code: line) }
        }
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: false)
        try workspaceSmoke(in: folder)
        try MacFiles.smoke(in: folder)
        let checked = folder.appendingPathComponent("shared-document.irsp")
        guard let fresh = Drawing.blank(48,48,1), let initial = fresh.snapshot() else {
            throw CocoaError(.fileWriteUnknown)
        }
        let first = try initial.writeChecked(.init(checked))
        guard let second = Drawing.load(checked, forEditing: true), let stale = second.destination else {
            throw CocoaError(.fileReadCorruptFile)
        }
        try check(fresh.begin(16,16,1))
        try check(fresh.perform(.end))
        guard let update = fresh.snapshot() else { throw CocoaError(.fileWriteUnknown) }
        let next = try update.writeChecked(first)
        try check(!next.conflict && next.url.path == checked.path)
        try check(second.begin(32,32,1))
        try check(second.perform(.end))
        guard let competing = second.snapshot() else { throw CocoaError(.fileWriteUnknown) }
        let copyURL = try competing.writeChecked(stale)
        try check(copyURL.conflict && copyURL.url.path != checked.path)
        try check(Drawing.load(checked)?.pixels() == fresh.pixels())
        try check(Drawing.load(copyURL.url)?.pixels() == second.pixels())
        print("PASS  concurrent IRSP drafts keep both edits")
        let irsp = folder.appendingPathComponent("筆跡.irsp")
        let png = folder.appendingPathComponent("試筆.png")
        guard let d = Drawing.blank(240, 150, 3) else { throw CocoaError(.coderInvalidValue) }
        try check(!d.dirty && d.layers == 3 && d.width == 240 && d.height == 150)
        let model = SpectrumModel()
        try check(PenTrial.selfCheck())
        model.attach(initial: 0xe77d46, session: { d.paletteSession }) { rgb, _, _ in d.rgb = rgb }
        try check(model.image?.width == Int(SpectrumModel.side) && d.rgb == 0xe77d46)
        model.tint(0)
        try check(d.rgb != 0xe77d46)
        model.tint(2)
        try check(d.rgb == 0xe77d46)
        model.toggleLock()
        let l = model.level
        model.choose(0x2362ab)
        try check(model.level == l && !d.dirty && !d.canUndo)
        model.toggleLock()
        let before = d.rgb
        model.move(light: true, point: CGPoint(x: 10, y: 8), size: CGSize(width: 120, height: 20))
        try check(d.rgb != before)
        model.finish(true)
        try check(d.rgb == before)
        try check(gw_pressure(0.25,1) == 0.5 && gw_pressure(0.25,2) == 0.0625)
        try check(d.perform(.select, layer: 1) && d.active == 1)
        let blank = d.pixels()
        d.rgb = 0x137560
        d.size = 25
        try check(d.begin(18, 40, 0.14))
        try check(d.snapshot() == nil && !d.perform(.select, layer: 2))
        for i in 1...185 { d.move(18 + Float(i), 40, 0.14 + 0.0045 * Float(i)) }
        try check(d.perform(.end))
        guard let painted = d.pixels() else { throw CocoaError(.coderInvalidValue) }
        try check(painted != blank && !d.limitHit)
        func colored(_ x: Int, _ y: Int) -> Bool {
            let p = 4 * (y * d.width + x)
            return painted[p] < 250 || painted[p + 1] < 250 || painted[p + 2] < 250
        }
        try check(colored(188, 40))
        let thin = (0..<d.height).filter { colored(35, $0) }.count
        let thick = (0..<d.height).filter { colored(180, $0) }.count
        try check(thin > 0 && thick > thin)
        try check(d.canUndo && d.perform(.undo) && d.pixels() == blank)
        try check(d.canRedo && d.perform(.redo) && d.pixels() == painted)
        try check(d.perform(.toggle) && !d.visible && d.pixels() == blank)
        try check(!d.begin(30, 20, 1))
        try check(d.perform(.toggle) && d.visible && d.pixels() == painted)
        try check(d.begin(90, 40, 1, inverted: true))
        d.move(133, 40, 1)
        try check(d.perform(.cancel) && d.pixels() == painted)
        guard let project = d.snapshot(), let image = d.snapshot() else { throw CocoaError(.fileWriteUnknown) }
        try project.write(to: irsp, png: false)
        let duplicate = folder.appendingPathComponent("duplicate.irsp")
        do {
            try project.write(to: duplicate, png: false)
            try check(false)
        } catch let error as CocoaError where error.code == .fileWriteUnknown {
            try check(!FileManager.default.fileExists(atPath: duplicate.path))
        }
        d.saved(project, at: irsp)
        try check(!d.dirty)
        try image.write(to: png, png: true)
        guard let reopened = Drawing.load(irsp), let picture = Drawing.load(png) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        try check(reopened.layers == d.layers && reopened.active == d.active && reopened.visible)
        try check(reopened.pixels() == painted && picture.pixels() == painted)
        let saved = try Data(contentsOf: irsp)
        guard let replacement = Drawing.blank(48, 48, 1)?.snapshot() else { throw CocoaError(.fileWriteUnknown) }
        do {
            try replacement.write(to: irsp, png: false)
            try check(false)
        } catch let error as CocoaError where error.code == .fileWriteFileExists {
            try check(try Data(contentsOf: irsp) == saved)
        }
    }

    @MainActor private static func workspaceSmoke(in folder: URL) throws {
        func check(_ ok: Bool, line: Int = #line) throws {
            if !ok { throw NSError(domain: "IrismWorkspaceSmoke", code: line) }
        }
        guard let d = Drawing.blank(180, 108, 1), let slot = Drawing.Recovery(in: folder) else {
            throw CocoaError(.fileWriteUnknown)
        }
        defer { slot.discard() }
        let blank = d.displayPixels()
        try check(blank != nil && blank == d.pixels())
        try check(d.edit(.add) && d.layers == 2 && d.active == 1 && !d.layerTitle(1).isEmpty)
        try check(d.edit(.opacity, 143) && d.info(10) == 143)
        try check(d.edit(.opacity, 255) && d.edit(.reference) && d.info(13) == 1)
        try check(d.edit(.lock) && !d.edit(.remove) && d.edit(.lock))
        try check(d.edit(.duplicate) && d.edit(.down) && d.edit(.up) && d.edit(.remove))
        try check(d.layers == 2 && d.perform(.select, layer: 0))
        try check(d.perform(.select, layer: 1))
        let a = CGPoint(x: 14, y: 24), b = CGPoint(x: 50, y: 70)
        try check(d.gesture(.rectangle, .begin, a) && d.gesture(.rectangle, .commit, b))
        try check(d.hasSelection && d.selectionMask() != nil && d.edit(.fill))
        let filled = d.displayPixels()
        try check(filled != nil && filled != blank && filled == d.pixels())
        try check(d.gesture(.translate, .begin, a) && d.gesture(.translate, .commit, b))
        try check(d.displayPixels() != filled && d.perform(.undo) && d.displayPixels() == filled)
        _ = d.edit(.deselect)
        try check(!d.hasSelection && d.selectionMask() == nil)
        let colors = SpectrumModel()
        colors.attach(initial: 0x8e4122, session: { d.paletteSession }) { rgb, _, _ in d.rgb = rgb }
        colors.setLighting(50, 0xcdeeff)
        try check(colors.lights[0] == 0xcdeeff && colors.study[0] == 0x8e4122)
        colors.setLighting(55, 1)
        try check(colors.display == colors.study[1] && colors.study[0] == 0x8e4122)
        for id: UInt32 in 10...19 {
            d.setBrush(id)
            d.size = Float(d.info(490 + id))
            try check(d.size > 0 && d.begin(5, 88, 0.55))
            for i in 1...56 { d.move(5 + Float(i * 3), 88, 0.8) }
            try check(d.perform(.end))
            try check(d.displayPixels() == d.pixels())
            try check(d.perform(.undo) && d.displayPixels() == filled)
        }
        guard let copy = d.snapshot() else { throw CocoaError(.fileWriteUnknown) }
        try copy.checkpoint(in: slot)
        try check(Drawing.load(slot.url)?.pixels() == filled)
    }
}
