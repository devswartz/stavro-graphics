#if os(macOS)
import AppKit
import QuartzCore

/// AppKit host: an NSView that shows the engine's software-rendered frame as
/// its layer contents and forwards native input as portable samples.
///
/// - Mouse and tablet input are pointer samples (M1), pointer id 0. A mouse
///   is the ordinary path (no pressure): with the Select tool a click
///   selects a word and a drag pans, with an ink tool it draws. A tablet pen
///   (NSEvent subtype .tabletPoint) is a pen with `NSEvent.pressure`, and
///   its eraser end (from tabletProximity) erases. Tilt is not sent: AppKit
///   reports it as an x/y vector, not altitude/azimuth, and M1 does not use
///   it. Every drag event is sent; the app turns off AppKit's mouse
///   coalescing so a fast curve arrives at the device rate. AppKit keeps
///   sending drags to this view outside its bounds until the button lifts,
///   which is the capture the engine asks for.
/// - Z toggles zoom; V P H E, 1-4, [ ], S and Cmd+Z / Cmd+Shift+Z / Cmd+Y
///   are the shared ink shortcuts.
/// - The window resigning key cancels open strokes.
/// - Trackpad magnify sends its fractional factor and focal point per event
///   (the demo eases each sample about its own focal point, M3).
/// - Precise scroll (trackpad, Magic Mouse) pans at once, including the
///   OS's own momentum after the fingers lift (the native inertia is kept;
///   touching the trackpad stops it, as everywhere on macOS). A wheel notch
///   scrolls by an eased step. Arrow keys scroll; + / - zoom about the
///   centre, 0 goes back to 100%, I switches eased / immediate.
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
    private var penEraser = false
    private var resignObserver: NSObjectProtocol?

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
        if let resignObserver { NotificationCenter.default.removeObserver(resignObserver) }
        resignObserver = window.map { w in
            NotificationCenter.default.addObserver(
                forName: NSWindow.didResignKeyNotification, object: w, queue: .main
            ) { [weak self] _ in
                MainActor.assumeIsolated { _ = self?.controller.cancelPointers() }
            }
        }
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

    private func sample(_ event: NSEvent, _ phase: PointerPhase) -> PointerSample {
        let p = point(event)
        let pen = event.subtype == .tabletPoint
        return PointerSample(
            id: 0, kind: pen ? .pen : .mouse, phase: phase, x: p.x, y: p.y, time: event.timestamp,
            pressure: pen ? Double(event.pressure) : nil, altitude: nil, azimuth: nil,
            eraser: pen && penEraser,
            shift: event.modifierFlags.contains(.shift),
            alt: event.modifierFlags.contains(.option),
            command: event.modifierFlags.contains(.command)
        )
    }

    public override func mouseDown(with event: NSEvent) {
        window?.makeFirstResponder(self)
        controller.pointer([sample(event, .down)])
    }

    public override func mouseDragged(with event: NSEvent) {
        controller.pointer([sample(event, .move)])
    }

    public override func mouseUp(with event: NSEvent) {
        controller.pointer([sample(event, .up)])
    }

    public override func tabletProximity(with event: NSEvent) {
        penEraser = event.isEnteringProximity && event.pointingDeviceType == .eraser
    }

    /// Cmd+Z / Cmd+Shift+Z / Cmd+Y reach the view here when no menu item
    /// claims them.
    public override func performKeyEquivalent(with event: NSEvent) -> Bool {
        // M8: while the text card has focus Cmd+Z / Cmd+Shift+Z / Cmd+A are
        // its own (text undo, redo, select all), not the ink shortcuts.
        if window?.firstResponder === self, event.modifierFlags.contains(.command), controller.textFocused {
            if let press = textPress(event), controller.textKey(press, time: event.timestamp).handled {
                return true
            }
            return super.performKeyEquivalent(with: event)
        }
        guard window?.firstResponder === self,
              event.modifierFlags.intersection([.command, .control, .option]) == .command,
              let chars = event.charactersIgnoringModifiers?.lowercased()
        else { return super.performKeyEquivalent(with: event) }
        // M9: Cmd+P opens and closes the print preview.
        if controller.previewKey(
            chars, command: true, shift: event.modifierFlags.contains(.shift), time: event.timestamp
        ).handled {
            return true
        }
        if controller.shortcut(chars, command: true, shift: event.modifierFlags.contains(.shift)).handled {
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    /// The text card's view of a key event (see `TextKey`).
    private func textPress(_ event: NSEvent) -> TextKey.Press? {
        let name: String? = switch event.specialKey {
        case .leftArrow?: "ArrowLeft"
        case .rightArrow?: "ArrowRight"
        case .upArrow?: "ArrowUp"
        case .downArrow?: "ArrowDown"
        case .home?: "Home"
        case .end?: "End"
        case .delete?, .backspace?: "Backspace"
        case .deleteForward?: "Delete"
        case .carriageReturn?, .enter?, .newline?: "Enter"
        case nil where event.keyCode == 53: "Escape"
        case _?: "Unknown"
        case nil: nil
        }
        let flags = event.modifierFlags
        return TextKey.press(
            name: name, characters: event.characters ?? "",
            unmodified: event.charactersIgnoringModifiers ?? "",
            shift: flags.contains(.shift), alt: flags.contains(.option), command: flags.contains(.command),
            control: flags.contains(.control), isRepeat: event.isARepeat
        )
    }

    public override func keyDown(with event: NSEvent) {
        // M8: the text card takes every key while it has focus; keys it
        // does not know are swallowed rather than becoming ink shortcuts.
        if controller.textFocused {
            if let press = textPress(event) { controller.textKey(press, time: event.timestamp) }
            return
        }
        let mods = event.modifierFlags.intersection([.command, .control, .option])
        let chars = event.charactersIgnoringModifiers?.lowercased() ?? ""
        // M9: while the print preview is open it takes every key.
        if controller.previewOpen {
            let name = event.keyCode == 53 ? "Escape" : chars
            controller.previewKey(
                name, command: mods.contains(.command), shift: event.modifierFlags.contains(.shift),
                time: event.timestamp
            )
            return
        }
        let arrow: String? = switch event.specialKey {
        case .upArrow?: ArrowKey.up
        case .downArrow?: ArrowKey.down
        case .leftArrow?: ArrowKey.left
        case .rightArrow?: ArrowKey.right
        default: nil
        }
        if let arrow, mods.isEmpty {
            // A held arrow repeats: each repeat is one more eased step.
            controller.key(arrow, time: event.timestamp)
        } else if mods.isEmpty, !event.isARepeat, ["=", "+", "-", "_"].contains(chars) {
            // Zoom keys, with or without Shift (+ is Shift+= on many layouts).
            controller.key(chars, time: event.timestamp)
        } else if mods.isEmpty, chars == "z" {
            controller.key("z", time: event.timestamp)
        } else if event.modifierFlags.intersection([.control, .option]).isEmpty,
                  controller.shortcut(
                      chars, command: mods.contains(.command), shift: event.modifierFlags.contains(.shift)
                  ).handled {
            return
        } else if mods.isEmpty, !event.modifierFlags.contains(.shift), !event.isARepeat, chars.count == 1,
                  controller.key(chars, time: event.timestamp).handled {
            // The demo's own keys (the M2 motion tile: M N R X T B O C L).
            return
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
        guard let input = ScrollInput.from(
            dx: event.scrollingDeltaX, dy: event.scrollingDeltaY,
            precise: event.hasPreciseScrollingDeltas
        ) else { return }
        controller.scrollEvent(input, time: event.timestamp)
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
