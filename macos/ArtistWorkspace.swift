import AppKit
import ImageIO
import UniformTypeIdentifiers

// Neither the independent reference nor the secondary view owns a mutable
// document handle. Only the selected display colour goes back to the host.
@MainActor
private final class ReferenceSurface:NSView {
    var image:CGImage? {didSet {needsDisplay=true}}
    var sampled:((UInt32)->Void)?
    var picker=false
    var flip=false {didSet {needsDisplay=true}}
    private var anchor:CGPoint?
    private var zoom:CGFloat=1
    private var shift=CGPoint.zero
    override var isFlipped:Bool {true}
    override var isOpaque:Bool {true}
    private var sheet:CGRect {
        guard let image else {return .zero}
        let w=CGFloat(image.width),h=CGFloat(image.height)
        let k=zoom*max(0,min((bounds.width-18)/w,(bounds.height-18)/h))
        return CGRect(x:bounds.midX+shift.x-w*k/2,y:bounds.midY+shift.y-h*k/2,width:w*k,height:h*k)
    }
    override func draw(_ dirtyRect:NSRect) {
        InkDesk.field.setFill()
        NSBezierPath(rect:bounds).fill()
        let rect=sheet
        guard !rect.isEmpty,let image,let c=NSGraphicsContext.current?.cgContext else {return}
        c.saveGState()
        c.setFillColor(NSColor.white.cgColor)
        c.fill(rect)
        c.translateBy(x:flip ? rect.maxX:rect.minX,y:rect.maxY)
        c.scaleBy(x:flip ? -1:1,y:-1)
        c.interpolationQuality=rect.width>CGFloat(image.width)*2 ? .none:.medium
        c.draw(image,in:CGRect(origin:.zero,size:rect.size))
        c.restoreGState()
    }
    func fit() {shift = .zero; zoom=1;needsDisplay=true}
    func scale(_ k:CGFloat,at point:CGPoint?=nil) {
        guard k.isFinite,k>0 else {return}
        let p=point ?? CGPoint(x:bounds.midX,y:bounds.midY)
        let next=max(0.05,min(64,zoom*k))
        let x=p.x-bounds.midX,y=p.y-bounds.midY
        shift=CGPoint(x:x-(x-shift.x)*next/zoom,y:y-(y-shift.y)*next/zoom)
        zoom=next
        needsDisplay=true
    }
    func sample(_ p:CGPoint)->UInt32? {
        let r=sheet
        guard let image,!r.isEmpty,r.contains(p),
              let space=CGColorSpace(name:CGColorSpace.sRGB) else {return nil}
        let x=min(image.width-1,Int((p.x-r.minX)/r.width*CGFloat(image.width)))
        let y=min(image.height-1,Int((p.y-r.minY)/r.height*CGFloat(image.height)))
        let px=CGRect(x:flip ? image.width-1-x:x,y:y,width:1,height:1)
        guard let pixel=image.cropping(to:px) else {return nil}
        var data=[UInt8](repeating:255,count:4)
        let ok=data.withUnsafeMutableBytes { (bytes:UnsafeMutableRawBufferPointer) -> Bool in
            guard let c=CGContext(data:bytes.baseAddress,width:1,height:1,bitsPerComponent:8,bytesPerRow:4,
                                  space:space,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue) else {return false}
            c.draw(pixel,in:CGRect(x:0,y:0,width:1,height:1))
            return true
        }
        guard ok else {return nil}
        return UInt32(data[0])<<16 | UInt32(data[1])<<8 | UInt32(data[2])
    }
    private func point(_ event:NSEvent)->CGPoint {convert(event.locationInWindow,from:nil)}
    private func pick(_ event:NSEvent) {if let rgb=sample(point(event)){sampled?(rgb)}}
    override func mouseDown(with e:NSEvent) {
        if picker || e.modifierFlags.contains(.option) {pick(e)}
        else if e.clickCount==2 {fit()}
        else {anchor=point(e)}
    }
    override func mouseDragged(with e:NSEvent) {
        guard let old=anchor else {pick(e);return}
        let p=point(e)
        shift.x+=p.x-old.x;shift.y+=p.y-old.y
        anchor=p;needsDisplay=true
    }
    override func mouseUp(with e:NSEvent) {anchor=nil}
    override func rightMouseDown(with e:NSEvent) {pick(e)}
    override func rightMouseDragged(with e:NSEvent) {pick(e)}
    override func scrollWheel(with e:NSEvent) {
        if e.hasPreciseScrollingDeltas && !e.modifierFlags.contains(.command) {
            shift.x+=e.scrollingDeltaX;shift.y+=e.scrollingDeltaY;needsDisplay=true
        } else {
            scale(CGFloat(pow(1.1,Double(max(-8,min(8,e.scrollingDeltaY))))),at:point(e))
        }
    }
    override func magnify(with e:NSEvent) {scale(1+e.magnification,at:point(e))}
}

@MainActor
final class ReferenceWindow:NSObject,NSWindowDelegate {
    private let panel=NSPanel(contentRect:NSRect(x:0,y:0,width:420,height:400),
                              styleMask:[.titled,.closable,.resizable,.utilityWindow],backing:.buffered,defer:false)
    private let surface=ReferenceSurface()
    private let live:Bool
    private weak var previous:Drawing?
    private var page:Int?
    private var last:TimeInterval=0
    init(live:Bool,sample:@escaping (UInt32)->Void) {
        self.live=live
        super.init()
        panel.isReleasedWhenClosed=false
        panel.delegate=self
        panel.isFloatingPanel=true
        panel.hidesOnDeactivate=true
        panel.contentMinSize=NSSize(width:380,height:200)
        panel.title=L10n.t(live ? "第二檢視":"參考圖片")
        panel.setFrameAutosaveName(live ? "Irism.second":"Irism.reference")
        guard let body=panel.contentView else {return}
        surface.sampled=sample
        surface.toolTip=L10n.t("拖曳平移、滾輪縮放、右鍵取色。")
        surface.frame=NSRect(x:0,y:0,width:body.bounds.width,height:body.bounds.height-36)
        surface.autoresizingMask=[.width,.height]
        body.addSubview(surface)
        let names=["−","＋",L10n.t("置中"),L10n.t("左右翻轉"),L10n.t("取色")]
        let row=NSStackView()
        row.orientation = .horizontal
        row.spacing=4
        row.frame=NSRect(x:7,y:body.bounds.height-32,width:body.bounds.width-14,height:26)
        row.autoresizingMask=[.width,.minYMargin]
        for (i,n) in names.enumerated() {
            let button=NSButton(title:n,target:self,action:#selector(command(_:)))
            button.tag=i;button.bezelStyle = .rounded
            button.font = .systemFont(ofSize:12)
            if i>=3 {button.setButtonType(.pushOnPushOff)}
            row.addArrangedSubview(button)
        }
        body.addSubview(row)
    }
    @objc private func command(_ b:NSButton) {
        switch b.tag {
        case 0:surface.scale(0.8)
        case 1:surface.scale(1.25)
        case 2:surface.fit()
        case 3:surface.flip=b.state == .on
        case 4:surface.picker=b.state == .on
        default:break
        }
    }
    func windowWillClose(_ notification:Notification) {
        surface.image=nil
        previous=nil
        page=nil
        last=0
    }
    private static func decodeReference(_ url:URL)->CGImage? {
        let edge=65536
        let area=256_000_000
        let minimum=1
        guard url.isFileURL,
              let props=try? url.resourceValues(forKeys:[.fileSizeKey,.isRegularFileKey]),
              props.isRegularFile == true,let bytes=props.fileSize,bytes <= 256*1024*1024,
              let src=CGImageSourceCreateWithURL(url as CFURL,nil), let type=CGImageSourceGetType(src),
              ["public.png","public.jpeg","public.tiff","org.webmproject.webp","public.webp"].contains(type as String),
              let data=CGImageSourceCopyPropertiesAtIndex(src,0,nil) as? [CFString:Any],
              let w=data[kCGImagePropertyPixelWidth] as? Int,let h=data[kCGImagePropertyPixelHeight] as? Int,
              (minimum...edge).contains(w), (minimum...edge).contains(h), w*h <= area else {return nil}
        let options:[CFString:Any]=[kCGImageSourceCreateThumbnailFromImageAlways:true,
            kCGImageSourceCreateThumbnailWithTransform:true,kCGImageSourceThumbnailMaxPixelSize:4096]
        guard let image=CGImageSourceCreateThumbnailAtIndex(src,0,options as CFDictionary),
              min(image.width,image.height) >= minimum else {return nil}
        return image
    }

    func show(_ host:Studio) {
        if live {
            panel.orderFront(nil)
            host.canvas.requestPreview()
        } else {
            let picker=NSOpenPanel()
            picker.title=L10n.t("開啟參考圖…")
            picker.allowedContentTypes=[.png,.jpeg,.tiff,.webP]
            guard picker.runModal() == .OK,let url=picker.url else {return}
            guard let image=Self.decodeReference(url) else {
                let alert=NSAlert();alert.messageText=L10n.t("無法讀取此檔案")
                alert.runModal()
                return
            }
            surface.fit()
            surface.image=image
            panel.title=L10n.t("參考圖片")+" · "+url.lastPathComponent
            panel.orderFront(nil)
        }
    }
    func update(_ frame:CGImage,from canvas:Canvas) {
        guard live,panel.isVisible else {return}
        let now=ProcessInfo.processInfo.systemUptime
        if previous !== canvas.document || page != canvas.document.info(240) {
            previous=canvas.document;page=canvas.document.info(240)
            surface.fit();surface.image=nil
        } else if canvas.interacting && now-last<0.065 {return}
        last=now
        // Do not retain a full-resolution drawing between strokes.
        let factor=min(1,2048/CGFloat(max(frame.width,frame.height)))
        let w=max(1,Int(CGFloat(frame.width)*factor)),h=max(1,Int(CGFloat(frame.height)*factor))
        guard let space=CGColorSpace(name:CGColorSpace.sRGB),
              let c=CGContext(data:nil,width:w,height:h,bitsPerComponent:8,bytesPerRow:w*4,
                              space:space,bitmapInfo:CGImageAlphaInfo.noneSkipLast.rawValue) else {return}
        c.interpolationQuality = .medium
        c.draw(frame,in:CGRect(x:0,y:0,width:w,height:h))
        surface.image=c.makeImage()
        panel.title=L10n.t("第二檢視")+" · "+canvas.document.name
    }
    static func smoke()->Bool {
        let view=ReferenceSurface(frame:NSRect(x:0,y:0,width:218,height:118))
        guard let rgb=CGColorSpace(name:CGColorSpace.sRGB),let c=CGContext(data:nil,width:2,height:1,bitsPerComponent:8,bytesPerRow:8,
                        space:rgb,bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue) else {return false}
        c.setFillColor(InkDesk.rgb(0xff0000).cgColor);c.fill(CGRect(x:0,y:0,width:1,height:1))
        c.setFillColor(InkDesk.rgb(0x0000ff).cgColor);c.fill(CGRect(x:1,y:0,width:1,height:1))
        view.image=c.makeImage()
        let p=CGPoint(x:42,y:58)
        guard view.sample(p)==0xff0000 else {return false}
        view.scale(3,at:p)
        guard view.sample(p)==0xff0000 else {return false}
        view.flip=true
        return view.sample(p)==0xff && view.sample(CGPoint(x:-500,y:-500))==nil
    }
}
