import AppKit
import CryptoKit

// The signed app and the offline weights travel in the same directory.
// Running the first prediction never reads a canvas or a global model path.
enum PoseRunner {

    private struct Catalog: Decodable {
        let weights: [[String]]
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
    private static let queue=DispatchQueue(label:"studio.irism.pose",qos:.userInitiated)
    private static func verify(_ dir:URL)->Bool{
        guard let weights=catalog?.weights, !weights.isEmpty else{return false}
        for pair in weights {
            guard pair.count==2, !pair[0].contains("/") else{return false}
            let file=pair[0], digest=pair[1]
            guard let input=try? FileHandle(forReadingFrom:dir.appendingPathComponent(file)) else{return false}
            defer {try? input.close()}
            var sha=SHA256()
            do {
                while let data=try input.read(upToCount:1<<20), !data.isEmpty {sha.update(data:data)}
            }catch{return false}
            guard sha.finalize().map({String(format:"%02x",$0)}).joined()==digest else{return false}
        }
        return true
    }
    @MainActor private static func location()->URL?{
        let local=Bundle.main.bundleURL.deletingLastPathComponent().appendingPathComponent("pose")
        var options=[local]
        if let path=UserDefaults.standard.string(forKey:"IrismPoseDir") {options.append(URL(fileURLWithPath:path))}
        if let found=options.first(where:{ FileManager.default.fileExists(atPath:$0.appendingPathComponent("motion.safetensors").path) }){return found}
        let prompt=NSOpenPanel()
        prompt.canChooseDirectories=true
        prompt.canChooseFiles=false
        prompt.message=L10n.t("選擇測試包的 pose 資料夾，取消則使用本機規則。")
        guard prompt.runModal() == .OK else{return nil}
        return prompt.url
    }

    @MainActor static func run(_ host:Studio,phrase:String,count:Int32,apply:@escaping @MainActor (Bool)->Void) {
        let source=host.activeDrawing
        guard !phrase.utf8.contains(0),
              phrase.withCString({ iw_command(source.paletteSession,439,count,$0) }) else {
            apply(false)
            return
        }
        let ticket=Int32(source.info(439))
        guard let folder=location() else {
            apply(iw_action(source.paletteSession,441,ticket))
            return
        }
        let sheet=NSAlert()
        sheet.messageText=L10n.t("正在計算姿勢")
        sheet.informativeText="MiniLM  ·  24 DDIM"
        sheet.addButton(withTitle:L10n.t("取消"))
        let progress=NSProgressIndicator(frame:NSRect(x:0,y:0,width:260,height:14))
        progress.isIndeterminate=true
        progress.startAnimation(nil)
        sheet.accessoryView=progress
        let parent=host.editorWindow
        sheet.beginSheetModal(for:parent) { response in
            if response == .alertFirstButtonReturn { _=iw_action(source.paletteSession,440,ticket) }
        }
        queue.async {
            let valid=verify(folder)
            let address:UInt=valid ? folder.path.withCString { dir in
                phrase.withCString { text in
                    UInt(bitPattern:iw_infer(dir,text,UInt64.random(in:1...2147483647)))
                }
            } : 0
            DispatchQueue.main.async {
                let ptr=UnsafeMutableRawPointer(bitPattern:address)
                let current=sheet.window.sheetParent === parent && host.activeDrawing === source &&
                    source.info(439) == Int(ticket)
                if sheet.window.sheetParent === parent { parent.endSheet(sheet.window) }
                _=iw_take_pose(current ? source.paletteSession : nil,ptr)
                guard current else {
                    _=iw_action(source.paletteSession,440,ticket)
                    return
                }
                if valid {UserDefaults.standard.set(folder.path,forKey:"IrismPoseDir")}
                else {UserDefaults.standard.removeObject(forKey:"IrismPoseDir")}
                apply(iw_action(source.paletteSession,441,ticket))
            }
        }
    }
}
