import AppKit
import CryptoKit

// CryptoKit supplies the hash implementation. The compiled catalogue in Rust
// decides how to split, validate and publish files. Never trust an HTTP digest.
private func atlasSHA(_ context:UnsafeMutableRawPointer?,_ bytes:UnsafePointer<UInt8>?,
                      _ length:Int,_ output:UnsafeMutablePointer<UInt8>?)->Bool {
    guard let bytes,let output,(0...16_777_216).contains(length) else {return false}
    var hash=SHA256()
    hash.update(bufferPointer:UnsafeRawBufferPointer(start:bytes,count:length))
    let digest=hash.finalize()
    for (index,b) in digest.enumerated() {output[index]=b}
    return true
}

private struct AtlasPart:Sendable {
    static let total:UInt64=8_432_880_846
    static let reserve:UInt64=128*1024*1024
    let url:URL
    let length:Int
    let range:String
    let capacity:UInt64
    init?(_ descriptor:[UInt64]) {
        guard descriptor.count==4 else {return nil}
        let volume=descriptor[0],offset=descriptor[1],n=descriptor[2]
        let size:UInt64=volume==5 ? 1_632_880_846:1_700_000_000
        guard (1...5).contains(volume),(1...16_777_216).contains(n),offset<=size-n,
              descriptor[3]<=Self.total-n,
              let address=URL(string:"https://github.com/cuffuuguu/Irism/releases/download/reference-data1/Irism-reference-data1-0\(volume).bin") else {return nil}
        url=address;length=Int(n);capacity=size
        range="\(offset)-\(offset+n-1)"
    }
    static func allowsRedirect(_ address:URL)->Bool {
        address.scheme=="https" && address.port==nil && address.user==nil && address.password==nil &&
        address.fragment==nil && ["release-assets.githubusercontent.com","objects.githubusercontent.com"].contains(address.host ?? "")
    }
    func request(_ destination:URL)->URLRequest {
        var r=URLRequest(url:destination)
        r.setValue("bytes="+range,forHTTPHeaderField:"Range")
        r.setValue("identity",forHTTPHeaderField:"Accept-Encoding")
        r.setValue("Irism-macOS",forHTTPHeaderField:"User-Agent")
        return r
    }
    func accepts(_ response:HTTPURLResponse)->Bool {
        guard let destination=response.url,destination==url || Self.allowsRedirect(destination),
              response.statusCode==206,response.value(forHTTPHeaderField:"Content-Range")=="bytes \(range)/\(capacity)",
              (response.value(forHTTPHeaderField:"Content-Encoding") ?? "identity").lowercased()=="identity" else {return false}
        let bytes=response.expectedContentLength
        return bytes == -1 || bytes == Int64(length)
    }
    static func enough(_ available:UInt64,_ verified:UInt64)->Bool {
        verified<=total && available>=total-verified+reserve
    }
}

// There is exactly one in-flight range request. Data delegate callbacks are
// serialized. Only the worker waits for completion, never the drawing thread.
private final class AtlasTransfer:NSObject,URLSessionDataDelegate,@unchecked Sendable {
    enum Event:Sendable {
        case verifying(UInt64)
        case downloading(UInt64)
        case noSpace(UInt64,UInt64)
        case paused
        case failed
        case ready
    }
    private let lock=NSLock()
    private var cancelled=false
    private var current:URLSessionDataTask?
    private let ended=DispatchSemaphore(value:0)
    private var expected:AtlasPart?
    private var body=Data()
    private var accepted=false
    private var complete=false
    private var stopped:Bool {
        lock.lock();defer {lock.unlock()}
        return cancelled
    }
    func stop() {
        lock.lock()
        cancelled=true
        let task=current
        lock.unlock()
        task?.cancel()
    }
    func urlSession(_ session:URLSession,task:URLSessionTask,willPerformHTTPRedirection response:HTTPURLResponse,
                    newRequest request:URLRequest,completionHandler:@escaping @Sendable (URLRequest?)->Void) {
        guard !stopped,let address=request.url,AtlasPart.allowsRedirect(address) else {completionHandler(nil);return}
        completionHandler(expected?.request(address))
    }
    func urlSession(_ session:URLSession,dataTask:URLSessionDataTask,didReceive response:URLResponse,
                    completionHandler:@escaping @Sendable (URLSession.ResponseDisposition)->Void) {
        guard !stopped,let reply=response as? HTTPURLResponse,expected?.accepts(reply)==true else {
            completionHandler(.cancel);return
        }
        accepted=true
        completionHandler(.allow)
    }
    func urlSession(_ session:URLSession,dataTask:URLSessionDataTask,didReceive data:Data) {
        guard !stopped,accepted,let expected,data.count<=expected.length-body.count else {
            accepted=false;dataTask.cancel();return
        }
        body.append(data)
    }
    func urlSession(_ session:URLSession,task:URLSessionTask,didCompleteWithError error:Error?) {
        complete=accepted && error==nil && body.count==expected?.length
        ended.signal()
    }
    private func read(_ part:AtlasPart,using session:URLSession)->Bool {
        expected=part;accepted=false;complete=false
        body.removeAll(keepingCapacity:true)
        body.reserveCapacity(part.length)
        let task=session.dataTask(with:part.request(part.url))
        lock.lock()
        if cancelled {lock.unlock();task.cancel();return false}
        current=task
        lock.unlock()
        task.resume()
        ended.wait()
        lock.lock()
        current=nil
        lock.unlock()
        return complete && !stopped
    }
    static func space(_ parent:URL)->UInt64? {
        let properties=try? FileManager.default.attributesOfFileSystem(forPath:parent.path)
        return (properties?[.systemFreeSize] as? NSNumber)?.uint64Value
    }
    func run(_ destination:URL,progress:@Sendable (Event)->Void)->Event {
        let fm=FileManager.default
        let parent=destination.deletingLastPathComponent()
        do {
            try fm.createDirectory(at:parent,withIntermediateDirectories:true,attributes:[.posixPermissions:0o700])
            let attrs=try parent.resourceValues(forKeys:[.isDirectoryKey,.isSymbolicLinkKey])
            guard attrs.isDirectory==true,attrs.isSymbolicLink != true else {return .failed}
        } catch {return .failed}
        guard let job=destination.path.withCString({iw_atlas_open($0)}) else {return .failed}
        defer {iw_atlas_close(job)}
        guard iw_atlas_set_sha256(job,atlasSHA,nil) else {return .failed}
        let config=URLSessionConfiguration.ephemeral
        config.httpCookieStorage=nil
        config.urlCredentialStorage=nil
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        config.urlCache=nil
        config.timeoutIntervalForRequest=45
        config.timeoutIntervalForResource=240
        let queue=OperationQueue()
        queue.maxConcurrentOperationCount=1
        queue.qualityOfService = .utility
        let session=URLSession(configuration:config,delegate:self,delegateQueue:queue)
        defer {session.invalidateAndCancel()}
        var descriptor=[UInt64](repeating:0,count:4)
        while !stopped {
            let state=iw_atlas_next(job,&descriptor)
            if stopped {return .paused}
            let done=descriptor[3]
            guard done<=AtlasPart.total else {return .failed}
            switch state {
            case 0:return .ready
            case 2:progress(.verifying(done))
            case 1:
                guard let part=AtlasPart(descriptor),let available=Self.space(parent) else {return .failed}
                guard AtlasPart.enough(available,done) else {return .noSpace(available,AtlasPart.total-done+AtlasPart.reserve)}
                progress(.downloading(done))
                guard read(part,using:session) else {return stopped ? .paused:.failed}
                guard body.withUnsafeBytes({ (ptr:UnsafeRawBufferPointer) in
                    iw_atlas_write(job,ptr.bindMemory(to:UInt8.self).baseAddress,.init(ptr.count))
                }) else {return .failed}
            default:return .failed
            }
        }
        return .paused
    }
}

@MainActor
final class AtlasDownload:NSObject {
    var onLoad:((URL)->Bool)?
    private let window=NSPanel(contentRect:NSRect(x:0,y:0,width:480,height:242),
                               styleMask:[.titled,.closable,.utilityWindow],backing:.buffered,defer:false)
    private let status=NSTextField(labelWithString:"")
    private let detail=NSTextField(labelWithString:"")
    private let progress=NSProgressIndicator()
    private let primary=NSButton(),cancel=NSButton()
    private var work:AtlasTransfer?
    private var ready=false
    private let cache=FileManager.default.urls(for:.applicationSupportDirectory,in:.userDomainMask)
        .first?.appendingPathComponent("Irism/Atlas/data1",isDirectory:true)
    private static func size(_ bytes:UInt64)->String {
        ByteCountFormatter.string(fromByteCount:Int64(clamping:bytes),countStyle:.decimal)
    }
    override init() {
        super.init()
        window.isReleasedWhenClosed=false
        window.title=L10n.t("參考庫")
        window.isFloatingPanel=true
        window.center()
        guard let body=window.contentView else {return}
        func place(_ view:NSView,_ x:CGFloat,_ y:CGFloat,_ w:CGFloat,_ h:CGFloat) {
            view.frame=NSRect(x:x,y:y,width:w,height:h)
            body.addSubview(view)
        }
        let amount=NSTextField(labelWithString:L10n.t("參考庫")+"   ·   "+Self.size(AtlasPart.total))
        amount.font = .systemFont(ofSize:16,weight:.semibold)
        place(amount,20,200,440,26)
        let purpose=NSTextField(wrappingLabelWithString:L10n.t("用於人偶姿勢與光影參考。不下載也能繪圖。")+"\n"+L10n.t("只會在同意後連線；再次開啟可續傳。"))
        purpose.font = .systemFont(ofSize:12)
        place(purpose,20,139,440,57)
        progress.isIndeterminate=false
        progress.minValue=0
        progress.maxValue=Double(AtlasPart.total)
        place(progress,20,112,440,15)
        status.font = .systemFont(ofSize:12,weight:.medium)
        place(status,20,84,440,23)
        detail.font = .monospacedDigitSystemFont(ofSize:11,weight:.regular)
        detail.textColor = .secondaryLabelColor
        detail.lineBreakMode = .byTruncatingMiddle
        place(detail,20,62,440,20)
        for b in [primary,cancel] {b.target=self;b.bezelStyle = .rounded}
        primary.action = #selector(startOrPause)
        cancel.action = #selector(cancelAndClose)
        place(cancel,15,14,210,32)
        place(primary,235,14,228,32)
        cancel.title=L10n.t("略過")
        primary.title=L10n.t("背景下載")
        if let cache {
            let exists=FileManager.default.fileExists(atPath:cache.path)
            if exists {primary.title=L10n.t("續傳")}
            status.stringValue=cache.path
            status.lineBreakMode = .byTruncatingMiddle
            if let free=AtlasTransfer.space(FileManager.default.homeDirectoryForCurrentUser) {
                detail.stringValue=L10n.t("可用")+"  "+Self.size(free)
            }
        } else {primary.isEnabled=false;status.stringValue=L10n.t("無法使用暫存空間")}
    }
    func show() {window.makeKeyAndOrderFront(nil)}
    @objc private func startOrPause() {
        guard let cache else {return}
        if let work {
            primary.isEnabled=false
            work.stop()
            return
        }
        if ready {
            if onLoad?(cache)==true {window.orderOut(nil)}
            return
        }
        let task=AtlasTransfer()
        work=task
        primary.title=L10n.t("暫停")
        cancel.title=L10n.t("取消下載")
        status.stringValue=L10n.t("檢查可用空間…")
        progress.doubleValue=0
        DispatchQueue.global(qos:.utility).async { [weak self] in
            let notify:@Sendable (AtlasTransfer.Event)->Void={ [weak self] event in
                DispatchQueue.main.async {self?.display(event,for:task)}
            }
            notify(task.run(cache,progress:notify))
        }
    }
    @objc private func cancelAndClose() {
        if let work {work.stop();primary.isEnabled=false}
        window.orderOut(nil)
    }
    private func display(_ event:AtlasTransfer.Event,for task:AtlasTransfer) {
        guard work === task else {return}
        func update(_ title:String,_ done:UInt64) {
            progress.doubleValue=Double(done)
            status.stringValue=L10n.t(title)
            detail.stringValue=Self.size(done)+"  /  "+Self.size(AtlasPart.total)+"    ·    "+L10n.t("剩餘")+"  "+Self.size(AtlasPart.total-done)
        }
        switch event {
        case .verifying(let done):update("驗證中…",done);return
        case .downloading(let done):update("下載中…",done);return
        case .paused:status.stringValue=L10n.t("已暫停")
        case .failed:status.stringValue=L10n.t("下載失敗或檔案驗證未通過。")
        case .noSpace(let free,let needed):
            status.stringValue=L10n.t("可用空間不足")
            detail.stringValue=L10n.t("可用")+"  "+Self.size(free)+"    ·    "+L10n.t("需要")+"  "+Self.size(needed)
        case .ready:
            ready=true
            progress.doubleValue=Double(AtlasPart.total)
            status.stringValue=L10n.t("參考庫已就緒")
            detail.stringValue=cache?.path ?? ""
            detail.toolTip=cache?.path
        }
        work=nil
        primary.isEnabled=true
        primary.title=L10n.t(ready ? "載入":"續傳")
        cancel.title=L10n.t("關閉")
    }
    static func smoke()->Bool {
        // Synthetic requests and private local cache only. Never create a URLSession task.
        guard let part=AtlasPart([5,1_632_880_843,3,AtlasPart.total-3]),
              !AtlasPart.enough(AtlasPart.reserve+2,AtlasPart.total-3),
              AtlasPart.enough(AtlasPart.reserve+3,AtlasPart.total-3),
              AtlasPart([0,0,1,0])==nil,AtlasPart([1,0,16_777_217,0])==nil,
              let http=URL(string:"http://objects.githubusercontent.com/data"),
              let spoof=URL(string:"https://release-assets.githubusercontent.com.example.org/file"),
              !AtlasPart.allowsRedirect(http),!AtlasPart.allowsRedirect(spoof) else {return false}
        let fields=["Content-Range":"bytes 1632880843-1632880845/1632880846","Content-Length":"3"]
        guard let good=HTTPURLResponse(url:part.url,statusCode:206,httpVersion:"HTTP/1.1",headerFields:fields),
              let wrong=HTTPURLResponse(url:part.url,statusCode:200,httpVersion:"HTTP/1.1",headerFields:fields),
              part.accepts(good),!part.accepts(wrong) else {return false}
        var hash=[UInt8](repeating:0,count:32)
        guard atlasSHA(nil,Array("abc".utf8),3,&hash),hash.prefix(4).elementsEqual([0xba,0x78,0x16,0xbf]) else {return false}
        let fm=FileManager.default
        let root=fm.temporaryDirectory.appendingPathComponent(UUID().uuidString,isDirectory:true)
        do {try fm.createDirectory(at:root,withIntermediateDirectories:false)} catch {return false}
        defer {try? fm.removeItem(at:root)}
        let local=root.appendingPathComponent("data1",isDirectory:true)
        for _ in 0..<2 {
            guard let job=local.path.withCString({iw_atlas_open($0)}) else {return false}
            defer {iw_atlas_close(job)}
            var descriptor=[UInt64](repeating:0,count:4)
            guard iw_atlas_set_sha256(job,atlasSHA,nil),iw_atlas_next(job,&descriptor)==1,
                  descriptor[0]==1,descriptor[1]==0,descriptor[3]==0,AtlasPart(descriptor) != nil else {return false}
        }
        return true
    }
}
