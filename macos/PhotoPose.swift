import AppKit
import ImageIO
import Vision

// Only the reviewed points cross the document boundary.
@MainActor
final class PhotoPose: NSView {
    private let photo: CGImage
    private let baseline:[Float]
    private let detected:Bool
    private var points:[Float]
    private var active=0
    private var tracking=false
    private var paper=NSRect.zero
    private let picker=NSPopUpButton(frame:.zero,pullsDown:false)
    private weak var applyButton:NSButton?
    private let parents=[0,1,2,1,4,5,6,1,8,9,10,0,12,13,14,0,16,17,18]

    private init(_ image:CGImage,_ estimate:[Float]?) {
        photo=image
        var start:[Float]=[
            0.50,0.52,0.50,0.30,0.50,0.20,0.50,0.11,
            0.35,0.23,0.30,0.38,0.27,0.50,0.26,0.55,
            0.65,0.23,0.70,0.38,0.73,0.50,0.74,0.55,
            0.42,0.52,0.40,0.72,0.38,0.91,0.33,0.95,
            0.58,0.52,0.60,0.72,0.62,0.91,0.67,0.95]
        let scale=min(1.5,Float(image.height)/Float(image.width)*0.68)
        for i in stride(from:0,to:40,by:2) {start[i]=0.5+(start[i]-0.5)*scale}
        detected=estimate != nil
        baseline=estimate ?? start
        points=baseline
        let screen=NSScreen.main?.visibleFrame.size ?? NSSize(width:800,height:640)
        let w=min(560,max(320,screen.width*0.6))
        let h=min(620,max(240,screen.height-246))
        super.init(frame:NSRect(x:0,y:0,width:w,height:h))
        picker.addItems(withTitles:[L10n.t("骨盆"),L10n.t("胸腔"),L10n.t("頸部"),L10n.t("頭部"),
            L10n.t("右肩"),L10n.t("右肘"),L10n.t("右腕"),L10n.t("右手"),
            L10n.t("左肩"),L10n.t("左肘"),L10n.t("左腕"),L10n.t("左手"),
            L10n.t("右髖"),L10n.t("右膝"),L10n.t("右踝"),L10n.t("右腳尖"),
            L10n.t("左髖"),L10n.t("左膝"),L10n.t("左踝"),L10n.t("左腳尖")])
        picker.frame=NSRect(x:0,y:0,width:w-116,height:30)
        picker.target=self
        picker.action=#selector(chooseJoint)
        addSubview(picker)
        let reset=NSButton(title:L10n.t("重設"),target:self,action:#selector(resetJoints))
        reset.frame=NSRect(x:w-108,y:0,width:108,height:30)
        addSubview(reset)
    }
    required init?(coder:NSCoder) {return nil}

    private static func decode(_ url:URL)->CGImage? {
        guard url.isFileURL,
              let props=try? url.resourceValues(forKeys:[.fileSizeKey,.isRegularFileKey]),
              props.isRegularFile == true,let bytes=props.fileSize,bytes <= 32*1024*1024,
              let src=CGImageSourceCreateWithURL(url as CFURL,nil), let type=CGImageSourceGetType(src),
              ["public.png","public.jpeg","public.tiff","org.webmproject.webp","public.webp"].contains(type as String),
              let data=CGImageSourceCopyPropertiesAtIndex(src,0,nil) as? [CFString:Any],
              let w=data[kCGImagePropertyPixelWidth] as? Int,let h=data[kCGImagePropertyPixelHeight] as? Int,
              (32...8192).contains(w), (32...8192).contains(h), w*h <= 16_000_000 else {return nil}
        let options:[CFString:Any]=[kCGImageSourceCreateThumbnailFromImageAlways:true,
            kCGImageSourceCreateThumbnailWithTransform:true,kCGImageSourceThumbnailMaxPixelSize:1440]
        guard let image=CGImageSourceCreateThumbnailAtIndex(src,0,options as CFDictionary),
              min(image.width,image.height) >= 32 else {return nil}
        return image
    }

    // Vision returns head, torso and limb joints. Hands, toes and upper
    // chest are extrapolated guide points that can be repositioned.
    nonisolated private static func detect(_ image:CGImage)->[Float]? {
        let request=VNDetectHumanBodyPoseRequest()
        let handler=VNImageRequestHandler(cgImage:image,options:[:])
        do {try handler.perform([request])} catch {return nil}
        typealias Key=VNHumanBodyPoseObservation.JointName
        let landmarks:[(Key,Int)]=[(.root,0),(.neck,2),(.nose,3),
            (.rightShoulder,4),(.rightElbow,5),(.rightWrist,6),
            (.leftShoulder,8),(.leftElbow,9),(.leftWrist,10),
            (.rightHip,12),(.rightKnee,13),(.rightAnkle,14),
            (.leftHip,16),(.leftKnee,17),(.leftAnkle,18)]
        for body in (request.results ?? []).sorted(by: { $0.confidence > $1.confidence }) {
            guard let found=try? body.recognizedPoints(.all) else {continue}
            var values=[Float](repeating:0,count:40)
            var reliable=true
            for (key,joint) in landmarks {
                guard let p=found[key],p.confidence >= 0.25,
                      (0...1).contains(p.location.x),(0...1).contains(p.location.y)
                else {reliable=false;break}
                values[joint*2]=Float(p.location.x)
                values[joint*2+1]=1-Float(p.location.y)
            }
            guard reliable else {continue}
            for axis in 0...1 {
                values[2+axis]=values[axis]*0.28+values[4+axis]*0.72
                for end in [7,11,15,19] {
                    let i=end*2+axis
                    let extra:Float=end>11 && axis==0 ? (end==15 ? -0.03 : 0.03) : 0
                    let delta=(values[i-2]-values[i-4])*0.25
                    values[i]=min(1,max(0,values[i-2]+delta+extra))
                }
            }
            return values
        }
        return nil
    }

    static func show(_ host:Studio,_ url:URL) {
        guard !host.canvas.interacting,let window=host.canvas.window,let image=decode(url) else {
            host.canvas.report(L10n.t("無法讀取照片"));return
        }
        let doc=host.activeDrawing
        let wait=NSAlert()
        wait.messageText=L10n.t("正在計算姿勢")
        wait.addButton(withTitle:L10n.t("取消"))
        wait.beginSheetModal(for:window,completionHandler:nil)
        DispatchQueue.global(qos:.userInitiated).async {
            let detected=detect(image)
            DispatchQueue.main.async {
                guard wait.window.sheetParent === window else {return}
                window.endSheet(wait.window)
                guard doc === host.activeDrawing,!host.canvas.interacting else {return}
                let panel=PhotoPose(image,detected)
                panel.review(host)
            }
        }
    }

    private func review(_ host:Studio) {
        let doc=host.activeDrawing
        let dialog=NSAlert()
        dialog.messageText=L10n.t("以照片設定姿勢")
        dialog.informativeText=detected ? L10n.t("自動定位 · 請確認關節位置") : L10n.t("手動標記 · 拖曳關節對齊照片")
        dialog.accessoryView=self
        applyButton=dialog.addButton(withTitle:L10n.t("新增參考層"))
        applyButton?.isEnabled=detected
        dialog.addButton(withTitle:L10n.t("取消"))
        while dialog.runModal() == .alertFirstButtonReturn {
            guard doc === host.activeDrawing,!host.canvas.interacting else {return}
            let ok=points.withUnsafeBufferPointer { buf in
                iw_photo_set(doc.paletteSession,buf.baseAddress,.init(buf.count),UInt32(photo.width),UInt32(photo.height))
            }
            if ok {host.refreshWorkspace();host.openRig(true);return}
            dialog.informativeText=L10n.t("請調整重疊的關節，或檢查圖層限制")
        }
    }

    @objc private func chooseJoint() {
        active=max(0,picker.indexOfSelectedItem)
        needsDisplay=true
    }
    @objc private func resetJoints() {
        points=baseline
        applyButton?.isEnabled=detected
        needsDisplay=true
    }
    private func position(_ i:Int)->CGPoint {
        CGPoint(x:paper.minX+CGFloat(points[2*i])*paper.width,
                y:paper.maxY-CGFloat(points[2*i+1])*paper.height)
    }
    override func draw(_ dirtyRect:NSRect) {
        let area=NSRect(x:0,y:34,width:bounds.width,height:bounds.height-34)
        let scale=min(area.width/CGFloat(photo.width),area.height/CGFloat(photo.height))
        let w=CGFloat(photo.width)*scale,h=CGFloat(photo.height)*scale
        paper=NSRect(x:area.midX-w/2,y:area.midY-h/2,width:w,height:h)
        guard let g=NSGraphicsContext.current?.cgContext else{return}
        g.setFillColor(NSColor(white:0.12,alpha:1).cgColor);g.fill(area)
        g.draw(photo,in:paper)
        let mint=NSColor(srgbRed:0.45,green:0.98,blue:0.89,alpha:1).cgColor
        g.setLineCap(.round)
        for back in [true,false] {
            g.setLineWidth(back ? 4 : 2)
            g.setStrokeColor(back ? NSColor.black.cgColor : mint)
            for (i,parent) in parents.enumerated() {
                g.move(to:position(parent));g.addLine(to:position(i+1))
            }
            g.strokePath()
        }
        for i in Array(0..<20)+[active] {
            let p=position(i)
            let r:CGFloat=i==active ? 7 : 4.5
            let rect=CGRect(x:p.x-r,y:p.y-r,width:2*r,height:2*r)
            g.setFillColor(i==active ? NSColor.systemOrange.cgColor : mint)
            g.fillEllipse(in:rect)
            g.setStrokeColor(NSColor.black.cgColor);g.setLineWidth(1.5);g.strokeEllipse(in:rect)
        }
    }

    override func mouseDown(with event:NSEvent) {
        let p=convert(event.locationInWindow,from:nil)
        guard paper.contains(p) else {return}
        tracking=true
        var best:CGFloat=15
        var hit:Int?
        for i in 0..<20 {
            let q=position(i)
            let d=hypot(q.x-p.x,q.y-p.y)
            if d<best || (d==best && i==active) {best=d;hit=i}
        }
        if let i=hit {
            active=i;picker.selectItem(at:i);needsDisplay=true
        } else {
            mouseDragged(with:event)
        }
    }
    override func mouseDragged(with event:NSEvent) {
        guard tracking else {return}
        let p=convert(event.locationInWindow,from:nil)
        points[active*2]=Float(min(1,max(0,(p.x-paper.minX)/paper.width)))
        points[active*2+1]=Float(min(1,max(0,(paper.maxY-p.y)/paper.height)))
        applyButton?.isEnabled=detected || points != baseline
        needsDisplay=true
    }
    override func mouseUp(with event:NSEvent) { tracking=false }
}
