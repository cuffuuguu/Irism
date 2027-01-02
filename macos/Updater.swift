import AppKit
import CryptoKit
import UniformTypeIdentifiers

/// Only the release metadata is fetched on startup. Archive downloads require
/// consent and are handed to macOS separately from the running application.
@MainActor
final class MacUpdater:NSObject {
    private static let shared=MacUpdater()
    private static let enabledKey="Irism.update.automatic.v1"
    private static let metadata="https://api.github.com/repos/cuffuuguu/Irism/releases?per_page=20"
    private let session:URLSession={
        let config=URLSessionConfiguration.ephemeral
        config.httpCookieStorage=nil
        config.urlCredentialStorage=nil
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        config.timeoutIntervalForRequest=35
        config.timeoutIntervalForResource=3600
        return URLSession(configuration:config)
    }()
    private var enabled:Bool {UserDefaults.standard.object(forKey:Self.enabledKey) as? Bool ?? true}
    private weak var checkItem:NSMenuItem?
    private var checking=false
    private var archive:URLSessionDownloadTask?
    private var ticket=UUID()
    private struct Release:Decodable,Sendable {
        let version,url,sha256,name:String
        let size:Int64
    }
    static func addMenu(to menu:NSMenu) {
        let check=menu.addItem(withTitle:L10n.t("檢查更新…"),action:#selector(manual),keyEquivalent:"")
        check.target=shared
        shared.checkItem=check
        let enabled=menu.addItem(withTitle:L10n.t("啟動時檢查更新"),action:#selector(changeSetting(_:)),keyEquivalent:"")
        enabled.target=shared
        enabled.state=shared.enabled ? .on:.off
    }
    static func startup() {
        DispatchQueue.main.asyncAfter(deadline:.now()+3) {
            if shared.enabled {shared.check(automatic:true)}
        }
    }
    @objc private func changeSetting(_ sender:NSMenuItem) {
        let next = !enabled
        UserDefaults.standard.set(next,forKey:Self.enabledKey)
        sender.state=next ? .on:.off
    }
    @objc private func manual() {
        if let task=archive {
            ticket=UUID()
            task.cancel()
            archive=nil
            checkItem?.title=L10n.t("檢查更新…")
            return
        }
        check(automatic:false)
    }
    private func check(automatic:Bool) {
        guard !checking,archive==nil,let url=URL(string:Self.metadata) else {return}
        checking=true
        let current=Bundle.main.object(forInfoDictionaryKey:"CFBundleShortVersionString") as? String ?? ""
        var request=URLRequest(url:url)
        request.setValue("application/vnd.github+json",forHTTPHeaderField:"Accept")
        request.setValue("Irism-macOS",forHTTPHeaderField:"User-Agent")
        session.dataTask(with:request) {data,response,error in
            var result:Data?
            if error==nil,let reply=response as? HTTPURLResponse,reply.statusCode==200,
               reply.url?.host=="api.github.com",reply.url?.scheme=="https",let data {
                result=Self.parse(data,current:current)
            }
            let payload=result
            DispatchQueue.main.async {self.present(payload,automatic:automatic)}
        }.resume()
    }
    private nonisolated static func parse(_ data:Data,current:String)->Data? {
        #if arch(arm64)
        let platform:UInt32=1
        #elseif arch(x86_64)
        let platform:UInt32=2
        #else
        let platform:UInt32=0
        #endif
        guard platform>0,!current.isEmpty,(2...16_777_216).contains(data.count) else {return nil}
        return data.withUnsafeBytes { (buf:UnsafeRawBufferPointer) -> Data? in
            let p=buf.bindMemory(to:UInt8.self).baseAddress
            let n=Int(iw_release_check(p,.init(data.count),platform,current,nil,0))
            guard (2...16384).contains(n) else {return nil}
            var out=[UInt8](repeating:0,count:n+1)
            let used=out.withUnsafeMutableBufferPointer {
                iw_release_check(p,.init(data.count),platform,current,$0.baseAddress,.init($0.count))
            }
            return Int(used)==n ? Data(out.prefix(n)):nil
        }
    }
    private func present(_ data:Data?,automatic:Bool) {
        if NSApp.modalWindow != nil {
            DispatchQueue.main.asyncAfter(deadline:.now()+1) {self.present(data,automatic:automatic)}
            return
        }
        checking=false
        if automatic && !enabled {return}
        guard let data else {if !automatic {notice("無法檢查更新。")};return}
        if data==Data("{}".utf8) {if !automatic {notice("已是最新版本。")};return}
        guard let asset=try? JSONDecoder().decode(Release.self,from:data),
              let url=URL(string:asset.url),url.scheme=="https",url.host=="github.com",
              url.path.hasPrefix("/cuffuuguu/Irism/releases/download/"),
              asset.name==url.lastPathComponent,asset.name.lowercased().hasSuffix(".zip"),
              (1...2_147_483_648).contains(asset.size),asset.sha256.utf8.count==64 else {
            if !automatic {notice("無法檢查更新。")}
            return
        }
        let confirm=NSAlert()
        confirm.messageText=L10n.t("有可用的更新")+"  ·  Irism "+asset.version
        confirm.informativeText=asset.name+"   "+ByteCountFormatter.string(fromByteCount:asset.size,countStyle:.file)
        confirm.informativeText += "\n"+L10n.t("保留目前版本")
        confirm.addButton(withTitle:L10n.t("下載更新"))
        confirm.addButton(withTitle:L10n.t("稍後"))
        guard confirm.runModal() == .alertFirstButtonReturn else {return}
        let save=NSSavePanel()
        save.nameFieldStringValue=asset.name
        save.allowedContentTypes=[.zip]
        save.canCreateDirectories=true
        guard save.runModal() == .OK,let destination=save.url,destination.isFileURL,
              destination.pathExtension.lowercased()=="zip" else {return}
        if FileManager.default.fileExists(atPath:destination.path) {notice("目標已存在");return}
        download(asset,from:url,to:destination)
    }
    private func download(_ asset:Release,from url:URL,to destination:URL) {
        let active=UUID()
        ticket=active
        checkItem?.title=L10n.t("停止下載")
        let task=session.downloadTask(with:url) { file,response,error in
            var verified:URL?
            if let file,error==nil,let http=response as? HTTPURLResponse,http.statusCode==200,
               http.url?.scheme=="https",Self.verified(file,size:asset.size,sha256:asset.sha256) {
                // Move the temporary file out of URLSession's ownership first.
                let staging=file.deletingLastPathComponent().appendingPathComponent(UUID().uuidString)
                do {try FileManager.default.moveItem(at:file,to:staging);verified=staging} catch {}
            }
            let downloaded=verified
            DispatchQueue.main.async {
                guard active==self.ticket else {
                    if let downloaded {try? FileManager.default.removeItem(at:downloaded)}
                    return
                }
                guard let downloaded else {
                    self.archive=nil
                    self.checkItem?.title=L10n.t("檢查更新…")
                    self.notice("下載失敗或檔案驗證未通過。")
                    return
                }
                self.checkItem?.isEnabled=false
                DispatchQueue.global(qos:.utility).async {
                    let result=Self.stage(downloaded,to:destination,release:asset)
                    DispatchQueue.main.async {
                        self.archive=nil
                        self.checkItem?.isEnabled=true
                        self.checkItem?.title=L10n.t("檢查更新…")
                        guard let result else { self.notice("下載失敗或檔案驗證未通過。"); return }
                        if result.pathExtension=="app" {
                            NSWorkspace.shared.activateFileViewerSelecting([result])
                        } else {
                            self.notice("更新已下載")
                            NSWorkspace.shared.activateFileViewerSelecting([destination])
                        }
                    }
                }
            }
        }
        archive=task
        task.resume()
    }

    private nonisolated static func acceptsPackage(_ items:[String],engine:String?)->Bool {
        items==["Irism.app"] && engine=="rules-v1"
    }
    // Inspect the signed application before making the download available to the artist.
    // Extract with system tools and leave the decision to launch to macOS and the artist.
    private nonisolated static func stage(_ downloaded:URL,to destination:URL,release:Release)->URL? {
        let fm=FileManager.default
        defer {try? fm.removeItem(at:downloaded)}
        let folder=destination.deletingLastPathComponent()
        let output=folder.appendingPathComponent("Irism-"+release.version,isDirectory:true)
        let temp=folder.appendingPathComponent(".Irism-"+UUID().uuidString,isDirectory:true)
        do {
            try fm.createDirectory(at:temp,withIntermediateDirectories:false,attributes:[.posixPermissions:0o700])
            defer {try? fm.removeItem(at:temp)}
            let app=temp.appendingPathComponent("Irism.app",isDirectory:true)
            func run(_ exe:String,_ args:[String])throws->Bool{
                let p=Process()
                p.executableURL=URL(fileURLWithPath:exe)
                p.arguments=args
                try p.run()
                p.waitUntilExit()
                return p.terminationReason == .exit && p.terminationStatus==0
            }
            guard try run("/usr/bin/ditto",["-x","-k",downloaded.path,temp.path]),
                try app.resourceValues(forKeys:[.isSymbolicLinkKey]).isSymbolicLink==false,
                let bundle=Bundle(url:app),
                let identifier=Bundle.main.bundleIdentifier,bundle.bundleIdentifier==identifier,
                bundle.object(forInfoDictionaryKey:"CFBundleShortVersionString") as? String == release.version,
                try acceptsPackage(fm.contentsOfDirectory(atPath:temp.path),
                    engine:bundle.object(forInfoDictionaryKey:"IrismCompositionEngine") as? String),
                try run("/usr/bin/codesign",["--verify","--deep","--strict",app.path]) else {return nil}
            try fm.copyItem(at:downloaded,to:destination)
            if fm.fileExists(atPath:output.path) {return destination}
            do {try fm.moveItem(at:temp,to:output)} catch {return destination}
            return output.appendingPathComponent("Irism.app",isDirectory:true)
        } catch {return nil}
    }
    private nonisolated static func verified(_ file:URL,size:Int64,sha256:String)->Bool {
        guard size>0,sha256.utf8.count==64 else {return false}
        do {
            let meta=try file.resourceValues(forKeys:[.isRegularFileKey,.isSymbolicLinkKey,.fileSizeKey])
            guard meta.isRegularFile==true,meta.isSymbolicLink != true,let bytes=meta.fileSize,Int64(bytes)==size else {return false}
            let input=try FileHandle(forReadingFrom:file)
            defer {try? input.close()}
            var hash=SHA256(),total:Int64=0
            while let part=try input.read(upToCount:1_048_576),!part.isEmpty {
                total+=Int64(part.count)
                guard total<=size else {return false}
                hash.update(data:part)
            }
            return total==size && hash.finalize().map{String(format:"%02x",$0)}.joined()==sha256.lowercased()
        } catch {return false}
    }
    private func notice(_ key:String) {
        let alert=NSAlert()
        alert.messageText=L10n.t(key)
        alert.runModal()
    }
    static func smoke()->Bool {
        guard acceptsPackage(["Irism.app"],engine:"rules-v1"),
              !acceptsPackage(["Irism.app"],engine:nil),
              !acceptsPackage(["Irism.app","extras"],engine:"rules-v1") else {return false}
        let file=FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        let digest="ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        do {
            try Data("abc".utf8).write(to:file,options:.withoutOverwriting)
            defer {try? FileManager.default.removeItem(at:file)}
            return parse(Data("!".utf8),current:"0.2.1")==nil &&
                verified(file,size:3,sha256:digest) && !verified(file,size:2,sha256:digest)
                && !verified(file,size:3,sha256:String(repeating:"0",count:64))
        } catch {return false}
    }
}
