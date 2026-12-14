// The part of the native hosts that AppKit and UIKit share: it owns the
// engine, turns its replies into display-link and redraw decisions, and turns
// rendered frames into CGImages. The views only translate native events.

import CoreGraphics
import Foundation
import QuartzCore
@_exported import StavroGraphicsCore
@_exported import StavroGraphicsFFI

@MainActor
public final class ChartController {
    public let engine: ChartEngine
    public private(set) var pacer = FramePacer()
    public private(set) var viewSize: CGSize
    public private(set) var deviceScale: Double
    /// The last error, shown by the host. Nil when healthy.
    public private(set) var lastError: String?

    /// Ask the view to redraw (set needsDisplay). The host draws by calling
    /// `currentImage()`, which renders only when something changed.
    public var onNeedsDisplay: () -> Void = {}
    /// Start (true) or stop (false) the display link.
    public var onFramesNeeded: (Bool) -> Void = { _ in }
    /// Report an error or clear it (nil). Hosts show it visibly.
    public var onError: (String?) -> Void = { _ in }

    private var image: CGImage?

    public init(page: PageWidth, size: CGSize = CGSize(width: 800, height: 600), scale: Double = 2) throws {
        let size = CGSize(width: max(size.width, 1), height: max(size.height, 1))
        engine = try ChartEngine(page: page, viewWidth: size.width, viewHeight: size.height, deviceScale: scale)
        viewSize = size
        deviceScale = scale
    }

    /// Monotonic seconds, the same clock as event and display-link timestamps.
    public static func now() -> Double { CACurrentMediaTime() }

    // MARK: Geometry

    public func resize(_ size: CGSize, scale: Double) {
        guard size.width >= 1, size.height >= 1, scale > 0 else { return }
        guard size != viewSize || scale != deviceScale else { return }
        do {
            let reply = try engine.resize(viewWidth: size.width, viewHeight: size.height, deviceScale: scale)
            viewSize = size
            deviceScale = scale
            image = nil
            handle(reply, force: true)
        } catch {
            fail(error)
        }
    }

    // MARK: Input (points in view coordinates, origin top-left)

    @discardableResult
    public func click(at p: CGPoint, time: Double) -> Reply {
        handle(engine.click(x: p.x, y: p.y, time: time))
    }

    @discardableResult
    public func key(_ key: String, time: Double) -> Reply {
        handle(engine.key(key: key, time: time))
    }

    @discardableResult
    public func zoom(_ steps: [ZoomStep]) -> Reply {
        guard !steps.isEmpty else { return Reply(handled: false, repaint: false, wantsFrame: false) }
        let samples = steps.map { ZoomSample(factor: $0.factor, focalX: $0.focalX, focalY: $0.focalY, time: $0.time) }
        return handle(engine.zoom(samples: samples))
    }

    @discardableResult
    public func pan(dx: Double, dy: Double, time: Double) -> Reply {
        handle(engine.pan(dx: dx, dy: dy, time: time))
    }

    @discardableResult
    public func stylus(_ samples: [StylusSample]) -> Reply {
        guard !samples.isEmpty else { return Reply(handled: false, repaint: false, wantsFrame: false) }
        return handle(engine.stylus(samples: samples))
    }

    /// Toolbar and menu zoom: the same sample path as a pinch, about the
    /// view centre.
    public func zoomIn() {
        zoom([ZoomButton.zoomIn(centerX: viewSize.width / 2, centerY: viewSize.height / 2, time: Self.now())])
    }

    public func zoomOut() {
        zoom([ZoomButton.zoomOut(centerX: viewSize.width / 2, centerY: viewSize.height / 2, time: Self.now())])
    }

    /// The demo's Z shortcut (toggle 1x / 1.25x about the page origin).
    public func toggleZoom() {
        key("z", time: Self.now())
    }

    // MARK: Frames

    /// Called by the display link while frames are wanted.
    public func tick(time: Double) {
        let reply = engine.frame(time: time)
        let action = pacer.tick(HostReply(repaint: reply.repaint, wantsFrame: reply.wantsFrame))
        if action == .stop { onFramesNeeded(false) }
        if pacer.needsDisplay { image = nil; onNeedsDisplay() }
    }

    /// The view left its window.
    public func detach() {
        if pacer.detach() == .stop { onFramesNeeded(false) }
    }

    /// The frame to show, rendering only if the engine changed since the last
    /// call. Nil (and a visible error) if rendering failed.
    public func currentImage() -> CGImage? {
        if let image, !pacer.needsDisplay { return image }
        do {
            let frame = try engine.render()
            image = frame.makeCGImage()
            pacer.didDisplay()
            if image == nil { fail(EngineError.Render(message: "could not wrap the frame in a CGImage")) }
            return image
        } catch {
            fail(error)
            return nil
        }
    }

    // MARK: Export and accessibility

    /// Write the print sheet. The same PDF the headless demo writes.
    public func exportPDF(to url: URL) throws -> PdfExport {
        try engine.exportPdf(path: url.path)
    }

    public func textElements() -> [TextElement] {
        engine.textElements()
    }

    public func state() -> EngineState? {
        try? engine.state()
    }

    // MARK: Private

    @discardableResult
    private func handle(_ reply: Reply, force: Bool = false) -> Reply {
        let host = HostReply(repaint: reply.repaint || force, wantsFrame: reply.wantsFrame)
        if pacer.apply(host) == .start { onFramesNeeded(true) }
        if pacer.needsDisplay { image = nil; onNeedsDisplay() }
        return reply
    }

    private func fail(_ error: Error) {
        let message = (error as? LocalizedError)?.errorDescription ?? String(describing: error)
        lastError = message
        onError(message)
    }
}

extension Frame {
    /// Wrap the opaque RGBA8 frame (top row first) without copying.
    public func makeCGImage() -> CGImage? {
        guard width > 0, height > 0, rgba.count >= Int(bytesPerRow) * Int(height),
              let provider = CGDataProvider(data: rgba as CFData),
              let space = CGColorSpace(name: CGColorSpace.sRGB)
        else { return nil }
        return CGImage(
            width: Int(width), height: Int(height),
            bitsPerComponent: 8, bitsPerPixel: 32, bytesPerRow: Int(bytesPerRow),
            space: space,
            bitmapInfo: CGBitmapInfo(rawValue: CGImageAlphaInfo.noneSkipLast.rawValue),
            provider: provider, decode: nil, shouldInterpolate: false, intent: .defaultIntent
        )
    }
}
