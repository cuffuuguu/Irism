import AppKit
import UniformTypeIdentifiers

@MainActor
private final class PaletteSurface:NSView {
    weak var document:Drawing?
    var mode=0
    var pick:((UInt32)->Void)?
    var padPicked:(()->Void)?
    var image:CGImage?
    private var tracking=false
    override var isFlipped:Bool {true}
    override func draw(_ dirtyRect:NSRect) {
        InkDesk.field.setFill()
        NSBezierPath(rect:bounds).fill()
        guard let d=document else {return}
        if mode==2 {
            guard let image,let c=NSGraphicsContext.current?.cgContext else {return}
            c.saveGState()
            c.translateBy(x:0,y:bounds.height)
            c.scaleBy(x:1,y:-1)
            c.draw(image,in:bounds)
            c.restoreGState()
            return
        }
        let w=bounds.width/9,h=bounds.height/9
        for i in 0..<81 {
            let rgb=d.info(UInt32((mode==0 ? 2200:2300)+i))
            let cell=NSRect(x:CGFloat(i%9)*w,y:CGFloat(i/9)*h,width:w,height:h)
            InkDesk.rgb(rgb).setFill()
            NSBezierPath(rect:cell.insetBy(dx:0.7,dy:0.7)).fill()
            if rgb==Int(d.colours.display) {
                NSColor.white.setStroke()
                let line=NSBezierPath(rect:cell.insetBy(dx:2,dy:2))
                line.lineWidth=2;line.stroke()
            }
        }
    }
    func refresh() {
        defer {needsDisplay=true}
        image=nil
        guard mode==2,let doc=document else {return}
        var data=Data(count:384*384*4)
        let ok=data.withUnsafeMutableBytes { (b:UnsafeMutableRawBufferPointer) in
            iw_mix_rgba(doc.paletteSession,b.bindMemory(to:UInt8.self).baseAddress,.init(b.count))
        }
        guard ok,let space=CGColorSpace(name:CGColorSpace.sRGB),let src=CGDataProvider(data:data as CFData) else {return}
        image=CGImage(width:384,height:384,bitsPerComponent:8,bitsPerPixel:32,bytesPerRow:384*4,space:space,
                      bitmapInfo:CGBitmapInfo(rawValue:CGImageAlphaInfo.last.rawValue),provider:src,
                      decode:nil,shouldInterpolate:false,intent:.defaultIntent)
    }
    func cancel() {
        if tracking,let d=document {_=iw_gesture(d.paletteSession,31,3,0,0)}
        tracking=false
        refresh()
    }
    func input(_ phase:UInt32,point:CGPoint) {
        guard let d=document else {return}
        if mode<2 {
            guard phase==0,bounds.contains(point) else {return}
            let n=min(8,Int(point.y*9/bounds.height))*9+min(8,Int(point.x*9/bounds.width))
            pick?(UInt32(d.info(UInt32((mode==0 ? 2200:2300)+n))))
            needsDisplay=true
            return
        }
        guard phase==0 || tracking else {return}
        let x=Float(max(0,min(383,point.x*384/bounds.width)))
        let y=Float(max(0,min(383,point.y*384/bounds.height)))
        let ok=iw_gesture(d.paletteSession,31,phase,x,y)
        tracking=ok && phase<2
        if ok && phase==2 && d.info(2123)==2 {padPicked?()}
        refresh()
    }
    override func mouseDown(with e:NSEvent) {input(0,point:convert(e.locationInWindow,from:nil))}
    override func mouseDragged(with e:NSEvent) {input(1,point:convert(e.locationInWindow,from:nil))}
    override func mouseUp(with e:NSEvent) {input(2,point:convert(e.locationInWindow,from:nil))}
    override func cancelOperation(_ sender:Any?) {cancel()}
}

@MainActor
private final class PaletteLab:NSObject,NSWindowDelegate {
    weak var host:Studio?
    var save:(()->Void)?
    private let panel=NSPanel(contentRect:NSRect(x:0,y:0,width:410,height:494),
                              styleMask:[.titled,.closable,.utilityWindow],backing:.buffered,defer:false)
    private let view=PaletteSurface()
    private let modes=NSSegmentedControl(labels:["中間色","近似色","色彩混合"].map{L10n.t($0)},trackingMode:.selectOne,target:nil,action:nil)
    private let axis=NSPopUpButton(frame:.zero,pullsDown:false),range=NSPopUpButton(frame:.zero,pullsDown:false)
    private let pen=NSPopUpButton(frame:.zero,pullsDown:false)
    private let width=NSSlider(value:24,minValue:4,maxValue:128,target:nil,action:nil)
    private var wells=[NSColorWell](),pad=[NSControl]()
    private let note=NSTextField(labelWithString:"")
    override init() {
        super.init()
        panel.delegate=self;panel.isReleasedWhenClosed=false;panel.isFloatingPanel=true
        panel.appearance=NSAppearance(named:.darkAqua)
        panel.center()
        view.frame=NSRect(x:13,y:66,width:384,height:384)
        panel.contentView?.addSubview(view)
        view.pick={ [weak self] in self?.host?.sampleReference($0) }
        view.padPicked={ [weak self] in self?.host?.refreshInk(picked:true) }
        func add(_ c:NSControl,_ x:CGFloat,_ y:CGFloat,_ w:CGFloat,_ tag:Int) {
            c.frame=NSRect(x:x,y:y,width:w,height:26)
            c.target=self;c.action = #selector(change(_:));c.tag=tag
            panel.contentView?.addSubview(c)
        }
        add(modes,11,458,388,0)
        for i in 0..<4 {
            let well=NSColorWell()
            add(well,14+CGFloat(i)*97,29,90,2110+i)
            well.toolTip=["↖","↗","↙","↘"][i]
            wells.append(well)
        }
        axis.addItems(withTitles:["H × V","H × S","S × V"])
        range.addItems(withTitles:["小","中","大"].map{L10n.t($0)})
        add(axis,13,29,189,2114);add(range,207,29,190,2115)
        pen.addItems(withTitles:["畫筆","混合","取色"].map{L10n.t($0)})
        add(pen,10,30,128,2123);add(width,143,30,181,2124)
        note.font = .monospacedDigitSystemFont(ofSize:11,weight:.regular)
        note.frame=NSRect(x:331,y:33,width:66,height:20);panel.contentView?.addSubview(note)
        for (i,title) in ["清除","復原","重做"].enumerated() {
            let button=NSButton(title:L10n.t(title),target:nil,action:nil)
            button.bezelStyle = .rounded
            add(button,10+CGFloat(i)*130,3,130,2120+i)
            pad.append(button)
        }
        pad.append(pen);pad.append(width)
    }
    func show(_ host:Studio,mode:Int) {
        self.host=host
        view.cancel()
        modes.selectedSegment=mode
        sync()
        panel.makeKeyAndOrderFront(nil)
    }
    func syncIfOpen() {if panel.isVisible {sync()}}
    func sync() {
        guard let d=host?.activeDrawing else {return}
        if view.document !== d {view.cancel();view.document=d}
        view.mode=modes.selectedSegment
        panel.title=modes.label(forSegment:view.mode) ?? ""
        for well in wells {
            well.isHidden=view.mode != 0
            if !well.isHidden {well.color=InkDesk.rgb(d.info(UInt32(well.tag)))}
        }
        axis.isHidden=view.mode != 1;range.isHidden=axis.isHidden
        axis.selectItem(at:min(2,d.info(2114)));range.selectItem(at:min(2,d.info(2115)))
        for c in pad {c.isHidden=view.mode != 2}
        pen.selectItem(at:min(2,d.info(2123)));width.integerValue=d.info(2124)
        note.isHidden=view.mode != 2;note.stringValue="\(width.integerValue) px"
        view.refresh()
    }
    @objc private func change(_ c:NSControl) {
        guard let host,!host.canvas.interacting else {return}
        if c.tag==0 {view.cancel();sync();return}
        var value=0
        if let popup=c as? NSPopUpButton {value=popup.indexOfSelectedItem}
        else if let well=c as? NSColorWell,let rgb=well.color.usingColorSpace(.sRGB) {
            func b(_ n:CGFloat)->Int {Int((min(1,max(0,n))*255).rounded())}
            value=b(rgb.redComponent)<<16 | b(rgb.greenComponent)<<8 | b(rgb.blueComponent)
        } else if c===width {value=width.integerValue}
        let ok=iw_action(host.activeDrawing.paletteSession,UInt32(c.tag),Int32(value))
        if ok {save?()}
        sync()
    }
    func windowWillClose(_ notification:Notification) {view.cancel();view.document=nil;view.image=nil}
    func windowDidResignKey(_ notification:Notification) {view.cancel()}
}

@MainActor
final class IllustrationTools:NSObject {
    private weak var host:Studio?
    private var lab:PaletteLab?
    private static let keys="Irism.artistLibrary.1",memoryKey="Irism.memoryMiB.1",atlasKey="Irism.atlas.1"
    private var persistent=false
    private lazy var downloader:AtlasDownload={
        let sheet=AtlasDownload()
        sheet.onLoad={ [weak self] folder in
            guard let self,let host=self.host else {return false}
            guard !host.canvas.interacting,!host.canvas.editingRig else {
                self.notice("請先完成目前操作。");return false
            }
            guard self.command(host.activeDrawing,2160,0,folder.path) else {return false}
            if self.persistent {UserDefaults.standard.set(folder.path,forKey:Self.atlasKey)}
            host.refreshWorkspace()
            return true
        }
        return sheet
    }()
    init(_ host:Studio) {self.host=host;super.init()}
    private static func data(_ doc:Drawing,_ kind:UInt32)->Data? {
        let n=Int(iw_artist_data(doc.paletteSession,kind,nil,0))
        guard (1...8_388_608).contains(n) else {return nil}
        var bytes=[UInt8](repeating:0,count:n+1)
        let used=bytes.withUnsafeMutableBufferPointer {iw_artist_data(doc.paletteSession,kind,$0.baseAddress,.init($0.count))}
        return Int(used)==n ? Data(bytes.prefix(n)):nil
    }
    private static func restore(_ d:Drawing,_ data:Data)->Bool {
        guard data.count<=8_388_608 else {return false}
        return data.withUnsafeBytes { (ptr:UnsafeRawBufferPointer) in
            iw_artist_restore(d.paletteSession,ptr.bindMemory(to:UInt8.self).baseAddress,.init(ptr.count))
        }
    }
    func save() {
        guard persistent,let d=host?.activeDrawing,let entries=Self.data(d,2) else {return}
        UserDefaults.standard.set(entries,forKey:Self.keys)
    }
    func load() {
        guard let d=host?.activeDrawing else {return}
        let first = !persistent
        persistent=true
        let prefs=UserDefaults.standard
        if let bytes=prefs.data(forKey:Self.keys) {_=Self.restore(d,bytes)}
        let budget=prefs.integer(forKey:Self.memoryKey)
        if (512...32768).contains(budget) {_=iw_action(d.paletteSession,2150,Int32(budget))}
        if first,let path=prefs.string(forKey:Self.atlasKey),path.hasPrefix("/") {
            _=path.withCString {iw_command(d.paletteSession,2160,0,$0)}
        }
    }
    func refresh() {lab?.syncIfOpen()}
    func install(_ main:NSMenu) {
        func add(_ menu:String,_ key:String,_ op:Int) {
            guard let target=main.item(withTitle:L10n.t(menu))?.submenu else {return}
            let item=target.addItem(withTitle:L10n.t(key),action:#selector(hit(_:)),keyEquivalent:"")
            item.target=self;item.tag=op
        }
        add("圖層","建立藏色圖層",2100)
        add("圖層","調整藏色圖層",2103)
        add("圖層","圖層構圖",2130)
        add("圖層","批次匯出",2135)
        add("輔助","中間色",2200);add("輔助","近似色",2300);add("輔助","色彩混合",2120)
        add("輔助","自動動作",2140);add("輔助","參考庫與記憶體",2150)
        add("輔助","下載參考庫…",2162)
    }
    @objc private func hit(_ sender:NSMenuItem) {
        guard let host,!host.canvas.interacting,!host.canvas.editingRig else {return}
        let d=host.activeDrawing
        switch sender.tag {
        case 2100:
            if command(d,2100,0,L10n.t("藏色圖層")) {host.refreshWorkspace()}
        case 2103:glaze(host)
        case 2130:comps(host)
        case 2135:export(host,indices:"")
        case 2140:automation(host)
        case 2150:resources(host)
        case 2162:downloader.show()
        default:
            if lab==nil {lab=PaletteLab();lab?.save={ [weak self] in self?.save() }}
            lab?.show(host,mode:sender.tag==2200 ? 0:sender.tag==2300 ? 1:2)
        }
    }
    private func notice(_ text:String,_ detail:String="") {
        let a=NSAlert();a.messageText=L10n.t(text);a.informativeText=detail;a.runModal()
    }
    @discardableResult private func command(_ d:Drawing,_ op:UInt32,_ arg:Int=0,_ text:String="")->Bool {
        let ok=text.withCString {iw_command(d.paletteSession,op,Int32(arg),$0)}
        if !ok {notice("無法執行這項操作")}
        return ok
    }
    private func form(_ title:String,_ w:CGFloat,_ h:CGFloat)->(NSAlert,NSView) {
        let a=NSAlert(),v=NSView(frame:NSRect(x:0,y:0,width:w,height:h))
        a.messageText=L10n.t(title);a.accessoryView=v
        return (a,v)
    }
    private func add(_ view:NSView,_ item:NSView,_ x:CGFloat,_ y:CGFloat,_ w:CGFloat) {
        item.frame=NSRect(x:x,y:y,width:w,height:24);view.addSubview(item)
    }
    private func run(_ a:NSAlert,_ keys:[String])->Int {
        for key in keys {a.addButton(withTitle:L10n.t(key))}
        return a.runModal().rawValue - NSApplication.ModalResponse.alertFirstButtonReturn.rawValue
    }
    private func glaze(_ host:Studio) {
        let d=host.activeDrawing
        guard d.info(2100)==1 else {notice("調整藏色圖層",L10n.t("請先選擇藏色圖層。"));return}
        let (a,v)=form("調整藏色圖層",425,165)
        let rows=(0..<d.layers).filter{$0 != d.active}
        let source=NSPopUpButton(frame:.zero,pullsDown:false)
        source.addItems(withTitles:rows.map{d.layerTitle($0)})
        source.selectItem(at:rows.firstIndex(of:d.info(2101)-1) ?? -1)
        add(v,NSTextField(labelWithString:L10n.t("來源圖層")),0,132,156)
        add(v,source,164,132,256)
        var numbers=[NSTextField]()
        let limits=[-180...180,-100...100,-100...100,0...100]
        for (i,key) in ["色相偏移","彩度","冷暖","不透明度 %"].enumerated() {
            let y=CGFloat(99-32*i)
            let val=Int32(bitPattern:iw_info(d.paletteSession,UInt32(2102+i)))
            let field=NSTextField(string:String(val))
            add(v,NSTextField(labelWithString:L10n.t(key)),0,y,156)
            add(v,field,164,y,97)
            add(v,NSTextField(labelWithString:"\(limits[i].lowerBound) … \(limits[i].upperBound)"),272,y,140)
            numbers.append(field)
        }
        switch run(a,["套用","取消","還原預設","轉為點陣圖層"]) {
        case 0:
            let values=numbers.compactMap{Int($0.stringValue)}
            guard values.count==4,values.indices.allSatisfy({limits[$0].contains(values[$0])}) else {notice("數值超出範圍");return}
            if rows.indices.contains(source.indexOfSelectedItem) {
                let target=rows[source.indexOfSelectedItem]
                if target != d.info(2101)-1 && !command(d,2102,target) {return}
            }
            let now=(2102...2105).map{Int(Int32(bitPattern:iw_info(d.paletteSession,UInt32($0))))}
            if now != values {command(d,2103,0,values.map{String($0)}.joined(separator:" "))}
        case 2:command(d,2104)
        case 3:
            let confirm=NSAlert();confirm.messageText=L10n.t("改為一般圖層後將無法繼續調整藏色。")
            guard run(confirm,["取消","轉為點陣圖層"])==1 else {return}
            command(d,2101)
        default:return
        }
        host.refreshWorkspace()
    }
    private static func names(_ d:Drawing,_ id:UInt32)->[String] {
        guard let bytes=data(d,id) else {return []}
        return (try? JSONDecoder().decode([String].self,from:bytes)) ?? []
    }
    private func ask(_ title:String,_ initial:String="")->String? {
        let (a,v)=form(title,340,32)
        let name=NSTextField(string:initial)
        add(v,name,0,4,338)
        a.window.initialFirstResponder=name
        guard run(a,["儲存","取消"])==0 else {return nil}
        let text=name.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
        guard !text.isEmpty,!text.utf8.contains(0) else {NSSound.beep();return nil}
        return text
    }
    private func choose(_ title:String,_ names:[String],_ buttons:[String],note:String="")->(Int,Int) {
        let (a,v)=form(title,400,32)
        let list=NSPopUpButton(frame:.zero,pullsDown:false)
        list.addItems(withTitles:names.enumerated().map{"\($0.offset+1)   \($0.element)"})
        add(v,list,1,3,398)
        a.informativeText=note
        return (run(a,buttons),list.indexOfSelectedItem)
    }
    private func comps(_ host:Studio) {
        let d=host.activeDrawing
        let names=Self.names(d,0)
        var action=2,row=0
        if !names.isEmpty {
            (action,row)=choose("圖層構圖",names,["套用","關閉","新增","重新命名","刪除","批次匯出"])
            guard names.indices.contains(row) else {return}
        }
        switch action {
        case 0:command(d,2131,row)
        case 2:if let name=ask("圖層構圖名稱") {command(d,2130,0,name)}
        case 3:if let name=ask("重新命名",names[row]) {command(d,2133,row,name)}
        case 4:
            let a=NSAlert();a.messageText=names[row]
            if run(a,["取消","刪除"])==1 {command(d,2132,row)}
        case 5:export(host,indices:String(row))
        default:return
        }
        host.refreshWorkspace()
    }
    private func export(_ host:Studio,indices:String) {
        let d=host.activeDrawing
        let names=Self.names(d,0)
        guard !names.isEmpty else {notice("圖層構圖",L10n.t("儲存目前狀態"));return}
        let dialog=NSSavePanel()
        dialog.title=L10n.t("批次匯出")
        dialog.allowedContentTypes=[.zip]
        dialog.nameFieldStringValue=(d.name as NSString).deletingPathExtension+"-PNG.zip"
        dialog.message=L10n.t("請使用新的檔名，無法覆寫既有檔案。")
        let scroll=NSScrollView(frame:NSRect(x:0,y:0,width:330,height:min(184,CGFloat(names.count)*24)))
        scroll.hasVerticalScroller=true
        let entries=NSView(frame:NSRect(x:0,y:0,width:306,height:CGFloat(names.count)*24))
        var rows=[NSButton]()
        for (i,title) in names.enumerated() {
            let row=NSButton(checkboxWithTitle:title,target:nil,action:nil)
            row.state = indices.isEmpty || String(i)==indices ? .on:.off
            add(entries,row,3,CGFloat(names.count-i-1)*24,297)
            rows.append(row)
        }
        scroll.documentView=entries
        scroll.contentView.scroll(to:NSPoint(x:0,y:max(0,entries.bounds.height-scroll.contentSize.height)))
        dialog.accessoryView=scroll
        guard dialog.runModal() == .OK,let url=dialog.url,d===host.activeDrawing else {return}
        let chosen=rows.indices.filter{rows[$0].state == .on}
        guard !chosen.isEmpty else {NSSound.beep();return}
        let selected=chosen.count==rows.count ? "":chosen.map{String($0)}.joined(separator:",")
        guard url.isFileURL,url.pathExtension.lowercased()=="zip",
              !FileManager.default.fileExists(atPath:url.path),let copy=d.snapshot() else {
            notice("無法匯出",L10n.t("請使用新的檔名，無法覆寫既有檔案。"));return
        }
        host.exportExtra {
            guard let snapshot=copy.take() else {return false}
            return url.path.withCString {path in selected.withCString {iw_artist_export(snapshot,path,$0)}}
        }
    }
    private func automation(_ host:Studio) {
        let d=host.activeDrawing
        if d.info(2140) != 0 {
            let a=NSAlert()
            a.messageText=L10n.t("自動動作")
            a.informativeText=L10n.t("動作")+"  \(d.info(2141))    "+L10n.t("略過")+"  \(d.info(2145))"
            switch run(a,["結束錄製","繼續","取消錄製"]) {
            case 0: if let name=ask("動作名稱") {if command(d,2141,0,name){save()}}
            case 2: command(d,2142)
            default:return
            }
        } else {
            let actions=Self.names(d,1)
            let note=L10n.t("僅限可重複的編輯指令。")
            if actions.isEmpty {
                let a=NSAlert();a.messageText=L10n.t("自動動作");a.informativeText=note
                if run(a,["開始錄製","取消"])==0 {command(d,2140)}
            } else {
                let (choice,i)=choose("自動動作",actions,["執行","關閉","開始錄製","刪除"],note:note)
                guard actions.indices.contains(i) else {return}
                switch choice {
                case 0:command(d,2143,i)
                case 2:command(d,2140)
                case 3:
                    let a=NSAlert();a.messageText=actions[i]
                    if run(a,["取消","刪除"])==1,command(d,2144,i) {save()}
                default:return
                }
            }
        }
        host.refreshWorkspace()
    }
    static func smoke() -> Bool {
        guard let d=Drawing.blank(120,80,1),let test=Drawing.blank(64,64,1) else {return false}
        let s=d.paletteSession
        let version=d.revision
        guard iw_action(s,2110,0xff8800),d.info(2110)==0xff8800,iw_action(s,2115,2),
              iw_action(s,2123,0),iw_action(s,2124,32),
              iw_gesture(s,31,0,34,50),iw_gesture(s,31,1,58,60),iw_gesture(s,31,2,73,68),
              iw_action(s,2121,0),iw_action(s,2122,0),d.revision==version else {return false}
        let pad=PaletteSurface(frame:NSRect(x:0,y:0,width:384,height:384))
        pad.document=d;pad.mode=2;pad.refresh()
        guard pad.image?.width==384,iw_action(s,2140,0),iw_action(s,10,0),
              iw_command(s,2141,0,"Layer"),names(d,1)==["Layer"],
              let config=data(d,2),restore(test,config),test.info(2142)==1,
              test.info(2110)==0xff8800,iw_action(test.paletteSession,2143,0),test.layers==2 else {return false}
        guard d.begin(16,30,1) else {return false}
        d.move(97,47,1)
        guard d.perform(.end),iw_command(s,2100,0,"Glaze"),d.info(2100)==1,d.info(2101)>0,
              iw_command(s,2103,0,"-15 22 7 75"),d.info(2105)==75,
              iw_command(s,2130,0,"Option A"),names(d,0)==["Option A"],
              let copy=d.snapshot(),let pointer=copy.take() else {return false}
        let file=FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString+".zip")
        guard file.path.withCString({iw_artist_export(pointer,$0,"0")}) else {return false}
        defer {try? FileManager.default.removeItem(at:file)}
        guard let archive=try? Data(contentsOf:file),archive.starts(with:[80,75,3,4]) else {return false}
        return iw_command(s,2133,0,"Option B") && names(d,0)==["Option B"] && iw_action(s,2132,0)
    }
    private func resources(_ host:Studio) {
        let d=host.activeDrawing
        let (a,v)=form("參考庫與記憶體",398,90)
        let memory=NSTextField(string:String(d.info(2150)))
        add(v,NSTextField(labelWithString:L10n.t("記憶體預算")+"  MiB"),0,61,251)
        add(v,memory,260,61,132)
        add(v,NSTextField(labelWithString:L10n.t("使用量")+"   ≈ \(d.info(2151)) MiB"),0,32,394)
        let text=Self.data(d,4).flatMap{String(data:$0,encoding:.utf8)} ?? "—"
        let status=NSTextField(labelWithString:text)
        status.lineBreakMode = .byTruncatingMiddle;status.toolTip=text
        add(v,status,0,1,395)
        switch run(a,["套用","取消","釋放快取","載入","卸載"]) {
        case 0:
            guard let n=Int(memory.stringValue),(512...32768).contains(n) else {notice("數值超出範圍","512 – 32768 MiB");return}
            if command(d,2150,n) {
                if persistent {UserDefaults.standard.set(n,forKey:Self.memoryKey)}
                for other in host.openDrawings where other !== d {_=iw_action(other.paletteSession,2150,Int32(n))}
            }
        case 2:
            if command(d,2152) {host.trimCaches()}
        case 3:
            let p=NSOpenPanel();p.title=L10n.t("參考庫")
            p.canChooseFiles=false;p.canChooseDirectories=true
            guard p.runModal() == .OK,let url=p.url,url.isFileURL,d===host.activeDrawing else {return}
            if command(d,2160,0,url.path),persistent {UserDefaults.standard.set(url.path,forKey:Self.atlasKey)}
        case 4:
            if command(d,2160,1),persistent {UserDefaults.standard.removeObject(forKey:Self.atlasKey)}
        default:return
        }
        host.refreshWorkspace()
    }
}
