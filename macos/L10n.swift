import AppKit
enum L10n {
    private static let names = ["繁體中文","日本語","English","简体中文","한국어"]
    private static let defaultsKey = "IrismLabLanguage"
    static let current: Int = {
        if let s = ProcessInfo.processInfo.environment["IRISM_LANG"], let n=Int(s), names.indices.contains(n) { return n }
        if let n = UserDefaults.standard.object(forKey: defaultsKey) as? Int, names.indices.contains(n) {return n}
        let code = Locale.preferredLanguages.first?.lowercased() ?? "en"
        if code.hasPrefix("ja") {return 1}
        if code.hasPrefix("ko") {return 4}
        if code.hasPrefix("zh") {return code.contains("hans") || code.contains("-cn") || code.contains("-sg") ? 3 : 0}
        return 2
    }()
    private static let table: [String:[String]] = {
        guard let path=Bundle.main.url(forResource:"lab-ui",withExtension:"tsv") ??
            ProcessInfo.processInfo.environment["IRISM_DICTIONARY"].map({URL(fileURLWithPath:$0)}),
            let content=try? String(contentsOf:path,encoding:.utf8) else {return [:]}
        var dict=[String:[String]]()
        for row in content.split(whereSeparator:\.isNewline) {
            let parts=row.split(separator:"\t",omittingEmptySubsequences:false).map(String.init)
            if parts.count==5 {dict[parts[0]]=parts}
        }
        return dict
    }()
    static func lookup(_ i:Int,_ key:String)->String {
        guard i>0 && i<5 else{return key}
        let term=key.trimmingCharacters(in:.whitespacesAndNewlines)
        guard !term.isEmpty,let v=table[term]?[i],!v.isEmpty else{return key}
        return key.replacingOccurrences(of:term,with:v)
    }
    static func t(_ key:String)->String { lookup(current,key) }
    @MainActor static func choose() {
        let alert=NSAlert()
        alert.messageText=names[current]
        alert.informativeText=["下次開啟時套用。","次回の起動時に反映されます。","Applies on next launch.","下次启动时生效。","다음 실행 시 적용됩니다."][current]
        let picker=NSPopUpButton(frame:NSRect(x:0,y:0,width:220,height:26),pullsDown:false)
        picker.addItems(withTitles:names)
        picker.selectItem(at:current)
        alert.accessoryView=picker
        alert.addButton(withTitle:"OK")
        alert.addButton(withTitle:["取消","キャンセル","Cancel","取消","취소"][current])
        if alert.runModal() == .alertFirstButtonReturn {
            UserDefaults.standard.set(picker.indexOfSelectedItem,forKey:defaultsKey)
        }
    }
}
