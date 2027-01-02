import AppKit

/// Keep only the event identity supplied by AppKit, never a device name,
/// cursor position, typed text or pressure samples.
struct MacSignal:Hashable,Codable {
    let kind:UInt32
    let code:UInt32
    let modifiers:UInt32
    init(_ kind:UInt32,_ code:UInt32,_ modifiers:UInt32=0) {
        self.kind=kind;self.code=code;self.modifiers=modifiers
    }
    var title:String {
        let prefix=(modifiers&1 != 0 ? "⌘/⌃ ":"")+(modifiers&2 != 0 ? "⇧ ":"")+(modifiers&4 != 0 ? "⌥ ":"")
        let names=["","手寫筆","滑鼠","鍵盤","垂直滾輪","水平滾輪"]
        guard kind>0,kind<6 else {return "—"}
        if kind==3,code==106 || code==108 {return prefix+(code==106 ? "F13":"F14")}
        return prefix+L10n.t(names[Int(kind)])+(kind<=3 ? "  #\(code)":"")
    }
    static func mods(_ e:NSEvent)->UInt32 {
        let f=e.modifierFlags
        var v:UInt32=0
        if f.contains(.control) || f.contains(.command) {v|=1}
        if f.contains(.shift) {v|=2}
        if f.contains(.option) {v|=4}
        return v
    }
    static func side(_ e:NSEvent)->MacSignal {
        MacSignal(e.subtype == .tabletPoint ? 1:2,UInt32(clamping:e.buttonNumber),mods(e))
    }
    static func key(_ e:NSEvent)->MacSignal? {
        guard !e.modifierFlags.contains(.command),![36,48,53].contains(e.keyCode) else {return nil}
        return MacSignal(3,UInt32(e.keyCode)+1,mods(e))
    }
    static func wheel(_ e:NSEvent)->MacSignal {
        MacSignal(abs(e.scrollingDeltaX)>abs(e.scrollingDeltaY) ? 5:4,0,mods(e))
    }
}

struct LearnedInput {
    private var words=[UInt32](repeating:0,count:128)
    private var negative=Set<MacSignal>()
    private static let key="Irism.input.bindings.v1"
    private struct Stored:Codable {let encoded:Data;let negative:Set<MacSignal>}
    func binding(_ s:MacSignal)->Int {
        var copy=words
        return Int(iw_pen_bind(&copy,s.kind,s.code,s.modifiers,-1))
    }
    func speed(_ op:Int)->Int {
        var copy=words
        return Int(iw_pen_speed(&copy,UInt32(op),0))
    }
    func minus(_ s:MacSignal)->Bool {negative.contains(s)}
    mutating func set(_ s:MacSignal,_ op:Int,_ rate:Int,minus:Bool)->Bool {
        var draft=words
        _=iw_pen_bind(&draft,s.kind,s.code,s.modifiers,Int32(op))
        guard iw_pen_bind(&draft,s.kind,s.code,s.modifiers,-1)==Int32(op) else {return false}
        if op>=8 {
            _=iw_pen_speed(&draft,UInt32(op),Int32(rate))
            guard iw_pen_speed(&draft,UInt32(op),0)==Int32(rate) else {return false}
        }
        words=draft
        if minus && s.kind<=3 && op>=8 {negative.insert(s)} else {negative.remove(s)}
        return true
    }
    func event(_ s:MacSignal,flags:UInt32=0,delta:Float=1)->(Int,CGFloat) {
        var amount:Float=0
        let op=iw_pen_event(words,s.kind,s.code,s.modifiers,flags,minus(s) ? -delta:delta,&amount)
        return (max(0,Int(op)),CGFloat(amount))
    }
    func encoded()->Data? {
        var bytes=[UInt8](repeating:0,count:16384)
        let n=bytes.withUnsafeMutableBufferPointer {iw_pen_encode(words,$0.baseAddress,.init($0.count))}
        guard n>0,Int(n)<=bytes.count else {return nil}
        return try? JSONEncoder().encode(Stored(encoded:Data(bytes.prefix(Int(n))),negative:negative))
    }
    static func read(_ data:Data?)->LearnedInput {
        var settings=LearnedInput()
        guard let data,data.count<65_536,let record=try? JSONDecoder().decode(Stored.self,from:data),
              record.negative.count<=128 else {return settings}
        let accepted=record.encoded.withUnsafeBytes { (ptr:UnsafeRawBufferPointer) in
            iw_pen_decode(&settings.words,ptr.bindMemory(to:UInt8.self).baseAddress,.init(ptr.count))
        }
        guard accepted else {return LearnedInput()}
        settings.negative=record.negative
        return settings
    }
    static func load()->LearnedInput {read(UserDefaults.standard.data(forKey:key))}
    func save() {
        guard let data=encoded() else {return}
        UserDefaults.standard.set(data,forKey:Self.key)
    }
    static func smoke()->Bool {
        let ring=MacSignal(4,0),turn=MacSignal(3,106,4),side=MacSignal(1,2)
        var s=LearnedInput()
        guard s.set(ring,8,-125,minus:false),s.set(turn,9,180,minus:true),s.set(side,2,100,minus:false) else {return false}
        let r=read(s.encoded()), z=r.event(ring,delta:2),rotation=r.event(turn)
        return z.0==8 && abs(z.1+2.5)<0.001 && rotation.0==9 && rotation.1<0
            && r.event(side).0==2 && r.event(MacSignal(2,2)).0==0
            && read(Data("invalid".utf8)).event(ring).0==0
    }
}

/// NSView receives input only while the test field is focused. No global tap.
@MainActor
private final class CaptureField:NSView {
    var captured:((MacSignal)->Void)?
    private var armed=false
    var text="" {didSet{needsDisplay=true}}
    override var acceptsFirstResponder:Bool {true}
    func arm() {
        armed=true
        text=L10n.t("按下想使用的按鍵或轉動觸控圈。")
        window?.makeFirstResponder(self)
    }
    override func resignFirstResponder()->Bool {armed=false;needsDisplay=true;return super.resignFirstResponder()}
    private func send(_ signal:MacSignal) {
        guard armed else {return}
        armed=false
        text=signal.title
        captured?(signal)
    }
    override func draw(_ dirtyRect:NSRect) {
        InkDesk.field.setFill()
        let path=NSBezierPath(roundedRect:bounds.insetBy(dx:1,dy:1),xRadius:4,yRadius:4)
        path.fill()
        if armed {InkDesk.accent.setStroke();path.stroke()}
        InkDesk.text(text,in:bounds.insetBy(dx:4,dy:0),align:.center,color:InkDesk.ink)
    }
    override func mouseDown(with event:NSEvent) {arm()}
    override func rightMouseDown(with event:NSEvent) {send(MacSignal.side(event))}
    override func otherMouseDown(with event:NSEvent) {send(MacSignal.side(event))}
    override func scrollWheel(with event:NSEvent) {
        if event.scrollingDeltaX != 0 || event.scrollingDeltaY != 0 {send(MacSignal.wheel(event))}
    }
    override func keyDown(with event:NSEvent) {
        if armed,let key=MacSignal.key(event) {send(key)}
        else {super.keyDown(with:event)}
    }
    override func performKeyEquivalent(with event:NSEvent)->Bool {
        if armed,event.type == .keyDown,let key=MacSignal.key(event) {send(key);return true}
        return super.performKeyEquivalent(with:event)
    }
}

@MainActor
final class InputLearning:NSObject {
    private let capture=CaptureField()
    private let picker=NSPopUpButton(frame:.zero,pullsDown:false)
    private let speed=NSSlider(value:100,minValue:10,maxValue:400,target:nil,action:nil)
    private let rate=NSTextField(labelWithString:"100%")
    private let reverse=NSButton(checkboxWithTitle:L10n.t("轉向相反"),target:nil,action:nil)
    private let minus=NSButton(checkboxWithTitle:"−",target:nil,action:nil)
    private let status=NSTextField(labelWithString:"")
    private let add=NSButton()
    private var signal:MacSignal?
    private var draft=LearnedInput()
    private func receive(_ s:MacSignal) {
        signal=s
        let action=draft.binding(s)
        picker.selectItem(at:(0...11).contains(action) ? action:0)
        status.stringValue=L10n.t("相同訊號會共用一項設定。")
        selected()
    }
    @objc private func selected() {
        let op=picker.indexOfSelectedItem
        let isWheel=(signal?.kind ?? 0)>=4
        let motion=op>=8
        for v in [speed,rate,reverse] as [NSControl] {v.isEnabled=motion}
        minus.isHidden = !motion || isWheel
        if let signal {
            minus.state=draft.minus(signal) ? .on:.off
            add.isEnabled = !(isWheel && (1...3).contains(op))
        } else {add.isEnabled=false}
        let amount=motion ? draft.speed(op):100
        speed.integerValue=max(10,abs(amount))
        reverse.state=amount<0 ? .on:.off
        changed()
    }
    @objc private func changed() {rate.stringValue=String(speed.integerValue)+"%"}
    @objc private func learn() {
        signal=nil;status.stringValue=""
        selected()
        capture.arm()
    }
    @objc private func commit() {
        guard let signal,add.isEnabled else {return}
        let value=reverse.state == .on ? -speed.integerValue:speed.integerValue
        let success=draft.set(signal,picker.indexOfSelectedItem,value,minus:minus.state == .on)
        status.stringValue=L10n.t(success ? "已儲存":"無法使用此快捷鍵")
    }
    func run(_ canvas:Canvas) {
        draft=canvas.learned
        let alert=NSAlert()
        alert.messageText=L10n.t("特殊按鍵與觸控圈")
        let panel=NSView(frame:NSRect(x:0,y:0,width:470,height:225))
        func addView(_ view:NSView,_ x:CGFloat,_ y:CGFloat,_ w:CGFloat,_ h:CGFloat=26) {
            view.frame=NSRect(x:x,y:y,width:w,height:h)
            panel.addSubview(view)
        }
        addView(capture,0,172,470,48)
        capture.captured={ [weak self] in self?.receive($0) }
        picker.addItems(withTitles:["跟隨系統","取色","平移","橡皮擦","復原","重做","忽略","指令面板",
                                   "縮放","旋轉","向左右平移","向上下平移"].map{L10n.t($0)})
        picker.target=self;picker.action = #selector(selected)
        addView(picker,0,132,206)
        addView(reverse,215,132,169)
        minus.toolTip=L10n.t("方向")
        addView(minus,390,132,74)
        speed.target=self;speed.action = #selector(changed)
        addView(NSTextField(labelWithString:L10n.t("速度")),3,94,86)
        addView(speed,93,96,294);addView(rate,399,94,69)
        let start=NSButton(title:L10n.t("學習按鍵"),target:self,action:#selector(learn))
        start.bezelStyle = .rounded
        addView(start,0,51,221)
        add.title=L10n.t("新增綁定")
        add.bezelStyle = .rounded
        add.target=self;add.action = #selector(commit)
        addView(add,226,51,244)
        addView(status,4,10,460)
        alert.accessoryView=panel
        alert.addButton(withTitle:L10n.t("完成"))
        alert.addButton(withTitle:L10n.t("取消"))
        alert.window.initialFirstResponder=capture
        learn()
        guard alert.runModal() == .alertFirstButtonReturn else {return}
        if signal != nil && add.isEnabled {commit()}
        canvas.learned=draft
        draft.save()
    }
}
