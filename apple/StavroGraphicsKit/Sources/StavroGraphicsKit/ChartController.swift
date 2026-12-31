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

    /// Called after every input the engine took, so a view can keep its
    /// native text input in step with `textInput()`.
    var onInput: () -> Void = {}

    private var image: CGImage?

    /// Memory purges so far, and what the last one released.
    public private(set) var purges = 0
    public private(set) var lastPurge: PurgeReport?

    public init(page: PageWidth, size: CGSize = CGSize(width: 800, height: 600), scale: Double = 2) throws {
        let size = CGSize(width: max(size.width, 1), height: max(size.height, 1))
        engine = try ChartEngine(page: page, viewWidth: size.width, viewHeight: size.height, deviceScale: scale)
        viewSize = size
        deviceScale = scale
        KitLive.controllers.add(1)
    }

    deinit { KitLive.controllers.add(-1) }

    /// Monotonic seconds, the same clock as event and display-link timestamps.
    public nonisolated static func now() -> Double { CACurrentMediaTime() }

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

    // MARK: Memory

    /// The system is short of memory: the engine drops its caches, the last
    /// frame is let go and the view redraws. Document and view state stay.
    public func purge() {
        do {
            lastPurge = try engine.purge()
            purges += 1
            image = nil
            handle(.ignored, force: true)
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
        guard !steps.isEmpty else { return Reply.ignored }
        let samples = steps.map { ZoomSample(factor: $0.factor, focalX: $0.focalX, focalY: $0.focalY, time: $0.time) }
        return handle(engine.zoom(samples: samples))
    }

    @discardableResult
    public func pan(dx: Double, dy: Double, time: Double) -> Reply {
        handle(engine.pan(dx: dx, dy: dy, time: time))
    }

    /// A discrete scroll step (wheel notch, arrow key) in view points; the
    /// demo eases it (M3).
    @discardableResult
    public func scroll(dx: Double, dy: Double, time: Double) -> Reply {
        handle(engine.scroll(dx: dx, dy: dy, time: time))
    }

    /// A released pan with its velocity in view points per second: the demo
    /// continues it with inertia (M3).
    @discardableResult
    public func panEnd(vx: Double, vy: Double, time: Double) -> Reply {
        handle(engine.panEnd(vx: vx, vy: vy, time: time))
    }

    /// A native scroll event, classified by `ScrollInput`.
    @discardableResult
    public func scrollEvent(_ input: ScrollInput, time: Double) -> Reply {
        switch input {
        case let .pan(dx, dy): return pan(dx: dx, dy: dy, time: time)
        case let .scroll(dx, dy): return scroll(dx: dx, dy: dy, time: time)
        }
    }

    // MARK: Pointers and ink (M1)

    /// Coalesced pointer samples in order (pen, touch or mouse). The engine
    /// routes them: a contact the chart claims (`reply.capture`) is followed
    /// outside the view until up or cancel, which every Apple host gets for
    /// free (UITouch and AppKit drags keep delivering to the view that saw
    /// the down).
    @discardableResult
    public func pointer(_ samples: [PointerSample]) -> Reply {
        guard !samples.isEmpty else { return Reply.ignored }
        let reply = handle(engine.pointer(samples: samples))
        // A finished stroke or erase changes what Undo can do.
        if reply.handled, samples.contains(where: { $0.phase == .up || $0.phase == .cancel }) { inkChanged() }
        return reply
    }

    /// Predicted touches for contact `id`: drawn until the next real sample,
    /// never committed to a stroke.
    @discardableResult
    public func predicted(id: UInt64, points: [CGPoint], time: Double) -> Reply {
        guard !points.isEmpty else { return Reply.ignored }
        return handle(engine.predicted(id: id, points: points.map { ViewPoint(x: $0.x, y: $0.y) }, time: time))
    }

    /// Focus loss, the app moving to the background, a system gesture:
    /// every open stroke is dropped.
    @discardableResult
    public func cancelPointers(time: Double = ChartController.now()) -> Reply {
        handle(engine.cancelPointers(time: time))
    }

    /// Tap-to-click and drag-to-pan for contacts the chart does not claim.
    /// AppKit keeps it on; UIKit turns it off because its recognizers do it.
    public func setPointerFallback(_ on: Bool) {
        engine.setPointerFallback(on: on)
    }

    // MARK: Rich text (M8)

    /// The text card has keyboard focus: send keys with `textKey` and keep
    /// the ink shortcuts out of the way.
    public var textFocused: Bool { state()?.textFocused ?? false }

    /// M9: offer a key to the print preview before any other shortcut.
    /// Cmd+P opens and closes it; while it is open it takes every key
    /// (`+` `-` `0` zoom, `a` paper, `Escape` closes). `handled` is false
    /// when the key is not the preview's.
    @discardableResult
    public func previewKey(_ key: String, command: Bool, shift: Bool, time: Double) -> Reply {
        handle(engine.previewKey(key: key, command: command, shift: shift, time: time))
    }

    /// The print preview is open (see `previewKey`).
    public var previewOpen: Bool { state()?.previewOpen ?? false }

    /// The preview's paper name ("letter" or "a4").
    public var paper: String { state()?.paper ?? "letter" }

    /// A key for the text card (see `TextKey`): a named editing key or the
    /// typed characters, with its modifiers (`command` is Cmd).
    @discardableResult
    public func textKey(_ key: TextKey.Press, time: Double) -> Reply {
        handle(engine.textKey(key: key.key, shift: key.shift, alt: key.alt, command: key.command, time: time))
    }

    /// The text card as JSON (see `ChartEngine.textSummary`).
    public func textSummary() -> String {
        engine.textSummary()
    }

    /// A toolbar or menu ink control.
    @discardableResult
    public func control(_ control: InkControl) -> Reply {
        let reply = handle(engine.control(control: control))
        inkChanged()
        return reply
    }

    /// The shared ink keyboard shortcuts. `handled` is false when `key` is
    /// not one of them.
    @discardableResult
    public func shortcut(_ key: String, command: Bool, shift: Bool) -> Reply {
        let reply = handle(engine.shortcut(key: key, command: command, shift: shift))
        if reply.handled { inkChanged() }
        return reply
    }

    /// The current ink tool (the hosts enable finger gestures by it).
    public private(set) var tool: InkTool = .select

    /// Called after any ink control or shortcut changes tool, colour, width,
    /// smoothing or the undo stack.
    public var onInkChanged: () -> Void = {}

    func inkChanged() {
        if let s = state() { tool = s.tool }
        onInkChanged()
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

    /// The view set the current image on its layer.
    func didPresent() { engine.presented() }

    /// Draw time and work counters as JSON (see `ChartEngine.workSummary`).
    public func workSummary() -> String {
        engine.workSummary()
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

    /// The M3 viewport as JSON (see `ChartEngine.viewportSummary`).
    public func viewportSummary() -> String {
        engine.viewportSummary()
    }

    /// The M2 motion tile as JSON (see `ChartEngine.motionSummary`).
    public func motionSummary() -> String {
        engine.motionSummary()
    }

    // MARK: Private

    @discardableResult
    func handle(_ reply: Reply, force: Bool = false) -> Reply {
        let host = HostReply(repaint: reply.repaint || force, wantsFrame: reply.wantsFrame)
        if pacer.apply(host) == .start { onFramesNeeded(true) }
        if pacer.needsDisplay { image = nil; onNeedsDisplay() }
        onInput()
        return reply
    }

    private func fail(_ error: Error) {
        let message = (error as? LocalizedError)?.errorDescription ?? String(describing: error)
        lastError = message
        onError(message)
    }
}

extension Reply {
    /// Nothing happened.
    public static let ignored = Reply(handled: false, repaint: false, wantsFrame: false, capture: false)
}

/// The bundled input recordings replayed through the engine and compared
/// with their expected ink: the check every target runs.
public enum ReplayCheck {
    /// One line per fixture; throws on the first mismatch.
    public static func run() throws -> [String] {
        try replayFixtures().map { f in
            let engine = try ChartEngine(page: .fixed(width: 768), viewWidth: 816, viewHeight: 640, deviceScale: 1)
            _ = try engine.replay(script: f.script)
            let got = engine.inkSummary()
            if let diff = compareInk(expected: f.expected, actual: got) {
                throw EngineError.Layout(message: "replay \(f.name): \(diff)")
            }
            return "replay \(f.name): ok"
        }
    }
}

/// The M2 animation acceptance checks, run headless through the engine
/// with a controlled clock (the same checks every target runs).
public enum MotionCheck {
    /// The JSON report; throws unless every check passed.
    public static func run() throws -> String {
        let report = try motionCheck()
        guard let data = report.data(using: .utf8),
              let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              json["pass"] as? Bool == true
        else { throw EngineError.Layout(message: "motion check failed: \(report)") }
        return report
    }
}

/// The M3 viewport acceptance checks (1.1^5 at several frame rates, the
/// 200 ms settle, changing anchors, reversal, scrolling while zoomed, ink,
/// text and hit regions agreeing mid-animation), run headless through the
/// engine with a controlled clock: the same checks every target runs.
public enum ViewportCheck {
    /// The JSON report; throws unless every check passed.
    public static func run() throws -> String {
        let report = try viewportCheck()
        guard let data = report.data(using: .utf8),
              let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              json["pass"] as? Bool == true
        else { throw EngineError.Layout(message: "viewport check failed: \(report)") }
        return report
    }
}

/// The M4 vector path checks (joins, fill-rule holes, nested transforms
/// and clips, clean scaling, unchanged M0 glyphs, the gallery's reference
/// capture), run headless through the engine: the same checks every
/// target runs.
public enum PathsCheck {
    /// The JSON report; throws unless every check passed.
    public static func run() throws -> String {
        let report = try pathsCheck()
        guard let data = report.data(using: .utf8),
              let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              json["pass"] as? Bool == true
        else { throw EngineError.Layout(message: "paths check failed: \(report)") }
        return report
    }
}

/// The M5 image and offscreen checks (cached and direct pages agree at
/// 1x, 1.25x and 2x, moving the cached page repeats no layout or painting,
/// an annotation edit refreshes only its cache, a zoom re-renders once at
/// rest, layer effects, the board's reference capture), run headless
/// through the engine: the same checks every target runs.
public enum ImagesCheck {
    /// The JSON report; throws unless every check passed.
    public static func run() throws -> String {
        let report = try imagesCheck()
        guard let data = report.data(using: .utf8),
              let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              json["pass"] as? Bool == true
        else { throw EngineError.Layout(message: "images check failed: \(report)") }
        return report
    }
}

/// The M6 nested-view checks (moving the page carries its children, the
/// parent clips hold them, each interaction reaches the intended child, a
/// captured drag crosses children and ends cleanly on cancel, one child's
/// update leaves the other caches alone, cached and direct children agree,
/// the desk's reference capture), run headless through the engine: the
/// same checks every target runs.
public enum NestedCheck {
    /// The JSON report; throws unless every check passed.
    public static func run() throws -> String {
        let report = try nestedCheck()
        guard let data = report.data(using: .utf8),
              let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              json["pass"] as? Bool == true
        else { throw EngineError.Layout(message: "nested check failed: \(report)") }
        return report
    }
}

/// The M7 page curl checks (the grabbed point follows the pointer, holds
/// during a pause and reverses without a jump, releases complete or cancel
/// the turn, a page is grabbed again during automatic motion, orientation,
/// page order, shadows and ink at several scales, no page re-rendered during
/// a turn, idle, the reference curl capture), run headless through the
/// engine: the same checks every target runs.
public enum CurlCheck {
    /// The JSON report; throws unless every check passed.
    public static func run() throws -> String {
        let report = try curlCheck()
        guard let data = report.data(using: .utf8),
              let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              json["pass"] as? Bool == true
        else { throw EngineError.Layout(message: "curl check failed: \(report)") }
        return report
    }
}

/// The M9 print checks (the annotated page to PDF on Letter and A4, the
/// overlay sheets, PNGs at 72/144/300 dpi and the screen preview, all the
/// committed reference drawing; the PDFs reopened: page size, embedded
/// subset fonts, raster regions; the 100 mm rule; the preview flow; idle;
/// the reference capture), run headless through the engine: the same
/// checks every target runs.
public enum PrintCheck {
    /// The JSON report; throws unless every check passed. With `dir`, the
    /// PDFs, PNGs, ops texts and `print-check.json` are saved there.
    public static func run(dir: String? = nil) throws -> String {
        let report = try printCheck(dir: dir)
        guard let data = report.data(using: .utf8),
              let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              json["pass"] as? Bool == true
        else { throw EngineError.Layout(message: "print check failed: \(report)") }
        return report
    }
}

/// The M10 performance suite (`docs/M10-BUDGETS.md`): the 100-page
/// document scrolled, zoomed, annotated, resized and turned with sparks,
/// three runs, a resource loss and recovery per run and idle, on the
/// engine's CPU renderer. Every frame is handed to `presenter` inside its
/// timing. On macOS and iPadOS it is judged against the macOS app budget.
public enum PerfCheck {
    /// The JSON report (it says `"pass": false` when a budget or check
    /// missed; that is not thrown). With `dir`, it is also saved there as
    /// `m10-perf-macos-app.json` (`m10-perf-ipad-app.json` on an iPad).
    public static func run(dir: String? = nil, scale: Double, presenter: PerfPresenter) throws -> String {
        try perfCheck(dir: dir, deviceScale: scale, presenter: presenter)
    }

    /// Whether a report passed every budget and check.
    public static func passed(_ report: String) -> Bool {
        guard let data = report.data(using: .utf8),
              let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
        else { return false }
        return json["pass"] as? Bool == true
    }
}

/// Shows performance-suite frames on a layer: each frame becomes a CGImage
/// (no copy) set as the layer's contents and committed to the render server
/// before the next frame starts. The suite calls it on the thread that
/// started it (the main thread in the app).
public final class LayerPerfPresenter: PerfPresenter, @unchecked Sendable {
    public let layer: CALayer
    /// Called when the frame's point size changes (the window follows it).
    public var onSize: (CGSize) -> Void
    public private(set) var frames = 0
    private var size = CGSize.zero
    private let imageOnly = ProcessInfo.processInfo.environment["STAVRO_PERF_PRESENT"] == "image"

    public init(layer: CALayer, onSize: @escaping (CGSize) -> Void = { _ in }) {
        self.layer = layer
        self.onSize = onSize
    }

    public func present(frame: Frame) -> Bool {
        // The suite runs synchronously, so the run loop never drains the
        // autorelease pool: without this one, every frame's autoreleased
        // image and transaction objects lived until the suite returned
        // (+20 MB per run in the growth check).
        autoreleasepool {
            guard let image = frame.makeCGImage() else { return false }
            let points = CGSize(
                width: Double(frame.width) / frame.deviceScale,
                height: Double(frame.height) / frame.deviceScale
            )
            if points != size {
                size = points
                onSize(points)
            }
            // Diagnostic only (an unbudgeted run, see `present_override`
            // in chart/src/perf_check.rs): make the image but keep it off
            // the layer.
            if imageOnly {
                frames += 1
                return true
            }
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            layer.contentsScale = frame.deviceScale
            layer.contents = image
            CATransaction.commit()
            CATransaction.flush()
            frames += 1
            return true
        }
    }
}

/// M9 exports of the annotated page for the host's print system: the PDF
/// is at physical size (the paper's MediaBox) and must be printed at
/// actual size, never scaled to fit.
public enum PrintPage {
    /// The page (or, with `overlay`, the overlay sheet) as PDF bytes.
    public static func pdf(paper: String, overlay: Bool = false) throws -> Data {
        try printPdf(paperName: paper, overlay: overlay)
    }

    /// The page as a PNG stating `dpi` in its pHYs chunk.
    public static func png(paper: String, dpi: Double) throws -> Data {
        try printPng(paperName: paper, dpi: dpi)
    }
}

/// The M8 rich text checks (layout and line breaks, caret round trips with
/// affinity, motion, click/shift/drag selection across wrapped and
/// mixed-direction lines, grapheme clusters and the caret inside a
/// ligature at three zooms and three device scales, chords on syllables,
/// editing and undo, idle, the reference capture), run headless through
/// the engine: the same checks every target runs.
public enum TextCheck {
    /// The JSON report; throws unless every check passed.
    public static func run() throws -> String {
        let report = try textCheck()
        guard let data = report.data(using: .utf8),
              let json = try JSONSerialization.jsonObject(with: data) as? [String: Any],
              json["pass"] as? Bool == true
        else { throw EngineError.Layout(message: "text check failed: \(report)") }
        return report
    }

    /// The paragraph geometry JSON every target compares exactly.
    public static func geometry() throws -> String {
        try textGeometry()
    }
}

/// M8: how a hardware key reaches the text card while it has focus, the
/// same rules as the desktop and web hosts. Named editing keys keep their
/// name (and their modifiers); a character with Cmd or Option is a modified
/// key on its unmodified, lowercased character (Cmd+Z, Cmd+Shift+Z,
/// Cmd+A); any other character is typed as is. Auto-repeat moves and
/// deletes but never types, enters or escapes.
public enum TextKey {
    public struct Press: Equatable {
        public var key: String
        public var shift = false
        public var alt = false
        public var command = false

        public init(key: String, shift: Bool = false, alt: Bool = false, command: Bool = false) {
            self.key = key
            self.shift = shift
            self.alt = alt
            self.command = command
        }
    }

    /// The names the text card knows.
    public static let named: Set<String> = [
        "ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End",
        "Backspace", "Delete", "Enter", "Escape",
    ]

    /// What to send for one key: `name` is one of `named` (or nil),
    /// `characters` the typed text with Shift applied, `unmodified` the
    /// characters ignoring modifiers. Nil when the card should not see it
    /// (the host swallows it while the card has focus).
    public static func press(
        name: String?, characters: String, unmodified: String,
        shift: Bool, alt: Bool, command: Bool, control: Bool, isRepeat: Bool
    ) -> Press? {
        if control { return nil }
        if let name {
            guard named.contains(name) else { return nil }
            if isRepeat, name == "Enter" || name == "Escape" { return nil }
            return Press(key: name, shift: shift, alt: alt, command: command)
        }
        if alt || command {
            let key = unmodified.lowercased()
            guard key.count == 1, key != " ", !isRepeat || key == "z" else { return nil }
            return Press(key: key, shift: shift, alt: alt, command: command)
        }
        // Typed text: no control characters, no repeats.
        guard !isRepeat, !characters.isEmpty,
              characters.unicodeScalars.allSatisfy({ $0.value >= 0x20 && $0.value != 0x7F && !(0xF700...0xF8FF).contains($0.value) })
        else { return nil }
        return Press(key: characters)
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
