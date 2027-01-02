import AppKit

@MainActor
private final class PaperPreview:NSView {
    var pixels=NSSize.zero
    var paper=NSColor.white
    override func draw(_ dirtyRect:NSRect) {
        InkDesk.panel.setFill()
        NSBezierPath(roundedRect:bounds,xRadius:5,yRadius:5).fill()
        guard pixels.width>0,pixels.height>0 else {return}
        let factor=min((bounds.width-24)/pixels.width,(bounds.height-24)/pixels.height)
        let w=max(1,pixels.width*factor), h=max(1,pixels.height*factor)
        let sheet=NSBezierPath(rect:NSRect(x:bounds.midX-w/2,y:bounds.midY-h/2,width:w,height:h))
        paper.setFill()
        sheet.fill()
        NSColor.secondaryLabelColor.setStroke()
        sheet.stroke()
    }
}

@MainActor
final class CanvasSetup:NSObject,NSComboBoxDelegate {
    private let alert=NSAlert()
    private let presets=NSPopUpButton(frame:.zero,pullsDown:false)
    private let units=NSPopUpButton(frame:.zero,pullsDown:false)
    private let width=NSTextField(string:"2048"),height=NSTextField(string:"2048")
    private let dpi=NSComboBox(frame:.zero)
    private let count=NSTextField(string:"1"),layers=NSTextField(string:"1")
    private let colour=NSColorWell()
    private let preview=PaperPreview()
    private let result=NSTextField(labelWithString:"")
    private var unit:UInt32=0
    private var pixels:(UInt32,UInt32)=(0,0)
    private var valid=false
    private var updating=false
    private let accessory=NSView(frame:NSRect(x:0,y:0,width:526,height:286))
    private var resolution:UInt32 {UInt32(dpi.stringValue) ?? 0}
    private var pages:UInt32 {UInt32(count.stringValue) ?? 0}
    private var layerCount:UInt32 {UInt32(layers.stringValue) ?? 0}
    private var paper:UInt32 {
        let c=colour.color.usingColorSpace(.sRGB) ?? .white
        func byte(_ x:CGFloat)->UInt32 {UInt32((min(1,max(0,x))*255).rounded())}
        return byte(c.redComponent)<<16 | byte(c.greenComponent)<<8 | byte(c.blueComponent)
    }

    override init() {
        super.init()
        alert.messageText=L10n.t("新增畫布")
        alert.addButton(withTitle:L10n.t("建立"))
        alert.addButton(withTitle:L10n.t("取消"))
        alert.accessoryView=accessory
        func add(_ v:NSView,_ x:CGFloat,_ y:CGFloat,_ w:CGFloat,_ h:CGFloat=26) {
            v.frame=NSRect(x:x,y:y,width:w,height:h)
            accessory.addSubview(v)
        }
        func row(_ id:Int,_ title:String,_ field:NSControl,_ span:CGFloat=150) {
            let y=250-CGFloat(id)*35
            let label=NSTextField(labelWithString:L10n.t(title))
            label.font = .systemFont(ofSize:12)
            label.lineBreakMode = .byTruncatingTail
            add(label,0,y+3,137,20)
            add(field,138,y,span)
            field.setAccessibilityLabel(label.stringValue)
        }
        let square=L10n.t("正方形")
        presets.addItems(withTitles:[L10n.t("自訂"),"2048 × 2048","1920 × 1080","1080 × 1920",
                                     "A3","A4","A5","A6","JIS B4","JIS B5","JIS B6",
                                     "A5 "+square,"B5 "+square,L10n.t("明信片")])
        presets.target=self;presets.action = #selector(selectPreset)
        units.addItems(withTitles:["px","mm","cm","in"])
        units.target=self;units.action = #selector(changeUnit)
        for field in [width,height,count,layers] {field.delegate=self}
        dpi.addItems(withObjectValues:["72","96","144","150","300","350","600","1200"])
        dpi.stringValue="300";dpi.delegate=self
        colour.color = .white
        colour.target=self;colour.action = #selector(refresh)
        row(0,"預設尺寸",presets)
        row(1,"單位",units)
        row(2,"寬",width,109)
        row(3,"高",height,109)
        row(4,"解析度 (dpi)",dpi)
        row(5,"頁數",count)
        row(6,"首頁圖層數",layers)
        row(7,"紙色",colour)
        let swap=NSButton(title:"⇅",target:self,action:#selector(transpose))
        swap.bezelStyle = .regularSquare
        swap.toolTip=L10n.t("交換寬高")
        swap.setAccessibilityLabel(L10n.t("交換寬高"))
        add(swap,252,145,35,61)
        add(preview,306,52,220,224)
        result.alignment = .center
        result.maximumNumberOfLines=2
        result.lineBreakMode = .byWordWrapping
        result.font = .monospacedDigitSystemFont(ofSize:12,weight:.regular)
        add(result,303,2,223,44)
        presets.selectItem(at:1)
        selectPreset()
    }

    func controlTextDidChange(_ notification:Notification) {
        if updating {return}
        if let text=notification.object as? NSTextField,text===width || text===height {presets.selectItem(at:0)}
        refresh()
    }
    func comboBoxSelectionDidChange(_ notification:Notification) {
        if dpi.indexOfSelectedItem>=0,let value=dpi.objectValueOfSelectedItem as? String {
            dpi.stringValue=value
            refresh()
        }
    }
    @objc private func selectPreset() {
        guard presets.indexOfSelectedItem>0 else {return}
        updating=true
        let index=UInt32(presets.indexOfSelectedItem)
        width.stringValue=String(gw_canvas_preset(index,0))
        height.stringValue=String(gw_canvas_preset(index,1))
        unit=gw_canvas_preset(index,2)
        units.selectItem(at:Int(unit))
        let density=gw_canvas_preset(index,3)
        if density>0 {dpi.stringValue=String(density)}
        updating=false
        refresh()
    }
    @objc private func transpose() {
        let old=width.stringValue
        width.stringValue=height.stringValue
        height.stringValue=old
        presets.selectItem(at:0)
        refresh()
    }
    @objc private func changeUnit() {
        let next=UInt32(max(0,units.indexOfSelectedItem))
        guard next != unit else {return}
        func convert(_ field:NSTextField) -> String? {
            let n=field.stringValue.withCString {gw_canvas_convert($0,unit,next,resolution)}
            guard n.isFinite,n>0 else {return nil}
            var s=String(format:"%.9f",locale:Locale(identifier:"en_US_POSIX"),n)
            while s.last=="0" {s.removeLast()}
            if s.last=="." {s.removeLast()}
            return s
        }
        guard let w=convert(width),let h=convert(height) else {
            units.selectItem(at:Int(unit))
            refresh()
            return
        }
        unit=next
        width.stringValue=w;height.stringValue=h
        presets.selectItem(at:0)
        refresh()
    }
    @objc private func refresh() {
        var w:UInt32=0,h:UInt32=0
        let code=gw_canvas_check(width.stringValue,height.stringValue,unit,resolution,pages,&w,&h)
        valid=code==0 && (1...2048).contains(layerCount)
        pixels=(w,h)
        alert.buttons.first?.isEnabled=valid
        preview.pixels=valid ? NSSize(width:CGFloat(w),height:CGFloat(h)):.zero
        preview.paper=colour.color
        preview.needsDisplay=true
        result.textColor=valid ? .secondaryLabelColor:.systemOrange
        if valid {
            result.stringValue="\(w) × \(h) px\n\(resolution) dpi  ·  \(pages) "+L10n.t("頁")
        } else if code==5 || code==7 {
            result.stringValue=L10n.t("畫布超出可用範圍。")
        } else {
            let key=[1:"寬",2:"高",3:"解析度",4:"頁數",6:"單位"][Int(code)] ?? "首頁圖層數"
            result.stringValue=L10n.t(key)+"\n"+L10n.t("請輸入有效的尺寸。")
        }
    }
    private func create()->Drawing? {
        refresh()
        guard valid else {return nil}
        let p=gw_canvas_create_layers(width.stringValue,height.stringValue,unit,resolution,pages,paper,layerCount)
        return Drawing(p,name:L10n.t("未命名"))
    }
    func run()->Drawing? {
        while alert.runModal() == .alertFirstButtonReturn {
            colour.deactivate()
            if let doc=create(){return doc}
            result.textColor = .systemOrange
            result.stringValue=L10n.t("無法建立畫布")
        }
        colour.deactivate()
        return nil
    }
    static func smoke()->Bool {
        let setup=CanvasSetup()
        guard setup.valid,setup.pixels==(2048,2048) else {return false}
        setup.presets.selectItem(at:5)
        setup.selectPreset()
        guard setup.unit==1,setup.width.stringValue=="210",setup.height.stringValue=="297" else {return false}
        setup.transpose()
        setup.units.selectItem(at:2)
        setup.changeUnit()
        guard setup.width.stringValue=="29.7",setup.height.stringValue=="21" else {return false}
        setup.count.stringValue="0"
        guard setup.create()==nil else {return false}
        setup.count.stringValue="2"
        setup.layers.stringValue="3"
        setup.dpi.stringValue="72"
        setup.colour.color=InkDesk.rgb(0x93adbd)
        guard let d=setup.create(),d.width==842,d.height==595,d.layers==3,
              d.info(241)==2,d.info(246)==72,!d.dirty,!d.canUndo,let pixels=d.pixels() else {return false}
        return Array(pixels.prefix(3)) == [0x93,0xad,0xbd]
    }
}
