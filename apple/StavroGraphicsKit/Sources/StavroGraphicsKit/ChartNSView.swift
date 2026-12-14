#if os(macOS)
import AppKit
import QuartzCore

/// AppKit host: an NSView that shows the engine's software-rendered frame as
/// its layer contents and forwards native input as portable samples.
///
/// - Mouse click selects a word; Z toggles zoom.
/// - Trackpad magnify sends its fractional factor and focal point per event.
/// - Scroll (trackpad or wheel) pans.
/// - Backing-scale changes (moving between displays) re-render at the new
///   pixel density without changing zoom.
/// - A display link exists only while the engine wants frames; once settled
///   the view is idle with no timers.
@MainActor
public final class ChartNSView: NSView {
    public let controller: ChartController
    private var link: CADisplayLink?
    private let errorLabel = NSTextField(wrappingLabelWithString: "")
    private lazy var accessibility = ChartAccessibility(view: self)

    public init(controller: ChartController) {
        self.controller = controller
        super.init(frame: NSRect(origin: .zero, size: controller.viewSize))
        wantsLayer = true
        layerContentsRedrawPolicy = .onSetNeedsDisplay
        layer?.contentsGravity = .resize
        layer?.backgroundColor = CGColor(red: 226 / 255, green: 224 / 255, blue: 220 / 255, alpha: 1)

        errorLabel.textColor = .systemRed
        errorLabel.isHidden = true
        errorLabel.translatesAutoresizingMaskIntoConstraints = false
        addSubview(errorLabel)
        NSLayoutConstraint.activate([
            errorLabel.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            errorLabel.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            errorLabel.topAnchor.constraint(equalTo: topAnchor, constant: 12),
        ])

        controller.onNeedsDisplay = { [weak self] in self?.needsDisplay = true }
        controller.onFramesNeeded = { [weak self] on in self?.setFramesRunning(on) }
        controller.onError = { [weak self] message in
            self?.errorLabel.stringValue = message ?? ""
            self?.errorLabel.isHidden = message == nil
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    public override var isFlipped: Bool { true }
    public override var acceptsFirstResponder: Bool { true }
    public override var wantsUpdateLayer: Bool { true }

    public override func updateLayer() {
        guard let layer else { return }
        layer.contentsScale = backingScale
        layer.contents = controller.currentImage()
    }

    private var backingScale: Double {
        Double(window?.backingScaleFactor ?? layer?.contentsScale ?? 2)
    }

    // MARK: Geometry

    public override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        controller.resize(newSize, scale: backingScale)
    }

    public override func viewDidChangeBackingProperties() {
        super.viewDidChangeBackingProperties()
        controller.resize(bounds.size, scale: backingScale)
        needsDisplay = true
    }

    public override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        if window == nil {
            controller.detach()
        } else {
            controller.resize(bounds.size, scale: backingScale)
            window?.makeFirstResponder(self)
            needsDisplay = true
        }
    }

    // MARK: Input

    private func point(_ event: NSEvent) -> CGPoint {
        convert(event.locationInWindow, from: nil) // flipped: origin top-left
    }

    public override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        controller.click(at: point(event), time: event.timestamp)
    }

    public override func keyDown(with event: NSEvent) {
        let mods = event.modifierFlags.intersection([.command, .control, .option])
        if mods.isEmpty, event.charactersIgnoringModifiers?.lowercased() == "z" {
            controller.key("z", time: event.timestamp)
        } else {
            super.keyDown(with: event)
        }
    }

    public override func magnify(with event: NSEvent) {
        let p = point(event)
        if let step = Magnify.step(magnification: event.magnification, x: p.x, y: p.y, time: event.timestamp) {
            controller.zoom([step])
        }
    }

    public override func scrollWheel(with event: NSEvent) {
        guard let d = ScrollPan.delta(
            dx: event.scrollingDeltaX, dy: event.scrollingDeltaY,
            precise: event.hasPreciseScrollingDeltas
        ) else { return }
        controller.pan(dx: d.dx, dy: d.dy, time: event.timestamp)
    }

    // MARK: Frames

    private func setFramesRunning(_ on: Bool) {
        if on {
            guard link == nil else { return }
            let link = displayLink(target: self, selector: #selector(step(_:)))
            link.add(to: .main, forMode: .common)
            self.link = link
        } else {
            link?.invalidate()
            link = nil
        }
    }

    /// True while a display link exists (for diagnostics and tests).
    public var isAnimating: Bool { link != nil }

    @objc private func step(_ link: CADisplayLink) {
        controller.tick(time: link.timestamp)
    }

    // MARK: Accessibility (stub, see apple/ACCESSIBILITY.md)

    // AppKit does not promote the custom children of an ignored view, so the
    // chart is a group element that owns its text elements.
    public override func isAccessibilityElement() -> Bool { true }

    public override func accessibilityRole() -> NSAccessibility.Role? { .group }

    public override func accessibilityLabel() -> String? { "Chart" }

    public override func accessibilityChildren() -> [Any]? {
        accessibility.macElements()
    }
}
#endif
