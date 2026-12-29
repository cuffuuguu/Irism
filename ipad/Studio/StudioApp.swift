import SwiftUI
import UIKit
import UniformTypeIdentifiers

@main
@MainActor
struct StudioApp: App {
    @StateObject private var document = Drawing()
    @Environment(\.scenePhase) private var phase
    var body: some Scene {
        WindowGroup {
            Workspace(doc: document)
                #if IRISM_SMOKE && targetEnvironment(simulator)
                .onAppear { SimulatorSmoke.start(document) }
                #endif
                .onChange(of: phase) { value in
                    if value != .active { document.checkpoint() }
                }
        }
    }
}

@MainActor
final class Drawing: ObservableObject {
    // Calls touching the engine run on the UI thread. The writer owns an immutable snapshot.
    private(set) var core: UnsafeMutableRawPointer
    @Published var tool = 0
    @Published var radius: Double = 16
    @Published var color: UInt32 = 0x232b32
    @Published var opacity: Double = 1
    @Published var status = "就緒"
    @Published var revision = 0
    @Published var output: ExportItem?
    private let session: URL
    private var timer: Timer?
    private let queue = DispatchQueue(label: "irism.file", qos: .utility)
    private var writing = false
    private var queued = false
    private var generation = 0
    weak var pad: Pad?
    var width: Int { Int(gw_info(core,0)) }
    var height: Int { Int(gw_info(core,1)) }
    var layers: Int { Int(gw_info(core,2)) }
    var active: Int { Int(gw_info(core,3)) }
    var visible: Bool { gw_info(core,5) != 0 }

    init() {
        #if IRISM_SMOKE && targetEnvironment(simulator)
        session = FileManager.default.temporaryDirectory.appendingPathComponent("smoke.irsp")
        core = gw_create(192,128,3)!
        #else
        let dir = FileManager.default.urls(for:.applicationSupportDirectory, in:.userDomainMask)[0]
        try? FileManager.default.createDirectory(at:dir, withIntermediateDirectories:true)
        var url = dir.appendingPathComponent("session.irsp")
        let recovered = url.path.withCString { gw_open($0, true) }
        core = recovered ?? gw_create(2048,2048,30)!
        let unreadable = recovered == nil && FileManager.default.fileExists(atPath:url.path)
        if unreadable {
            url = dir.appendingPathComponent("recovery-" + UUID().uuidString + ".irsp")
        }
        session = url
        if unreadable {
            status = "讀取失敗，舊檔保留。請另存副本。"
        } else if recovered != nil { status = "已恢復工作階段" }
        #endif
    }
    deinit { gw_drop(core) }
    func action(_ n: UInt32, _ arg: Int = 0) {
        if gw_action(core,n,.init(arg)) {
            revision += 1
            pad?.setNeedsDisplay()
            if n != 1 { changed() }
        } else if gw_info(core,6) != 0 { status = "圖塊數量達到上限，已取消該筆" }
    }
    private func changed() {
        #if IRISM_SMOKE && targetEnvironment(simulator)
        return
        #else
        generation += 1
        timer?.invalidate()
        status = "尚未自動保存"
        scheduleSave()
        #endif
    }
    private func scheduleSave() {
        timer = Timer.scheduledTimer(withTimeInterval:0.65, repeats:false) { [weak self] _ in
            Task { @MainActor [weak self] in self?.saveSession() }
        }
    }
    func checkpoint() {
        #if IRISM_SMOKE && targetEnvironment(simulator)
        return
        #else
        pad?.end(false)
        timer?.invalidate()
        saveSession()
        #endif
    }
    private func saveSession() {
        if writing { queued = true; return }
        guard let snap = gw_snapshot(core) else {
            scheduleSave()
            return
        }
        writing = true
        let address = UInt(bitPattern:snap), name = session.path, current = generation
        let task = UIApplication.shared.beginBackgroundTask(withName:"儲存工作階段", expirationHandler:nil)
        queue.async {
            let ok = name.withCString { gw_write_and_release(UnsafeMutableRawPointer(bitPattern:address), $0, false) }
            DispatchQueue.main.async {
                if task != .invalid { UIApplication.shared.endBackgroundTask(task) }
                self.writing = false
                if current == self.generation { self.status = ok ? "已保存" : "保存失敗，請另存副本" }
                if self.queued { self.queued = false; self.saveSession() }
            }
        }
    }
    func export(_ png: Bool) {
        guard let snap = gw_snapshot(core) else { return }
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("Irism-" + UUID().uuidString + (png ? ".png" : ".irsp"))
        let address = UInt(bitPattern:snap)
        queue.async {
            let ok = file.path.withCString { gw_write_and_release(UnsafeMutableRawPointer(bitPattern:address), $0, png) }
            DispatchQueue.main.async {
                if ok { self.output = ExportItem(url:file) } else { self.status = "匯出失敗" }
            }
        }
    }
    func replace(_ url:URL?) {
        let next:UnsafeMutableRawPointer?
        if let url {
            let granted = url.startAccessingSecurityScopedResource()
            defer { if granted { url.stopAccessingSecurityScopedResource() } }
            next = url.path.withCString { gw_open($0,false) }
        } else { next = gw_create(2048,2048,30) }
        guard let next else {status = "無法讀取此專案，原畫布保留";return}
        pad?.end(true)
        timer?.invalidate()
        gw_drop(core);core = next;revision += 1;changed();pad?.setNeedsDisplay()
    }
}
struct ExportItem: Identifiable { let id = UUID();let url:URL }
struct ExportPicker: UIViewControllerRepresentable {
    let file:URL
    func makeUIViewController(context:Context) -> UIDocumentPickerViewController {
        UIDocumentPickerViewController(forExporting:[file],asCopy:true)
    }
    func updateUIViewController(_ controller:UIDocumentPickerViewController, context:Context) {}
}
@MainActor
struct Workspace:View {
    @ObservedObject var doc:Drawing
    @State private var load = false
    @State private var confirm = false
    @State private var pending:URL?
    var body:some View {
        VStack(spacing:8) {
            HStack {
                Text("Irism(IriSpectrum)").font(.headline)
                Button("復原"){doc.action(2)}.disabled(gw_info(doc.core,7)==0)
                Button("重做"){doc.action(3)}.disabled(gw_info(doc.core,8)==0)
                Spacer()
                Button("新增"){pending=nil;confirm=true}
                Button("開啟"){load=true}
                Button("另存"){doc.export(false)}
                Button("PNG"){doc.export(true)}
            }.padding(.horizontal)
            ScrollView(.horizontal,showsIndicators:false) {
                HStack {
                    Picker("畫筆",selection:$doc.tool){
                        Text("墨筆").tag(0);Text("鉛筆").tag(1);Text("橡皮擦").tag(2)
                    }.pickerStyle(.segmented).frame(width:222)
                    Text("\(Int(doc.radius)) px")
                    Slider(value:$doc.radius,in:1...256,step:1).frame(width:130)
                    Text("\(Int(doc.opacity*100))%")
                    Slider(value:$doc.opacity,in:0.01...1).frame(width:100)
                    ForEach([0x232b32,0x637384,0xfffcf6,0xa13447,0xeb7047,0xf7bd46,0x246855,0x46a59f,0x486cd7,0x9262ac] as [UInt32],id:\.self){ c in
                        Button {
                            doc.color = c
                            if doc.tool == 2 { doc.tool = 0 }
                        } label:{
                            Circle().fill(Color(red:Double(c>>16)/255,green:Double((c>>8)&255)/255,blue:Double(c&255)/255))
                                .frame(width:29,height:29).padding(3)
                                .overlay(Circle().stroke(.primary,lineWidth:doc.color==c ? 2:0))
                        }.accessibilityLabel(String(format:"#%06X",c))
                    }
                }.padding(.horizontal)
            }
            DrawingView(doc:doc)
            HStack {
                Picker("圖層",selection:Binding(get:{doc.active},set:{doc.action(4,$0)})){
                    ForEach(0..<doc.layers,id:\.self){ i in Text("圖層 \(i+1)").tag(i) }
                }
                Button(doc.visible ? "隱藏此層":"顯示此層"){doc.action(5)}
                Spacer()
                Text(doc.status).font(.caption)
                Button("置中"){doc.pad?.resetView()}
            }.padding(.horizontal)
        }.padding(.vertical,10).tint(Color(red:0.08,green:0.42,blue:0.33))
        .sheet(item:$doc.output){item in ExportPicker(file:item.url)}
        .fileImporter(isPresented:$load,allowedContentTypes:[.data]){ result in
            if case .success(let url) = result { pending=url;confirm=true }
        }
        .alert("取代目前工作階段？",isPresented:$confirm){
            Button("取消",role:.cancel){}
            Button("繼續",role:.destructive){doc.replace(pending);doc.pad?.resetView()}
        } message:{Text("目前的畫稿將被取代，重要作品請先另存。")}
    }
}
@MainActor
struct DrawingView:UIViewRepresentable {
    let doc:Drawing
    func makeUIView(context:Context)->Pad {let p=Pad(doc);doc.pad=p;return p}
    func updateUIView(_ uiView:Pad,context:Context){}
}
final class Pad:UIView,UIGestureRecognizerDelegate {
    let doc:Drawing
    private var live:UITouch?
    private var zoom:CGFloat=1, move=CGPoint.zero
    init(_ d:Drawing) {
        doc=d;super.init(frame:.zero)
        isMultipleTouchEnabled=true;isOpaque=true;contentMode = .redraw
        let pan=UIPanGestureRecognizer(target:self,action:#selector(drag(_:)))
        pan.minimumNumberOfTouches=2
        let pinch=UIPinchGestureRecognizer(target:self,action:#selector(resize(_:)))
        for g:UIGestureRecognizer in [pan,pinch] {
            g.allowedTouchTypes=[NSNumber(value:UITouch.TouchType.direct.rawValue)]
            g.delegate=self;g.cancelsTouchesInView=false;addGestureRecognizer(g)
        }
    }
    required init?(coder:NSCoder){fatalError()}
    func gestureRecognizer(_ gestureRecognizer:UIGestureRecognizer,shouldRecognizeSimultaneouslyWith other:UIGestureRecognizer)->Bool{true}
    override func gestureRecognizerShouldBegin(_ gestureRecognizer:UIGestureRecognizer)->Bool{live==nil}
    var paper:CGRect{
        let w=CGFloat(doc.width),h=CGFloat(doc.height)
        let f=max(0.01,min((bounds.width-34)/w,(bounds.height-34)/h))*zoom
        return CGRect(x:(bounds.width-w*f)/2+move.x,y:(bounds.height-h*f)/2+move.y,width:w*f,height:h*f)
    }
    func resetView(){zoom=1;move = .zero;setNeedsDisplay()}
    @objc private func drag(_ g:UIPanGestureRecognizer){
        guard live==nil else{return}
        let v=g.translation(in:self);move.x+=v.x;move.y+=v.y;g.setTranslation(.zero,in:self);setNeedsDisplay()
    }
    @objc private func resize(_ g:UIPinchGestureRecognizer){
        guard live==nil else{return}
        let pt=g.location(in:self),old=paper
        zoom=min(24,max(0.15,zoom*g.scale));g.scale=1
        let next=paper
        move.x+=pt.x-next.minX-(pt.x-old.minX)*next.width/old.width
        move.y+=pt.y-next.minY-(pt.y-old.minY)*next.height/old.height
        setNeedsDisplay()
    }
    private func position(_ touch:UITouch)->(Float,Float,Float){
        let p=touch.preciseLocation(in:self),r=paper
        let force = touch.type == .pencil && touch.maximumPossibleForce > 0 ? touch.force / touch.maximumPossibleForce : 1
        return (Float((p.x-r.minX)*CGFloat(doc.width)/r.width),Float((p.y-r.minY)*CGFloat(doc.height)/r.height),Float(max(0.01, min(1,force))))
    }
    private func draws(_ t: UITouch) -> Bool {
        #if targetEnvironment(simulator)
        // Simulated mouse drags can arrive as direct touches.
        if t.type == .direct { return true }
        #endif
        return t.type == .pencil || t.type == .indirectPointer
    }
    override func touchesBegan(_ touches:Set<UITouch>,with event:UIEvent?){
        guard live==nil,let t=touches.first(where:draws),paper.contains(t.location(in:self)) else{return}
        let (x,y,p)=position(t)
        if gw_begin(doc.core,x,y,p,UInt32(doc.tool),Float(doc.radius),doc.color,UInt8(doc.opacity*255)){live=t;setNeedsDisplay()}
    }
    override func touchesMoved(_ touches:Set<UITouch>,with event:UIEvent?){
        guard let t=live,touches.contains(t) else{return}
        for point in event?.coalescedTouches(for:t) ?? [t]{
            let (x,y,p)=position(point);gw_move(doc.core,x,y,p)
        }
        setNeedsDisplay()
    }
    func end(_ cancel:Bool){
        if live != nil {live=nil;doc.action(cancel ? 1:0);setNeedsDisplay()}
    }
    override func touchesEnded(_ touches:Set<UITouch>,with event:UIEvent?){
        if let t=live,touches.contains(t) {touchesMoved(touches,with:event);end(false)}
    }
    override func touchesCancelled(_ touches:Set<UITouch>,with event:UIEvent?){
        if let t=live,touches.contains(t){end(true)}
    }
    override func draw(_ rect:CGRect){
        guard let c=UIGraphicsGetCurrentContext(),let bytes=gw_pixels(doc.core) else{return}
        c.setFillColor(UIColor(white:0.87,alpha:1).cgColor);c.fill(bounds)
        let w=doc.width,h=doc.height
        let data=Data(bytes:bytes,count:w*h*4)
        guard let provider=CGDataProvider(data:data as CFData),
              let image=CGImage(width:w,height:h,bitsPerComponent:8,bitsPerPixel:32,bytesPerRow:w*4,
                    space:CGColorSpace(name:CGColorSpace.sRGB)!,bitmapInfo:CGBitmapInfo(rawValue:CGImageAlphaInfo.noneSkipLast.rawValue),provider:provider,decode:nil,shouldInterpolate:true,intent:.defaultIntent) else{return}
        UIImage(cgImage:image).draw(in:paper)
    }
}
