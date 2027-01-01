import SwiftUI
import Combine
import Foundation
import CoreGraphics
import Darwin
#if os(macOS)
import AppKit
import IOKit
#else
import UIKit
#endif

// Only two normalized pressure anchors are retained. Preserve the true zero
// and full-scale endpoints so that a released pen never turns into a dab.
struct PenCurve: Codable, Equatable {
    let light: Float
    let firm: Float
    var usable: Bool {
        light.isFinite && firm.isFinite && light > 0 && firm <= 1 && firm - light >= 0.12
    }
    func map(_ p: Float) -> Float {
        guard p.isFinite && p > 0 else { return 0 }
        if p >= 1 { return 1 }
        let a = max(0.045, light)
        let b = min(0.955, firm)
        if p <= a { return 0.18 * p / a }
        if p <= b { return 0.18 + 0.64 * ((p-a) / (b-a)) }
        return 0.82 + 0.18 * ((p-b) / (1-b))
    }
}

enum PenPacket {
    static func milliseconds(_ seconds: TimeInterval) -> UInt32 {
        guard seconds.isFinite, seconds > 0 else { return 0 }
        let value = seconds * 1000
        guard value.isFinite else { return 0 }
        return UInt32(value.truncatingRemainder(dividingBy: 4294967296))
    }
    static func tilt(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
        guard x.isFinite && y.isFinite else { return .zero }
        return CGPoint(x: max(-90,min(90,x)), y: max(-90,min(90,y)))
    }
}

// The driver value and the response sent to Rust are deliberately separate.
// A fixed-pressure mouse must never masquerade as a stylus measurement.
@MainActor
final class PenResponse: ObservableObject {
    static let names = [L10n.t("標準"), L10n.t("輕手"), L10n.t("重手"), L10n.t("固定")]
    private let preference = "Irism.rc4.pressure"
    private let defaults: UserDefaults?
    private struct Settings: Codable {
        var index: UInt32
        var curve: PenCurve?
    }
    @Published private(set) var personal: PenCurve?
    @Published private(set) var mode: UInt32 = 0
    @Published private(set) var input: Float?
    @Published private(set) var output: Float = 0
    @Published private(set) var source = L10n.t("等待落筆")
    @Published private(set) var orientation = ""
    private var lastUpdate = -1.0

    init(defaults: UserDefaults? = .standard) {
        self.defaults = defaults
        if let data = defaults?.data(forKey: preference),
           let saved = try? JSONDecoder().decode(Settings.self,from:data) {
            if let curve = saved.curve, curve.usable { personal = curve }
            if saved.index < 4 || (saved.index == 4 && personal != nil) { mode = saved.index }
        }
    }
    func adopt(_ curve: PenCurve) {
        guard curve.usable else { return }
        personal = curve
        select(4)
    }
    func response(_ raw: Float) -> Float {
        if mode == 4, let curve = personal { return curve.map(raw) }
        return gw_pressure(raw, mode)
    }
    func select(_ index: Int) {
        guard Self.names.indices.contains(index) || (index == 4 && personal != nil) else { return }
        mode = UInt32(index)
        if let data = try? JSONEncoder().encode(Settings(index: mode, curve: personal)) {
            defaults?.set(data, forKey: preference)
        }
        if let input { output = response(input) }
    }
    func sample(_ raw: Float?, pen: Bool, tilt: CGPoint = .zero, roll: Float = -1) -> Float {
        let valid: Float? = pen ? raw.flatMap { $0.isFinite ? min(1, max(0, $0)) : nil } : nil
        let adjusted = valid.map { response($0) } ?? 1
        let name = pen ? (valid == nil ? L10n.t("無壓感資料") : L10n.t("筆壓")) : L10n.t("滑鼠")
        let now = ProcessInfo.processInfo.systemUptime
        // Limit UI notifications only. Every coalesced point still reaches the brush.
        if now - lastUpdate >= 1.0 / 30.0 || name != source {
            lastUpdate = now
            input = valid
            output = adjusted
            source = name
            // Combine the two projected angles instead of adding degrees.
            let tx = min(89.999,abs(tilt.x)) * .pi / 180
            let ty = min(89.999,abs(tilt.y)) * .pi / 180
            let amount = atan(hypot(tan(tx),tan(ty))) * 180 / .pi
            orientation = pen && amount.isFinite ? "\(L10n.t("傾斜")) \(Int(min(90,amount).rounded()))°" : ""
            if pen && roll.isFinite && roll >= 0 && roll < 360 { orientation += "  \(L10n.t("旋轉")) \(Int(roll.rounded()) % 360)°" }
        }
        return adjusted
    }
}

// A live session is owned by its document, not by the SwiftUI view. Each
// operation obtains the current handle on the main actor and never stores it.
@MainActor
final class SpectrumModel: ObservableObject {
    static let side: UInt32 = 480
    static let names = [L10n.t("配色關閉"), L10n.t("互補色"), L10n.t("類似色"), L10n.t("分裂互補"), L10n.t("三角色"), L10n.t("四方色")]
    let pressure = PenResponse()
    private var session: () -> UnsafeMutableRawPointer? = { nil }
    private var apply: (UInt32, UInt32, Bool) -> Void = { _,_,_ in }
    private var generation = 0
    private var revision: Int?
    private var gesture: Bool?
    @Published private(set) var image: CGImage?
    private(set) var supported = true
    private(set) var display: UInt32 = 0
    private(set) var level: Double = 0
    private(set) var locked = false
    private(set) var harmony = 3
    private(set) var samples = true
    private(set) var sampleCount = 0
    private(set) var chips = [UInt32](repeating: 0, count: 5)
    private(set) var ramp = [Color.black, Color.white]
    #if os(macOS)
    private(set) var lights = [UInt32](repeating: 0, count: 2)
    private(set) var gains = [Double](repeating: 0, count: 3)
    private(set) var study = [UInt32](repeating: 0, count: 4)

    func workspacePicked() {
        if let s = session() { reload(s, pick: true) }
    }
    private func readLighting(_ s: UnsafeMutableRawPointer) {
        lights = (50...51).map { iw_info(s, UInt32($0)) }
        gains = (52...54).map { Double(iw_info(s, UInt32($0))) }
        study = (60...63).map { iw_info(s, UInt32($0)) }
    }
    func setLighting(_ field: UInt32, _ value: Int32) {
        guard let s = session(), iw_action(s, field, value) else { return }
        if field == 55 { reload(s, pick: true) }
        else {
            objectWillChange.send()
            readLighting(s)
        }
    }
    #endif

    func attach(initial: UInt32, session: @escaping () -> UnsafeMutableRawPointer?,
                apply: @escaping (UInt32, UInt32, Bool) -> Void) {
        self.session = session
        self.apply = apply
        gesture = nil
        generation += 1
        revision = nil
        guard let s = session() else { return }
        _ = gw_wheel_set(s, 0, initial)
        _ = gw_wheel_set(s, 2, UInt32(harmony))
        _ = gw_wheel_set(s, 3, samples ? 1 : 0)
        reload(s, pick: false)
        artworkChanged()
    }

    private func reload(_ s: UnsafeMutableRawPointer, pick: Bool) {
        supported = gw_wheel_value(s, 6) != 0
        guard supported else { image = nil; return }
        display = gw_wheel_value(s, 1)
        level = Double(gw_wheel_value(s, 2)) / 1000
        locked = gw_wheel_value(s, 3) != 0
        harmony = Int(gw_wheel_value(s, 4))
        samples = gw_wheel_value(s, 5) != 0
        sampleCount = Int(gw_wheel_value(s, 7))
        chips = (10...14).map { gw_wheel_value(s, UInt32($0)) }
        ramp = (20...36).map { swatch(gw_wheel_value(s, UInt32($0))) }
        #if os(macOS)
        readLighting(s)
        #endif
        apply(gw_wheel_value(s, 0), display, pick)
        let n = Int(Self.side)
        guard let bytes = gw_wheel_bgra(s, Self.side),
              let provider = CGDataProvider(data: Data(bytes: bytes, count: 4*n*n) as CFData),
              let space = CGColorSpace(name: CGColorSpace.sRGB) else { image = nil; return }
        let format = CGBitmapInfo.byteOrder32Little.union(CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipFirst.rawValue))
        image = CGImage(width: n, height: n, bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: n*4,
                        space: space, bitmapInfo: format, provider: provider, decode: nil,
                        shouldInterpolate: true, intent: .defaultIntent)
    }
    private func set(_ field: UInt32, _ value: UInt32, pick: Bool = false) {
        guard let s = session(), gw_wheel_set(s, field, value) else { return }
        reload(s, pick: pick)
    }
    func choose(_ rgb: UInt32) { set(0, rgb, pick:true) }
    func toggleLock() { set(1, locked ? 0 : 1) }
    func pair(_ i: Int) { set(2, UInt32(i)) }
    func toggleSamples() {
        set(3, samples ? 0 : 1)
        revision = nil
        artworkChanged()
    }
    func tint(_ i: Int) { set(4, UInt32(i), pick:true) }
    func move(light: Bool, point: CGPoint, size: CGSize) {
        guard size.width > 0, size.height > 0, let s = session() else { return }
        if let active = gesture, active != light { return }
        let phase: UInt32 = gesture == nil ? (light ? 4 : 0) : 1
        if gw_wheel_event(s, phase, Self.side, Float(point.x / size.width), Float(point.y / size.height)) {
            gesture = light
            reload(s, pick: false)
        }
    }
    func finish(_ cancel: Bool, light: Bool? = nil) {
        guard let active = gesture, light == nil || light == active else { return }
        gesture = nil
        guard let s = session(), gw_wheel_event(s, cancel ? 3 : 2, Self.side, 0, 0) else { return }
        reload(s, pick: !cancel)
    }

    func artworkChanged() {
        guard let s = session(), supported, samples else { generation += 1; return }
        let next = Int(gw_info(s, 4))
        guard next != revision else { return }
        revision = next
        generation += 1
        schedule(generation, delay: 0.18)
    }
    private func schedule(_ token: Int, delay: Double) {
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
            guard let self, self.generation == token, let s = self.session() else { return }
            let done = gw_wheel_poll(s)
            if done || self.sampleCount != Int(gw_wheel_value(s, 7)) { self.reload(s, pick: false) }
            if !done { self.schedule(token, delay: 0.085) }
        }
    }
}

private func swatch(_ c: UInt32) -> Color {
    Color(.sRGB, red: Double(c >> 16 & 255)/255, green: Double(c >> 8 & 255)/255,
          blue: Double(c & 255)/255, opacity: 1)
}
private let accent = swatch(0x8cdedc)
private let panel = swatch(0x1f2126)
private let well = swatch(0x30343c)

// A modal test surface. No document/session handle or pointer coordinates
// from the canvas are accessible here. Cancelling discards the draft.
@MainActor
final class PenTrial: ObservableObject {
    private(set) var issueStats = TrialStatistics()
    @Published private(set) var light: Float?
    @Published private(set) var proposal: PenCurve?
    @Published private(set) var path = Path()
    @Published private(set) var warning = ""
    private var samples: [Float] = []
    private var last: CGPoint?
    private var timestamp = -1.0
    private var active = false
    var prompt: String {
        if proposal != nil { return L10n.t("預覽　再畫幾筆，試試新的輕重變化") }
        if light != nil { return L10n.t("第二筆　用平常較重的力道畫一條長線") }
        return L10n.t("第一筆　用平常較輕的力道畫一條長線")
    }
    func reset() {
        light = nil
        proposal = nil
        issueStats = TrialStatistics()
        warning = ""
        finish(cancel: true)
    }
    func begin(pen: Bool) {
        if pen { issueStats.contacts += 1 } else { issueStats.other += 1 }
        active = pen
        warning = pen ? "" : L10n.t("校正需使用有壓感的筆")
        last = nil
        timestamp = -1
        samples.removeAll(keepingCapacity: true)
        path = Path()
    }
    func add(_ point: CGPoint, _ raw: Float, _ time: TimeInterval) {
        guard active, raw.isFinite, raw > 0, point.x.isFinite, point.y.isFinite,
              time.isFinite, time > timestamp, samples.count < 2048 else { return }
        timestamp = time
        let p = min(1,raw)
        issueStats.measure(p)
        samples.append(p)
        let width = CGFloat(proposal?.map(p) ?? p) * 17 + 1
        var line = Path()
        line.move(to: last ?? point)
        line.addLine(to: point)
        path.addPath(line.strokedPath(StrokeStyle(lineWidth: width, lineCap: .round)))
        last = point
    }
    func finish(cancel: Bool = false) {
        defer { active = false; samples.removeAll(keepingCapacity: true); last = nil }
        if cancel { path = Path(); return }
        guard active, proposal == nil else { return }
        guard samples.count >= 8 else {
            warning = L10n.t("有效筆壓樣本不足，請再畫長一些")
            return
        }
        // Ignore the entrance and release of each stroke, then use the median
        // of its sustained part so isolated pressure spikes have little effect.
        let trim = samples.count / 5
        let values = samples.dropFirst(trim).dropLast(trim).sorted()
        let force = values[values.count / 2]
        if let first = light {
            let curve = PenCurve(light: first, firm: force)
            if curve.usable { proposal = curve }
            else { warning = L10n.t("輕重差距太小，請重畫第二筆或重新開始") }
        } else if force > 0.88 {
            warning = L10n.t("第一筆接近滿壓，請放輕再畫")
        } else { light = force }
    }

    // Called by both smoke tests without reading or saving any user settings.
    static func selfCheck() -> Bool {
        let t = PenTrial()
        let p = PenResponse(defaults: nil)
        func line(_ pressure: Float, pen: Bool = true, cancel: Bool = false) {
            t.begin(pen: pen)
            for i in 0..<20 {
                t.add(CGPoint(x: i, y: 1), i == 10 ? 1 : pressure, Double(i))
            }
            t.finish(cancel: cancel)
        }
        line(1,pen: false)
        line(0.3,cancel: true)
        guard t.light == nil && p.mode == 0,
              PenPacket.milliseconds(.nan) == 0,
              PenPacket.milliseconds(4294967.3) == 4,
              PenPacket.tilt(.nan, 5) == .zero else { return false }
        line(0.1)
        line(0.15)
        guard t.proposal == nil else { return false }
        line(0.6)
        guard let candidate = t.proposal, candidate.light == 0.1, candidate.firm == 0.6,
              p.personal == nil, candidate.map(0) == 0, candidate.map(1) == 1 else { return false }
        p.adopt(candidate)
        guard p.mode == 4, p.sample(0.6,pen:false) == 1, p.input == nil,
              abs(p.sample(0.6,pen:true) - 0.82) < 0.001 else { return false }
        for n in 1...100 where p.response(Float(n)/100) < p.response(Float(n-1)/100) { return false }
        p.select(0)
        return p.response(0.6) == 0.6 && p.personal == candidate
    }
}

#if os(macOS)
@MainActor
private final class PressureSurface: NSView {
    weak var trial: PenTrial?
    private var down = false
    override var isFlipped: Bool { true }
    override func mouseDown(with event: NSEvent) {
        down = event.subtype == .tabletPoint
        trial?.begin(pen:down)
        feed(event)
    }
    private func feed(_ event: NSEvent) {
        guard down, event.type == .tabletPoint || event.subtype == .tabletPoint else { return }
        trial?.add(convert(event.locationInWindow, from: nil),event.pressure,event.timestamp)
    }
    override func mouseDragged(with event: NSEvent) { feed(event) }
    override func tabletPoint(with event: NSEvent) { feed(event) }
    override func mouseUp(with event: NSEvent) {
        feed(event)
        down = false
        trial?.finish()
    }
    override func tabletProximity(with event: NSEvent) {
        if !event.isEnteringProximity && down { down = false; trial?.finish(cancel:true) }
    }
}
@MainActor
private struct PressurePad: NSViewRepresentable {
    let trial: PenTrial
    func makeNSView(context: Context) -> PressureSurface {
        let view = PressureSurface(frame:.zero)
        view.trial = trial
        return view
    }
    func updateNSView(_ view: PressureSurface, context: Context) {}
}
#else
@MainActor
private final class PressureSurface: UIView {
    weak var trial: PenTrial?
    private var live: UITouch?
    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard live == nil else { return }
        guard let t = touches.first(where: { $0.type == .pencil }) else {
            trial?.begin(pen:false)
            return
        }
        live = t
        trial?.begin(pen:true)
        touchesMoved(touches,with:event)
    }
    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = live, touches.contains(t) else { return }
        for p in event?.coalescedTouches(for:t) ?? [t] {
            guard p.type == .pencil, p.force.isFinite, p.maximumPossibleForce.isFinite,
                  p.maximumPossibleForce > 0 else { continue }
            trial?.add(p.preciseLocation(in:self), Float(p.force/p.maximumPossibleForce),p.timestamp)
        }
    }
    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = live, touches.contains(t) else { return }
        touchesMoved(touches,with:event)
        live = nil
        trial?.finish()
    }
    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard let t = live, touches.contains(t) else { return }
        live = nil
        trial?.finish(cancel:true)
    }
}
@MainActor
private struct PressurePad: UIViewRepresentable {
    let trial: PenTrial
    func makeUIView(context: Context) -> PressureSurface {
        let view = PressureSurface(frame:.zero)
        view.isMultipleTouchEnabled = true
        view.trial = trial
        return view
    }
    func updateUIView(_ view: PressureSurface, context: Context) {}
}
#endif

// Keep each sheet's lifetime local to its presenting view. The standalone
// Mac toolchain may ship the SwiftUI SDK without the State macro plugin.
@MainActor
private final class PenSheet: ObservableObject {
    @Published var presented = false
}

@MainActor
private struct PressureEditor: View {
    @StateObject private var trial = PenTrial()
    @StateObject private var reportSheet = PenSheet()
    let pressure: PenResponse
    @Binding var showing: Bool
    private func label(_ value: Float, _ curve: PenCurve) -> String {
        "\(Int((value * 100).rounded()))% → \(Int((curve.map(value) * 100).rounded()))%"
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Text(L10n.t("個人筆壓校正")).font(.headline)
                Spacer()
                Button(L10n.t("相容性回報…")) { reportSheet.presented = true }
            }
            Text(trial.prompt).font(.body)
            ZStack {
                well
                trial.path.fill(accent)
                PressurePad(trial:trial)
            }.frame(height:140).clipped().cornerRadius(10)
            if let curve = trial.proposal {
                GeometryReader { geo in
                    Path { p in
                        for i in 0...100 {
                            let value = Float(i) / 100
                            let pt = CGPoint(x: CGFloat(value) * geo.size.width,
                                             y: CGFloat(1-curve.map(value)) * geo.size.height)
                            if i == 0 { p.move(to:pt) } else { p.addLine(to:pt) }
                        }
                    }.stroke(accent,lineWidth:2)
                }.frame(height:42).background(well)
                Text("\(L10n.t("輕壓")) \(label(curve.light,curve))　\(L10n.t("重壓")) \(label(curve.firm,curve))")
                    .font(.system(size: 11, design: .monospaced))
            }
            Text(trial.warning.isEmpty ? L10n.t("只在本機記住曲線，試筆不會寫入畫稿") : trial.warning)
                .font(.caption).foregroundColor(trial.warning.isEmpty ? .white : .yellow)
            HStack {
                Button(L10n.t("取消")) { showing = false }.frame(minHeight:40)
                Spacer()
                Button(L10n.t("重試")) { trial.reset() }.frame(minHeight:40)
                Spacer()
                Button(L10n.t("採用曲線")) {
                    if let curve = trial.proposal { pressure.adopt(curve); showing = false }
                }.disabled(trial.proposal == nil).frame(minHeight:40)
            }
        }
        .padding(20)
        .frame(minWidth:290,idealWidth:430,maxWidth:500)
        .foregroundColor(.white).background(panel).environment(\.colorScheme,.dark)
        .sheet(isPresented: $reportSheet.presented) {
            TrialIssue(stats: trial.issueStats, showing: $reportSheet.presented)
        }
    }
}

@MainActor
private struct ColourGesture<Content: View>: View {
    let model: SpectrumModel
    let light: Bool
    @ViewBuilder let content: () -> Content
    @GestureState private var touching = false
    var body: some View {
        GeometryReader { geo in
            content().frame(width: geo.size.width, height: geo.size.height)
                .contentShape(Rectangle())
                .gesture(DragGesture(minimumDistance: 0, coordinateSpace: .local)
                    .updating($touching) { _, active, _ in active = true }
                    .onChanged { model.move(light: light, point: $0.location, size: geo.size) }
                    .onEnded { _ in model.finish(false, light: light) })
                .onChange(of: touching) { down in
                    if !down {
                        DispatchQueue.main.async { model.finish(true, light: light) }
                    }
                }
                .onDisappear { model.finish(true, light: light) }
        }
    }
}

@MainActor
private struct PenControls: View {
    @ObservedObject var pressure: PenResponse
    @StateObject private var editorSheet = PenSheet()
    var body: some View {
        VStack(spacing: 6) {
            HStack {
                Text(pressure.source)
                Spacer()
                if let v = pressure.input {
                    Text("\(Int((v*100).rounded()))% → \(Int((pressure.output*100).rounded()))%")
                        .font(.system(size: 12, weight: .medium, design: .monospaced)).foregroundColor(accent)
                }
            }
            GeometryReader { geo in
                ZStack(alignment: .leading) {
                    Capsule().fill(well)
                    Capsule().fill(accent).frame(width: geo.size.width * CGFloat(pressure.output))
                    if let v = pressure.input {
                        Rectangle().fill(Color.white).frame(width: 2)
                            .offset(x: max(0, (geo.size.width - 2) * CGFloat(v)))
                    }
                }
            }.frame(height: 6)
            if !pressure.orientation.isEmpty {
                Text(pressure.orientation).font(.system(size: 11, design: .monospaced))
            }
            HStack(spacing: 3) {
                ForEach(0..<4, id: \.self) { i in
                    Button(action: { pressure.select(i) }) {
                        Text(PenResponse.names[i]).frame(maxWidth: .infinity, minHeight: 36)
                            .foregroundColor(i == Int(pressure.mode) ? panel : Color.white)
                            .background(i == Int(pressure.mode) ? accent : well).cornerRadius(6)
                    }
                }
            }
            HStack(spacing:4) {
                if pressure.personal != nil {
                    Button(action: { pressure.select(4) }) {
                        Text(L10n.t("個人曲線")).frame(maxWidth:.infinity,minHeight:36)
                            .foregroundColor(pressure.mode == 4 ? panel : Color.white)
                            .background(pressure.mode == 4 ? accent : well).cornerRadius(6)
                    }
                }
                Button(action: { editorSheet.presented = true }) {
                    Text(L10n.t("試筆校正…")).frame(maxWidth:.infinity,minHeight:36)
                        .foregroundColor(accent).background(well).cornerRadius(6)
                }
            }
        }.font(.system(size: 12, weight: .medium))
        .sheet(isPresented: $editorSheet.presented) {
            PressureEditor(pressure: pressure, showing: $editorSheet.presented)
        }
    }
}

#if os(macOS)
@MainActor
private struct LightingStrip: View {
    @ObservedObject var model: SpectrumModel
    private let channels = [L10n.t("受光"), L10n.t("反射"), L10n.t("陰影")]
    private let labels = [L10n.t("固有色"), L10n.t("受光色"), L10n.t("反射色"), L10n.t("陰影色")]

    private func light(_ i: Int) -> Binding<Color> {
        Binding(get: { swatch(model.lights[i]) }, set: { value in
            guard let c = NSColor(value).usingColorSpace(.sRGB) else { return }
            func channel(_ f: CGFloat) -> Int32 { Int32((min(1, max(0, f)) * 255).rounded()) }
            let packed = (channel(c.redComponent) << 16) | (channel(c.greenComponent) << 8) | channel(c.blueComponent)
            model.setLighting(UInt32(50 + i), packed)
        })
    }
    var body: some View {
        VStack(spacing: 6) {
            HStack {
                ColorPicker(L10n.t("光源"), selection: light(0), supportsOpacity: false)
                ColorPicker(L10n.t("環境"), selection: light(1), supportsOpacity: false)
            }
            HStack(spacing: 4) {
                ForEach(0..<4, id: \.self) { i in
                    Button(action: { model.setLighting(55, Int32(i)) }) {
                        VStack(spacing: 3) {
                            RoundedRectangle(cornerRadius: 4).fill(swatch(model.study[i])).frame(height: 30)
                                .overlay(RoundedRectangle(cornerRadius: 4)
                                    .stroke(Color.white, lineWidth: model.display == model.study[i] ? 2 : 0))
                            Text(labels[i]).font(.caption)
                        }
                    }
                }
            }
            ForEach(0..<3, id: \.self) { i in
                HStack {
                    Text(channels[i])
                    Slider(value: Binding(get: { model.gains[i] },
                                          set: { model.setLighting(UInt32(52 + i), Int32($0.rounded())) }),
                           in: 0...100, step: 1)
                    Text("\(Int(model.gains[i]))%").font(.caption).frame(width: 36)
                }
            }
        }
    }
}
#endif

@MainActor
struct SpectrumPanel: View {
    @ObservedObject var model: SpectrumModel
    var body: some View {
        ScrollView(.vertical, showsIndicators: true) {
            VStack(spacing: 9) {
                HStack {
                    Text("OKLCH").font(.system(size: 13, weight: .bold)).foregroundColor(accent)
                    Spacer()
                    Circle().fill(swatch(model.display)).frame(width: 22, height: 22)
                        .overlay(Circle().stroke(Color.white.opacity(0.35), lineWidth: 1))
                    Text(String(format: "#%06X", model.display)).font(.system(size: 13, design: .monospaced))
                }
                if let bitmap = model.image {
                    ColourGesture(model: model, light: false) {
                        Image(decorative: bitmap, scale: 2, orientation: .up).resizable()
                    }.aspectRatio(1, contentMode: .fit)
                    .accessibilityLabel(Text(L10n.t("色環，外圈調色相，內圈調彩度")))
                    HStack(spacing: 8) {
                        Button(action: model.toggleLock) {
                            HStack(spacing: 4) {
                                Image(systemName: model.locked ? "lock.fill" : "lock.open")
                                Text("L\(Int((model.level*100).rounded()))").font(.system(size: 13, design: .monospaced))
                            }.frame(width: 66, height: 36).foregroundColor(model.locked ? accent : Color.white)
                                .background(well).cornerRadius(6)
                        }.accessibilityLabel(Text(model.locked ? L10n.t("解除明度鎖定") : L10n.t("鎖定明度")))
                        ColourGesture(model: model, light: true) {
                            GeometryReader { geo in
                                ZStack(alignment: .leading) {
                                    Capsule().fill(LinearGradient(gradient: Gradient(colors: model.ramp),
                                                               startPoint: .leading, endPoint: .trailing)).frame(height: 15)
                                    Capsule().fill(Color.white).frame(width: 6, height: 23)
                                        .overlay(Capsule().stroke(Color.black, lineWidth: 1))
                                        .offset(x: max(0,geo.size.width-6) * CGFloat(model.level))
                                }.frame(height: geo.size.height)
                            }
                        }.frame(height: 36).opacity(model.locked ? 0.55 : 1)
                    }
                    HStack(spacing: 6) {
                        Menu {
                            ForEach(0..<6, id: \.self) { i in
                                Button(action: { model.pair(i) }) { Text(SpectrumModel.names[i]) }
                            }
                        } label: {
                            HStack(spacing: 4) {
                                Text(SpectrumModel.names[model.harmony])
                                Image(systemName: "chevron.down").font(.caption)
                            }.frame(maxWidth: .infinity, minHeight: 36)
                        }.frame(maxWidth: .infinity).background(well).cornerRadius(6)
                        Button(action: model.toggleSamples) {
                            Text(model.samples ? "\(L10n.t("畫面色 ·")) \(model.sampleCount)" : L10n.t("畫面色 關"))
                                .foregroundColor(model.samples ? accent : Color.white)
                                .frame(maxWidth: .infinity, minHeight: 36).background(well).cornerRadius(6)
                        }
                    }
                    #if os(macOS)
                    LightingStrip(model: model)
                    #endif
                    HStack {
                        Text(L10n.t("藏色")).fontWeight(.semibold)
                        Spacer()
                        Text(L10n.t("中央還原原色")).foregroundColor(Color.white.opacity(0.7)).font(.caption)
                    }
                    HStack(spacing: 4) {
                        ForEach(0..<5, id: \.self) { i in
                            Button(action: { model.tint(i) }) {
                                RoundedRectangle(cornerRadius: 5).fill(swatch(model.chips[i])).frame(height: 40)
                                    .overlay(RoundedRectangle(cornerRadius: 5)
                                        .stroke(Color.white,lineWidth: model.display == model.chips[i] ? 2 : 0))
                            }.accessibilityLabel(Text(i == 2 ? L10n.t("原色") : "\(L10n.t("藏色")) \(i+1)"))
                        }
                    }
                } else {
                    Text(L10n.t("無法預覽此畫稿的色彩描述檔")).font(.caption)
                }
                Rectangle().fill(Color.white.opacity(0.16)).frame(height: 1)
                PenControls(pressure: model.pressure)
            }
            .font(.system(size: 13)).buttonStyle(PlainButtonStyle())
            .foregroundColor(Color.white).padding(12)
        }
        .background(panel).environment(\.colorScheme, .dark)
    }
}

// Only the independent trial supplies counts. Do not retain positions or host names.
struct TrialStatistics {
    var contacts = 0
    var other = 0
    var valid = 0
    var low: Float = 1
    var high: Float = 0
    mutating func measure(_ p: Float) {
        guard p.isFinite && p > 0 && p <= 1 else { return }
        valid += 1
        low = min(low,p)
        high = max(high,p)
    }
    var summary: String {
        let range = valid > 0 ? String(format:"%.1f–%.1f%%",low*100,high*100) : "not observed"
        return "Pen contacts \(contacts) | Other contacts \(other)\nPositive samples \(valid) | Pressure \(range)"
    }
}

@MainActor
private enum TrialHardware {
    static func machine() -> String {
        #if os(macOS)
        let key = "hw.model"
        #else
        let key = "hw.machine"
        #endif
        var count = 0
        guard sysctlbyname(key,nil,&count,nil,0) == 0, count > 1 && count <= 128 else { return "—" }
        var buf = [CChar](repeating:0,count:count)
        let ok = buf.withUnsafeMutableBufferPointer {
            sysctlbyname(key,$0.baseAddress,&count,nil,0) == 0
        }
        guard ok, buf.last == 0 else { return "—" }
        return String(cString:buf)
    }
    #if os(macOS)
    // Only ask for the public product string. Never use location, serial or registry IDs.
    static func tablets() -> String {
        var iterator: io_iterator_t = 0
        guard let matching = IOServiceMatching("IOHIDDevice"),
              IOServiceGetMatchingServices(0, matching, &iterator) == KERN_SUCCESS else { return "" }
        defer { IOObjectRelease(iterator) }
        var names = Set<String>()
        let pattern = #"^(Wacom )?(Intuos Pro (S|M|L|Small|Medium|Large)|Cintiq (Pro )?(13|16|17|22|24|27)|[PC]T[HLK]-?[0-9]{3,4})$|^(Huion )?Kamvas (Pro )?[0-9]{2}$|^(XP-Pen |XPPen )?(Artist|Deco) (Pro )?[0-9]{1,2}$"#
        for _ in 0..<256 {
            let service = IOIteratorNext(iterator)
            if service == 0 { break }
            defer { IOObjectRelease(service) }
            guard let product = IORegistryEntryCreateCFProperty(service,"Product" as CFString,kCFAllocatorDefault,0)?.takeRetainedValue() as? String,
                  product.utf8.count <= 56,
                  product.range(of:pattern,options:[.regularExpression,.caseInsensitive]) != nil else { continue }
            names.insert(product)
        }
        return names.sorted().prefix(4).joined(separator:" / ")
    }
    static func driver() -> String {
        let candidates = [
            ("WacomTabletDriver","/Library/Application Support/Tablet/WacomTabletDriver.app"),
            ("WacomTabletDriver","/Applications/Wacom Tablet/.Tablet/WacomTabletDriver.app"),
            ("HuionTablet","/Applications/HuionTablet.app"),
            ("PenTablet","/Applications/PenTablet/PenTablet.app"),
            ("XPPen","/Applications/XPPen/XPPen.app")
        ]
        var versions = Set<String>()
        for (label,path) in candidates {
            guard let bundle = Bundle(path:path),
                  let version = bundle.object(forInfoDictionaryKey:"CFBundleShortVersionString") as? String,
                  version.range(of:#"^[0-9]{1,6}([.-][0-9]{1,6}){1,5}$"#,options:.regularExpression) != nil else { continue }
            versions.insert(label+" "+version)
        }
        return versions.sorted().joined(separator:" / ")
    }
    #else
    static func tablets() -> String { machine() }
    static func driver() -> String { "iPadOS \(UIDevice.current.systemVersion) · UIKit" }
    #endif
}

@MainActor
private final class TrialDraft: ObservableObject {
    @Published var model = TrialHardware.tablets()
    @Published var pen = ""
    @Published var driver = TrialHardware.driver()
    @Published var steps = ""
    @Published var expected = ""
    @Published var actual = ""
    @Published var failed = false
}

@MainActor
private struct TrialIssue: View {
    let stats: TrialStatistics
    @Binding var showing: Bool
    @StateObject private var draft = TrialDraft()
    private func field(_ value: String) -> String {
        let line = value.components(separatedBy:.newlines).joined(separator:" ")
            .replacingOccurrences(of:"~",with:"～").replacingOccurrences(of:"@",with:"＠")
            .trimmingCharacters(in:.whitespaces)
        return line.isEmpty ? "—" : String(line.prefix(256))
    }
    private var report: String {
        #if os(macOS)
        let system = "macOS · AppKit"
        let version = "0.1.3 experimental.2 · macOS"
        #else
        let system = "iPadOS · UIKit"
        let version = "0.0.2-rc4.5"
        #endif
        return """
        ## Irism \(version) \(L10n.t("· 繪圖設備相容性"))
        ~~~text
        \(system) · \(ProcessInfo.processInfo.operatingSystemVersionString)
        Tablet / display: \(field(draft.model))
        Pen: \(field(draft.pen))
        Driver package / system: \(field(draft.driver))
        \(stats.summary)
        \(L10n.t("重現步驟："))\(field(draft.steps))
        \(L10n.t("預期結果："))\(field(draft.expected))
        \(L10n.t("實際結果："))\(field(draft.actual))
        ~~~
        """
    }
    private func copyReport() {
        #if os(macOS)
        let board = NSPasteboard.general
        board.clearContents()
        guard board.setString(report,forType:.string) else { draft.failed = true; return }
        #else
        UIPasteboard.general.setItems([["public.utf8-plain-text":report]],options:[.localOnly:true])
        #endif
        showing = false
    }
    var body: some View {
        VStack(alignment:.leading, spacing:10) {
            Text(L10n.t("繪圖設備相容性回報")).font(.headline)
            Text(L10n.t("請核對或修改型號和驅動套件。只複製預覽內容，請勿填入個人資料。")).font(.caption)
            ScrollView {
                VStack(spacing:8) {
                    TextField(L10n.t("裝置型號"),text:$draft.model)
                    TextField(L10n.t("筆型號"),text:$draft.pen)
                    TextField(L10n.t("驅動套件及版本"),text:$draft.driver)
                    TextField(L10n.t("重現步驟"),text:$draft.steps)
                    TextField(L10n.t("預期結果"),text:$draft.expected)
                    TextField(L10n.t("實際結果"),text:$draft.actual)
                    Text(report).font(.system(size:12,design:.monospaced))
                        .frame(maxWidth:.infinity,alignment:.leading).padding(10).background(well).cornerRadius(6)
                }.textFieldStyle(RoundedBorderTextFieldStyle())
            }
            if draft.failed { Text(L10n.t("剪貼簿忙碌，請重試。")).foregroundColor(.yellow) }
            HStack {
                Button(L10n.t("取消")) { showing = false }
                Spacer()
                Button(L10n.t("複製 Issue 內容")) { copyReport() }
            }.frame(minHeight:40)
        }
        .padding(18)
        .frame(minWidth:285,idealWidth:430,maxWidth:540,minHeight:320,idealHeight:530)
        .background(panel).foregroundColor(.white).environment(\.colorScheme,.dark)
    }
}

#if !os(macOS)
private enum L10n {
    static func t(_ key: String) -> String { key }
}
#endif
