import AppKit
import Metal
import QuartzCore

/// Optional presentation for the flipped AppKit canvas. The Rust document
/// stays on the CPU. An unchanged frame can be panned and resampled on the
/// GPU repeatedly without another upload or a readback to Core Graphics.
@MainActor
final class MetalPresenter {
    private weak var host: NSView?
    private let surface = CAMetalLayer()
    private let device: MTLDevice
    private let queue: MTLCommandQueue
    private let pipeline: MTLRenderPipelineState
    private var cachedImage: CGImage?
    private var cachedTexture: MTLTexture?
    private var failed = false

    init?(host: NSView) {
        guard let device = MTLCreateSystemDefaultDevice(),
              let queue = device.makeCommandQueue(),
              let space = CGColorSpace(name: CGColorSpace.sRGB),
              let library = try? device.makeLibrary(source: Self.shader, options: nil),
              let vertex = library.makeFunction(name: "paperVertex"),
              let fragment = library.makeFunction(name: "paperFragment") else { return nil }
        let descriptor = MTLRenderPipelineDescriptor()
        descriptor.vertexFunction = vertex
        descriptor.fragmentFunction = fragment
        descriptor.colorAttachments[0].pixelFormat = .bgra8Unorm_srgb
        guard let pipeline = try? device.makeRenderPipelineState(descriptor: descriptor) else {
            return nil
        }
        self.host = host
        self.device = device
        self.queue = queue
        self.pipeline = pipeline
        host.wantsLayer = true
        guard let parent = host.layer else { return nil }
        surface.device = device
        surface.pixelFormat = .bgra8Unorm_srgb
        surface.colorspace = space
        surface.framebufferOnly = true
        surface.isOpaque = false
        surface.isHidden = true
        surface.allowsNextDrawableTimeout = true
        surface.presentsWithTransaction = true
        surface.actions = ["hidden": NSNull(), "bounds": NSNull(), "position": NSNull(),
                           "contentsScale": NSNull(), "contents": NSNull()]
        parent.addSublayer(surface)
    }

    func hide() {
        surface.isHidden = true
    }

    func invalidateImage() {
        cachedImage = nil
        cachedTexture = nil
    }

    private func disable() {
        failed = true
        hide()
        invalidateImage()
        host?.needsDisplay = true
    }

    private func upload(_ image: CGImage, buffer: MTLCommandBuffer) -> MTLTexture? {
        if cachedImage === image, let texture = cachedTexture { return texture }
        // Keep allocations bounded and accept only the RGBA display surface
        // built by Canvas. In particular, never reinterpret an arbitrary ICC
        // document's raw working pixels as if they had already reached sRGB.
        let w = image.width, h = image.height
        guard w > 0, h > 0, w <= 8192, h <= 8192, w * h <= 16_777_216,
              image.bitsPerPixel == 32, image.bitsPerComponent == 8,
              image.alphaInfo == .noneSkipLast, image.bytesPerRow == w * 4,
              let data = image.dataProvider?.data, CFDataGetLength(data) >= w * h * 4,
              let bytes = CFDataGetBytePtr(data) else { return nil }
        let descriptor = MTLTextureDescriptor.texture2DDescriptor(
            pixelFormat: .rgba8Unorm_srgb, width: w, height: h, mipmapped: true)
        descriptor.storageMode = device.hasUnifiedMemory ? .shared : .managed
        descriptor.usage = .shaderRead
        // Never overwrite a texture while a previously submitted command
        // buffer might still sample it. The queue retains its own references.
        guard let texture = device.makeTexture(descriptor: descriptor) else { return nil }
        texture.replace(region: MTLRegionMake2D(0, 0, w, h), mipmapLevel: 0,
                        withBytes: bytes, bytesPerRow: w * 4)
        if texture.mipmapLevelCount > 1 {
            guard let mip = buffer.makeBlitCommandEncoder() else { return nil }
            mip.generateMipmaps(for: texture)
            mip.endEncoding()
        }
        return texture
    }

    /// Call after painting the background. False asks the host to draw the
    /// image itself. Keep the layer hidden for selection and gesture overlays.
    func present(image: CGImage, paper: CGRect, zoom: Int) -> Bool {
        guard !failed, let host = host, host.isFlipped, let parent = host.layer,
              surface.superlayer === parent, let window = host.window, window.isVisible,
              paper.width > 0, paper.height > 0,
              [paper.minX, paper.minY, paper.width, paper.height].allSatisfy({ $0.isFinite }),
              paper.intersects(host.bounds) else { hide(); return false }
        let view = host.bounds
        let backing = host.convertToBacking(view)
        let width = backing.width.rounded(), height = backing.height.rounded()
        guard view.width > 0, view.height > 0, width > 0, height > 0,
              width <= 8192, height <= 8192, width * height <= 16_777_216,
              let command = queue.makeCommandBuffer() else { hide(); return false }
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }
        surface.frame = parent.bounds
        surface.contentsScale = window.backingScaleFactor
        let size = CGSize(width: width, height: height)
        if surface.drawableSize != size { surface.drawableSize = size }
        surface.isHidden = false
        guard let drawable = surface.nextDrawable(),
              let texture = upload(image, buffer: command) else { hide(); return false }
        // Clip the actual draw, but keep the complete floating point paper
        // transform. Rounding the zoomed rectangle would move the pen anchor.
        let sx = CGFloat(drawable.texture.width) / view.width
        let sy = CGFloat(drawable.texture.height) / view.height
        let clip = paper.intersection(view)
        let x0 = max(0, Int(floor((clip.minX - view.minX) * sx)))
        let y0 = max(0, Int(floor((clip.minY - view.minY) * sy)))
        let x1 = min(drawable.texture.width, Int(ceil((clip.maxX - view.minX) * sx)))
        let y1 = min(drawable.texture.height, Int(ceil((clip.maxY - view.minY) * sy)))
        guard x1 > x0, y1 > y0 else { hide(); return false }
        var bounds = SIMD4<Float>(Float((paper.minX - view.minX) * sx),
                                  Float((paper.minY - view.minY) * sy),
                                  Float(paper.width * sx), Float(paper.height * sy))
        let ratio = max(Float(image.width) / bounds.z, Float(image.height) / bounds.w)
        var level: Float = zoom > 120 ? -1 : log2(max(1, ratio))
        let pass = MTLRenderPassDescriptor()
        pass.colorAttachments[0].texture = drawable.texture
        pass.colorAttachments[0].loadAction = .clear
        pass.colorAttachments[0].clearColor = MTLClearColorMake(0, 0, 0, 0)
        pass.colorAttachments[0].storeAction = .store
        guard let encoder = command.makeRenderCommandEncoder(descriptor: pass) else {
            hide()
            return false
        }
        encoder.setRenderPipelineState(pipeline)
        encoder.setScissorRect(MTLScissorRect(x: x0, y: y0, width: x1 - x0, height: y1 - y0))
        encoder.setFragmentTexture(texture, index: 0)
        encoder.setFragmentBytes(&bounds, length: MemoryLayout<SIMD4<Float>>.stride, index: 0)
        encoder.setFragmentBytes(&level, length: MemoryLayout<Float>.stride, index: 1)
        encoder.drawPrimitives(type: .triangle, vertexStart: 0, vertexCount: 3)
        encoder.endEncoding()
        command.addCompletedHandler { [weak self] result in
            if result.status == .error {
                DispatchQueue.main.async { [weak self] in self?.disable() }
            }
        }
        command.commit()
        // presentsWithTransaction synchronizes the layer with AppKit's CPU
        // fallback. Wait only for scheduling, never for pixel readback.
        command.waitUntilScheduled()
        guard command.status != .error else { disable(); return false }
        drawable.present()
        cachedImage = image
        cachedTexture = texture
        return true
    }

    private static let shader = """
    #include <metal_stdlib>
    using namespace metal;
    vertex float4 paperVertex(uint i [[vertex_id]]) {
        const float2 v[] = {float2(-1,-1), float2(3,-1), float2(-1,3)};
        return float4(v[i], 0, 1);
    }
    fragment float4 paperFragment(float4 pixel [[position]],
                                   texture2d<float> paper [[texture(0)]],
                                   constant float4 &rect [[buffer(0)]],
                                   constant float &lod [[buffer(1)]]) {
        float2 uv = (pixel.xy - rect.xy) / rect.zw;
        if (any(uv < 0.0f) || any(uv >= 1.0f)) return float4(0);
        constexpr sampler pixelSampler(coord::normalized, address::clamp_to_edge, filter::nearest);
        constexpr sampler mipSampler(coord::normalized, address::clamp_to_edge,
                                     filter::linear, mip_filter::linear);
        float4 c = lod < 0.0f ? paper.sample(pixelSampler, uv, level(0.0f))
                              : paper.sample(mipSampler, uv, level(lod));
        return float4(c.rgb, 1.0f);
    }
    """
}
