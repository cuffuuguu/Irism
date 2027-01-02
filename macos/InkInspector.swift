import AppKit
import Combine

@MainActor
private final class InkHistoryGrid:NSView {
    var paints:[UInt32]=[] {didSet {needsDisplay=true}}
    var pick: ((Int,Bool)->Void)?
    override var isFlipped:Bool {true}
    override func draw(_ dirtyRect:NSRect) {
        InkDesk.field.setFill()
        NSBezierPath(rect:bounds).fill()
        for (i,c) in paints.enumerated() {
            InkDesk.rgb(Int(c)).setFill()
            let cell=NSRect(x:CGFloat(i%16)*24+1,y:CGFloat(i/16)*21+1,width:22,height:19)
            NSBezierPath(roundedRect:cell,xRadius:2,yRadius:2).fill()
        }
    }
    private func select(_ event:NSEvent,compare:Bool) {
        let p=convert(event.locationInWindow,from:nil)
        let i=Int(p.y/21)*16+Int(p.x/24)
        if bounds.contains(p),paints.indices.contains(i) {pick?(i,compare)}
    }
    override func mouseDown(with event:NSEvent) {select(event,compare:event.modifierFlags.contains(.option))}
    override func rightMouseDown(with event:NSEvent) {select(event,compare:true)}
}

@MainActor
final class InkInspector:NSObject {
    private weak var host:Studio?
    private let panel=NSPanel(contentRect:NSRect(x:0,y:0,width:414,height:566),
                              styleMask:[.titled,.closable,.utilityWindow],backing:.buffered,defer:false)
    private let grid=InkHistoryGrid()
    private let compare=NSColorWell(), keyLight=NSColorWell(), ambient=NSColorWell()
    private let lights=NSPopUpButton(frame:.zero,pullsDown:false)
    private let name=NSTextField(string:"")
    private let delta=NSTextField(labelWithString:"")
    private let record=NSButton(checkboxWithTitle:L10n.t("記錄顏色"),target:nil,action:nil)
    private var saveButton=NSButton(), removeButton=NSButton()
    private var locks=[NSButton](),sliders=[NSSlider](),values=[NSTextField]()
    private var observation:AnyCancellable?
    private var scheduled:DispatchWorkItem?
    private var ready=false
    private static let preference="Irism.ink.v1"
    private static let defaults=["晨光","晚霞","陰天","月光"]
    init(_ studio:Studio) {
        self.host=studio
        super.init()
        observation=studio.canvas.spectrum.objectWillChange.sink { [weak self] _ in
            DispatchQueue.main.async {self?.changed()}
        }
    }
    static func snapshot(_ d:Drawing)->Data? {
        let size=Int(gw_ink_dump(d.paletteSession,nil,0))
        guard (1...1_048_576).contains(size) else {return nil}
        var bytes=[UInt8](repeating:0,count:size+1)
        let used=bytes.withUnsafeMutableBufferPointer {gw_ink_dump(d.paletteSession,$0.baseAddress,.init($0.count))}
        return Int(used)==size ? Data(bytes.prefix(size)):nil
    }
    @discardableResult static func restore(_ data:Data?,to d:Drawing)->Bool {
        guard let data,(1...1_048_576).contains(data.count) else {return false}
        return data.withUnsafeBytes { (ptr:UnsafeRawBufferPointer) in
            gw_ink_load(d.paletteSession,ptr.bindMemory(to:UInt8.self).baseAddress,.init(ptr.count))
        }
    }
    func loadPreferences() {
        guard let host else {return}
        let d=host.activeDrawing
        if Self.restore(UserDefaults.standard.data(forKey:Self.preference),to:d) {
            _=gw_wheel_set(d.paletteSession,5,d.colours.display)
            host.refreshInk(picked:false)
        }
        ready=true
    }
    func save() {
        scheduled?.cancel()
        scheduled=nil
        guard ready,let host,let data=Self.snapshot(host.activeDrawing) else {return}
        UserDefaults.standard.set(data,forKey:Self.preference)
    }
    func changed() {
        if panel.isVisible {sync()}
        guard ready else {return}
        scheduled?.cancel()
        let work=DispatchWorkItem { [weak self] in self?.save() }
        scheduled=work
        DispatchQueue.main.asyncAfter(deadline:.now()+0.7,execute:work)
    }
    private func box(_ view:NSView,_ x:CGFloat,_ y:CGFloat,_ w:CGFloat,_ h:CGFloat=24) {
        view.frame=NSRect(x:x,y:y,width:w,height:h)
        panel.contentView?.addSubview(view)
    }
    private func label(_ text:String,_ x:CGFloat,_ y:CGFloat,_ w:CGFloat=135) {
        let l=NSTextField(labelWithString:L10n.t(text))
        l.font = .systemFont(ofSize:12,weight:.medium)
        l.lineBreakMode = .byTruncatingTail
        box(l,x,y+2,w,20)
    }
    @discardableResult private func button(_ title:String,_ tag:Int,_ x:CGFloat,_ y:CGFloat,_ w:CGFloat)->NSButton {
        let b=NSButton(title:title,target:self,action:#selector(change(_:)))
        b.bezelStyle = .rounded;b.font = .systemFont(ofSize:11);b.tag=tag
        b.toolTip=title
        box(b,x,y,w)
        return b
    }
    static func smoke(_ host:Studio)->Bool {
        let panel=InkInspector(host)
        panel.prepare()
        panel.sync()
        let d=host.activeDrawing
        let revision=d.revision
        panel.apply(1800,0)
        panel.apply(1801,1)
        panel.apply(1804,0)
        host.canvas.spectrum.choose(0x6555cc)
        host.canvas.spectrum.choose(0x0c9721)
        guard d.info(1802)>=2 else {return false}
        panel.apply(1805,0x402550)
        panel.apply(1809,0)
        guard d.colours.display==0x402550 else {return false}
        for (i,button) in panel.locks.enumerated() {
            button.performClick(nil)
            guard d.info(1800)==((1<<(i+1))-1) else {return false}
        }
        guard gw_wheel_set(d.paletteSession,5,0x002389) else {return false}
        host.refreshInk(picked:false)
        guard d.colours.display==0x002389,d.info(1800)==7 else {return false}
        panel.apply(1800,0)
        panel.apply(1820,2)
        panel.apply(1810,-20)
        guard d.info(50)==d.info(1832),d.info(51)==d.info(1842),
              iw_command(d.paletteSession,1821,4,"Iris"),let data=snapshot(d),
              let reopened=Drawing.blank(32,32,1),restore(data,to:reopened),
              reopened.info(1854)==1,title(reopened,4).hasSuffix("Iris"),
              Int32(bitPattern:iw_info(reopened.paletteSession,1810)) == -20 else {return false}
        panel.apply(1822,4)
        return d.revision==revision && d.info(1854)==0
    }
    private func prepare() {
        panel.title=L10n.t("色彩設定")
        panel.isReleasedWhenClosed=false
        panel.isFloatingPanel=true
        panel.hidesOnDeactivate=true
        panel.appearance=NSAppearance(named:.darkAqua)
        label("色彩鎖定",14,523,196)
        for (i,title) in ["L","C","H"].enumerated() {
            let b=button(title,100+i,213+CGFloat(i)*62,523,62)
            b.setButtonType(.pushOnPushOff)
            locks.append(b)
        }
        label("色彩紀錄",14,489,106)
        record.target=self;record.action = #selector(change(_:));record.tag=1801
        record.font = .systemFont(ofSize:11)
        box(record,120,489,152)
        button(L10n.t("清除紀錄"),1804,275,489,125)
        box(grid,15,312,384,168)
        grid.toolTip=L10n.t("選取")+"  ·  ⌥ "+L10n.t("比較色")
        grid.pick={ [weak self] index,compare in
            guard let self,self.grid.paints.indices.contains(index) else {return}
            self.apply(compare ? 1805:1803,compare ? Int(self.grid.paints[index]):index)
        }
        label("比較色",14,279,106)
        box(compare,121,278,99)
        button(L10n.t("套用比較色"),1809,229,278,170)
        delta.font = .monospacedDigitSystemFont(ofSize:11,weight:.medium)
        delta.alignment = .center
        box(delta,11,255,392,17)
        label("光源與環境",14,221,160)
        box(lights,172,221,227)
        lights.target=self;lights.action = #selector(change(_:));lights.tag=1820
        for (well,tag,title) in [(compare,1805,"比較色"),(keyLight,50,"光源色"),(ambient,51,"環境色")] {
            well.target=self;well.action = #selector(change(_:));well.tag=tag
            well.setAccessibilityLabel(L10n.t(title))
        }
        label("光源色",14,190,108);box(keyLight,123,190,64)
        label("環境色",207,190,122);box(ambient,331,190,68)
        name.placeholderString=L10n.t("自訂")
        box(name,15,156,150)
        saveButton=button(L10n.t("儲存色組"),1821,171,156,117)
        removeButton=button(L10n.t("刪除色組"),1822,289,156,111)
        label("藏色調整",14,114,150)
        button(L10n.t("重設藏色"),1813,224,114,175)
        for (i,key) in ["色相偏移","彩度","冷暖"].enumerated() {
            let y=CGFloat(79-i*30)
            label(key,14,y,103)
            let limit:Double=i==0 ? 180:100
            let slider=NSSlider(value:0,minValue:-limit,maxValue:limit,target:self,action:#selector(change(_:)))
            slider.tag=1810+i;slider.isContinuous=true;slider.setAccessibilityLabel(L10n.t(key))
            sliders.append(slider);box(slider,119,y,214)
            let text=NSTextField(labelWithString:"")
            text.font = .monospacedDigitSystemFont(ofSize:12,weight:.regular)
            text.alignment = .right
            values.append(text);box(text,334,y+1,61,20)
        }
        panel.center()
    }
    func show() {
        if locks.isEmpty {prepare()}
        sync()
        panel.makeKeyAndOrderFront(nil)
    }
    private static func title(_ d:Drawing,_ i:Int)->String {
        if i<4 {return L10n.t(defaults[i])}
        var bytes=[UInt8](repeating:0,count:512)
        let n=bytes.withUnsafeMutableBufferPointer {gw_ink_name(d.paletteSession,UInt32(i),$0.baseAddress,.init($0.count))}
        let custom=(1..<bytes.count).contains(Int(n)) ? String(decoding:bytes.prefix(Int(n)),as:UTF8.self):""
        return "\(i-3)  "+(custom.isEmpty ? L10n.t("自訂"):custom)
    }
    private func sync() {
        guard let d=host?.activeDrawing,!locks.isEmpty else {return}
        for (i,b) in locks.enumerated() {b.state = d.info(1800)&(1<<i) != 0 ? .on:.off}
        record.state = d.info(1801)>0 ? .on:.off
        grid.paints=(0..<min(128,d.info(1802))).map {UInt32(d.info(1900+UInt32($0)))}
        func signed(_ op:UInt32)->Int {Int(Int32(bitPattern:iw_info(d.paletteSession,op)))}
        let hue=signed(1808)
        let value=hue==999 ? "—":"\(hue)°"
        delta.stringValue=String(format:"ΔL  %+.3f      ΔC  %+.3f      Δh  ",Double(signed(1806))/1000,Double(signed(1807))/1000)+value
        for (well,op) in [(compare,1805),(keyLight,50),(ambient,51)] {
            let rgb=InkDesk.rgb(d.info(UInt32(op)))
            if well.color != rgb {well.color=rgb}
        }
        let labels=(0..<8).map{Self.title(d,$0)}
        if lights.itemTitles != labels {
            let old=max(0,lights.indexOfSelectedItem)
            lights.removeAllItems();lights.addItems(withTitles:labels)
            lights.selectItem(at:old)
        }
        let index=lights.indexOfSelectedItem
        name.isEnabled=index>=4
        saveButton.isEnabled=index>=4
        removeButton.isEnabled=index>=4 && d.info(1850+UInt32(index))>0
        for (i,s) in sliders.enumerated() {
            s.integerValue=signed(UInt32(s.tag))
            values[i].stringValue=String(s.integerValue)+(i==0 ? "°":"%")
        }
    }
    private func apply(_ op:UInt32,_ value:Int) {
        guard let host,!host.canvas.interacting,let arg=Int32(exactly:value),
              iw_action(host.activeDrawing.paletteSession,op,arg) else {sync();return}
        host.refreshInk(picked:op==1803 || op==1809)
        sync()
    }
    @objc private func change(_ sender:NSControl) {
        guard let host,!host.canvas.interacting else {return}
        let d=host.activeDrawing
        switch sender.tag {
        case 100...102: apply(1800,d.info(1800) ^ (1<<(sender.tag-100)))
        case 1801:apply(1801,record.state == .on ? 1:0)
        case 1804,1809,1813:apply(UInt32(sender.tag),0)
        case 1810...1812:apply(UInt32(sender.tag),sender.integerValue)
        case 1820:
            let i=lights.indexOfSelectedItem
            guard i>=0 else {return}
            name.stringValue=""
            if d.info(1850+UInt32(i))>0 {apply(1820,i)}
            sync()
        case 1821:
            let i=lights.indexOfSelectedItem
            guard i>=4 else {return}
            let text=name.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
            guard !text.isEmpty,!text.utf8.contains(0),
                  text.withCString({iw_command(d.paletteSession,1821,Int32(i),$0)}) else {NSSound.beep();return}
            changed()
        case 1822:apply(1822,lights.indexOfSelectedItem);name.stringValue=""
        case 50,51,1805:
            guard let well=sender as? NSColorWell,let c=well.color.usingColorSpace(.sRGB) else {return}
            func b(_ x:CGFloat)->Int {Int((min(1,max(0,x))*255).rounded())}
            apply(UInt32(sender.tag),b(c.redComponent)<<16 | b(c.greenComponent)<<8 | b(c.blueComponent))
        default:break
        }
    }
}
