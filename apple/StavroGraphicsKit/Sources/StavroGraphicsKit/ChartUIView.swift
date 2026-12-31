#if os(iOS)
import QuartzCore
import UIKit

/// UIKit host: a UIView that shows the engine's software-rendered frame as
/// its layer contents and forwards native input as portable samples.
///
/// - Finger tap selects a word; a hardware-keyboard Z toggles zoom, and the
///   shared ink shortcuts work from a hardware keyboard.
/// - UIPinchGestureRecognizer sends one fractional sample per change, with
///   its own focal point and time (product of the steps = gesture scale).
/// - Pan (and trackpad scroll) pans: one or two fingers with the Select
///   tool, two fingers with an ink tool (one finger draws then). On release
///   the recognizer's velocity continues the pan with inertia (M3), and the
///   next finger down catches it where it is shown (the engine does this
///   from the touch's pointer sample; the tap that catches does not select).
/// - Hardware keyboard: arrows scroll, + / - zoom about the centre, 0 goes
///   back to 100%, I switches eased / immediate.
/// - Every touch is also sent as pointer samples (M1): Apple Pencil is a pen
///   with pressure (force / maximumPossibleForce), altitude and azimuth;
///   a finger is a touch with no pressure (the ordinary path). The id is the
///   UITouch's identity, stable from began to ended. Coalesced touches are
///   sent as one ordered batch per event, each with its own timestamp;
///   predicted touches go to the engine as display-only points. The engine
///   decides what draws: a pencil always does, a finger only with an ink
///   tool, and a finger after the pencil is treated as a resting palm.
///   UIKit keeps delivering a touch to this view after it leaves the bounds,
///   which is the capture the engine asks for. The engine's tap/pan fallback
///   is off because the recognizers above already do that.
/// - While a text block is being edited a `ChartTextField` over the chart
///   is first responder, which shows the on-screen keyboard and brings
///   input methods, autocorrect and dictation. It goes away with the text's
///   focus.
/// - Resigning active (app switch, Control Center) cancels open strokes.
/// - A memory warning drops the engine's caches and redraws; the document and
///   view state stay.
/// - A CADisplayLink exists only while the engine wants frames.
/// - M11: a hardware keyboard gets UIKeyCommands built from the command
///   catalog (shown in the Cmd-hold overlay, grouped by menu); each runs
///   through the area's key routing, so the text card keeps Cmd+Z and its
///   typing. Becoming and resigning first responder is the area's focus.
///   Accessibility comes from the engine's tree (see `ChartAccessibility`).
@MainActor
public final class ChartUIView: UIView, UIGestureRecognizerDelegate {
    public let controller: ChartController
    private var link: CADisplayLink?
    private var pinch = PinchTracker()
    private var panRecognizer: UIPanGestureRecognizer?
    private var tapRecognizer: UITapGestureRecognizer?
    private let errorLabel = UILabel()
    private lazy var accessibility = ChartAccessibility(controller: controller)
    private let accessElements = ChartAccessibility.IOSElements()
    private var accessPending = false
    private var accessScheduled = false
    private let textField: ChartTextField
    /// First responder is passing between the chart and its text field: the
    /// area keeps its focus.
    private var passingFocus = false
    /// The keyboard's last frame on the screen (off it once dismissed).
    private var keyboard: CGRect?

    deinit { KitLive.views.add(-1) }

    public init(controller: ChartController) {
        self.controller = controller
        textField = ChartTextField(controller: controller)
        super.init(frame: CGRect(origin: .zero, size: controller.viewSize))
        isMultipleTouchEnabled = true
        backgroundColor = UIColor(red: 226 / 255, green: 224 / 255, blue: 220 / 255, alpha: 1)
        layer.contentsGravity = .resize

        let fingers = [UITouch.TouchType.direct.rawValue, UITouch.TouchType.indirectPointer.rawValue]
            .map { NSNumber(value: $0) }
        let tap = UITapGestureRecognizer(target: self, action: #selector(onTap(_:)))
        tap.allowedTouchTypes = fingers
        let pinchRecognizer = UIPinchGestureRecognizer(target: self, action: #selector(onPinch(_:)))
        pinchRecognizer.allowedTouchTypes = fingers
        let pan = UIPanGestureRecognizer(target: self, action: #selector(onPan(_:)))
        pan.allowedTouchTypes = fingers
        pan.allowedScrollTypesMask = .continuous
        pan.maximumNumberOfTouches = 2
        for g in [tap, pinchRecognizer, pan] as [UIGestureRecognizer] {
            g.delegate = self
            addGestureRecognizer(g)
        }
        panRecognizer = pan
        tapRecognizer = tap
        controller.setPointerFallback(false)
        KitLive.views.add(1)

        errorLabel.textColor = .systemRed
        errorLabel.numberOfLines = 0
        errorLabel.isHidden = true
        errorLabel.translatesAutoresizingMaskIntoConstraints = false
        addSubview(errorLabel)
        NSLayoutConstraint.activate([
            errorLabel.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            errorLabel.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            errorLabel.topAnchor.constraint(equalTo: safeAreaLayoutGuide.topAnchor, constant: 12),
        ])

        // Moving to a screen with another scale (e.g. Sidecar, external display).
        registerForTraitChanges([UITraitDisplayScale.self]) { (view: ChartUIView, _: UITraitCollection) in
            view.displayScaleChanged()
        }

        textField.frame = bounds
        textField.autoresizingMask = [.flexibleWidth, .flexibleHeight]
        addSubview(textField)
        textField.onPress = { [weak self] in self?.fieldPress($0) ?? false }
        textField.onResign = { [weak self] in
            guard let self, !passingFocus else { return }
            controller.focus(false)
        }
        controller.onInput = { [weak self] in self?.syncTextField() }
        for name in [UIResponder.keyboardDidShowNotification, UIResponder.keyboardDidChangeFrameNotification] {
            NotificationCenter.default.addObserver(
                self, selector: #selector(keyboardMoved(_:)), name: name, object: nil
            )
        }

        let previousDisplay = controller.onNeedsDisplay
        controller.onNeedsDisplay = { [weak self] in
            previousDisplay()
            guard let self else { return }
            layer.setNeedsDisplay()
            accessibility.invalidate()
            accessPending = true
            if !isAnimating, !accessScheduled {
                // Coalesced to one post per run-loop turn.
                accessScheduled = true
                DispatchQueue.main.async { [weak self] in
                    guard let self else { return }
                    accessScheduled = false
                    if accessPending, !isAnimating { postLayoutChanged() }
                }
            }
        }
        controller.onFramesNeeded = { [weak self] on in self?.setFramesRunning(on) }
        controller.onError = { [weak self] message in
            self?.errorLabel.text = message
            self?.errorLabel.isHidden = message == nil
        }
        let previous = controller.onInkChanged
        controller.onInkChanged = { [weak self] in
            previous()
            self?.inkToolChanged()
        }
        NotificationCenter.default.addObserver(
            self, selector: #selector(resignedActive),
            name: UIApplication.willResignActiveNotification, object: nil
        )
        NotificationCenter.default.addObserver(
            self, selector: #selector(memoryWarning),
            name: UIApplication.didReceiveMemoryWarningNotification, object: nil
        )
    }

    /// With an ink tool one finger draws, so taps and one-finger pans are
    /// left to the engine and pan needs two fingers.
    private func inkToolChanged() {
        let select = controller.tool == .select
        panRecognizer?.minimumNumberOfTouches = select ? 1 : 2
        tapRecognizer?.isEnabled = select
    }

    @objc private func memoryWarning() {
        controller.purge()
    }

    @objc private func resignedActive() {
        controller.cancelPointers()
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    public override var canBecomeFirstResponder: Bool { true }

    public override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok, !passingFocus { controller.focus(true) }
        return ok
    }

    public override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        if ok, !passingFocus { controller.focus(false) }
        return ok
    }

    /// The chart or its text field is first responder.
    var hasKeyboardFocus: Bool { isFirstResponder || textField.isFirstResponder }

    /// After every input: the text field is first responder exactly while
    /// the focused chart edits text.
    private func syncTextField() {
        let moved = textField.sync()
        if moved { revealCaret() }
        guard !passingFocus else { return }
        passingFocus = true
        if textField.isEditing {
            if isFirstResponder { textField.becomeFirstResponder() }
        } else if textField.isFirstResponder {
            becomeFirstResponder()
        }
        passingFocus = false
    }

    @objc private func keyboardMoved(_ note: Notification) {
        keyboard = (note.userInfo?[UIResponder.keyboardFrameEndUserInfoKey] as? NSValue)?.cgRectValue
        revealCaret()
    }

    /// Pan the edited line out from under the keyboard.
    private func revealCaret() {
        guard textField.isFirstResponder, let window, let keyboard,
              let caret = controller.textInput().map({ ChartAccessibility.rect($0.candidate) }) else { return }
        let covered = convert(window.convert(keyboard, from: window.screen.coordinateSpace), from: window)
        let overlap = caret.maxY + 12 - covered.minY
        if covered.intersects(bounds), overlap > 0 {
            controller.pan(dx: 0, dy: -overlap, time: ChartController.now())
        }
    }

    // MARK: Key commands (M11)

    /// The catalog's shortcuts as key commands. Plain-key ones are left out
    /// while the text card has focus, so typing reaches it.
    public override var keyCommands: [UIKeyCommand]? {
        let typing = controller.textFocused || controller.previewOpen
        return Catalog.commands.compactMap { c in
            guard let s = c.shortcut, s.command || !typing else { return nil }
            var flags: UIKeyModifierFlags = []
            if s.command { flags.insert(.command) }
            if s.shift { flags.insert(.shift) }
            if s.alt { flags.insert(.alternate) }
            let k = UIKeyCommand(
                title: c.label, action: #selector(runKeyCommand(_:)), input: s.key, modifierFlags: flags,
                propertyList: c.id
            )
            k.discoverabilityTitle = "\(Catalog.title(c.group)): \(c.label)"
            k.wantsPriorityOverSystemBehavior = true
            return k
        }
    }

    @objc private func runKeyCommand(_ sender: UIKeyCommand) {
        guard let input = sender.input else { return }
        let f = sender.modifierFlags
        let time = ChartController.now()
        controller.areaKey(
            input, shift: f.contains(.shift), alt: f.contains(.alternate), command: f.contains(.command), time: time
        )
    }

    public override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
        if action == #selector(runKeyCommand(_:)) {
            guard let id = (sender as? UIKeyCommand)?.propertyList as? String else { return false }
            // The text card's own Cmd+Z / Cmd+Shift+Z are always taken.
            if controller.textFocused || controller.previewOpen { return true }
            return controller.controls()?.command(id)?.enabled ?? false
        }
        return super.canPerformAction(action, withSender: sender)
    }

    // UIView is its layer's delegate; supplying contents here replaces draw(_:).
    public override func display(_ layer: CALayer) {
        layer.contentsScale = displayScale
        let image = controller.currentImage()
        layer.contents = image
        if image != nil { controller.didPresent() }
    }

    private var displayScale: Double {
        let s = traitCollection.displayScale
        return s > 0 ? Double(s) : 2
    }

    // MARK: Geometry

    public override func layoutSubviews() {
        super.layoutSubviews()
        controller.resize(bounds.size, scale: displayScale)
    }

    private func displayScaleChanged() {
        controller.resize(bounds.size, scale: displayScale)
        layer.setNeedsDisplay()
    }

    public override func didMoveToWindow() {
        super.didMoveToWindow()
        if window == nil {
            controller.detach()
        } else {
            becomeFirstResponder()
            layer.setNeedsDisplay()
        }
    }

    // MARK: Gestures

    public func gestureRecognizer(
        _ g: UIGestureRecognizer,
        shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer
    ) -> Bool {
        // Pinch and two-finger pan run together, as in Maps and Photos.
        (g is UIPinchGestureRecognizer && other is UIPanGestureRecognizer)
            || (g is UIPanGestureRecognizer && other is UIPinchGestureRecognizer)
    }

    @objc private func onTap(_ g: UITapGestureRecognizer) {
        guard g.state == .ended else { return }
        controller.click(at: g.location(in: self), time: ChartController.now())
    }

    @objc private func onPinch(_ g: UIPinchGestureRecognizer) {
        switch g.state {
        case .began:
            pinch.began(scale: Double(g.scale))
        case .changed:
            let p = g.location(in: self)
            if let step = pinch.changed(scale: Double(g.scale), x: p.x, y: p.y, time: ChartController.now()) {
                controller.zoom([step])
            }
        default:
            pinch.ended()
        }
    }

    @objc private func onPan(_ g: UIPanGestureRecognizer) {
        guard g.state == .changed || g.state == .ended else { return }
        let now = ChartController.now()
        let t = g.translation(in: self)
        g.setTranslation(.zero, in: self)
        if t != .zero { controller.pan(dx: t.x, dy: t.y, time: now) }
        if g.state == .ended {
            let v = g.velocity(in: self)
            controller.panEnd(vx: v.x, vy: v.y, time: now)
        }
    }

    // MARK: Pointers (Apple Pencil and fingers)

    private static func id(_ touch: UITouch) -> UInt64 {
        UInt64(UInt(bitPattern: ObjectIdentifier(touch).hashValue))
    }

    /// `modifiers`: a hardware keyboard's modifiers with the touch (M8:
    /// Shift extends a text selection).
    private func sample(
        _ t: UITouch, id: UInt64, phase: PointerPhase, modifiers: UIKeyModifierFlags = []
    ) -> PointerSample {
        let p = t.preciseLocation(in: self)
        let pencil = t.type == .pencil
        return PointerSample(
            id: id, kind: pencil ? .pen : .touch, phase: phase, x: p.x, y: p.y, time: t.timestamp,
            pressure: pencil
                ? PencilPressure.pressure(force: Double(t.force), maximumPossibleForce: Double(t.maximumPossibleForce))
                : nil,
            altitude: pencil ? Double(t.altitudeAngle) : nil,
            azimuth: pencil ? Double(t.azimuthAngle(in: self)) : nil,
            eraser: false,
            shift: modifiers.contains(.shift),
            alt: modifiers.contains(.alternate),
            command: modifiers.contains(.command)
        )
    }

    /// One ordered batch for this event: for each touch its coalesced
    /// samples (moves), the last one carrying `phase`.
    private func samples(_ touches: Set<UITouch>, _ event: UIEvent?, _ phase: PointerPhase) -> [PointerSample] {
        var out: [PointerSample] = []
        let mods = event?.modifierFlags ?? []
        for touch in touches.sorted(by: { $0.timestamp < $1.timestamp }) {
            let id = Self.id(touch)
            let coalesced = phase == .down ? [] : (event?.coalescedTouches(for: touch) ?? [])
            for t in coalesced.dropLast() {
                out.append(sample(t, id: id, phase: .move, modifiers: mods))
            }
            out.append(sample(coalesced.last ?? touch, id: id, phase: phase, modifiers: mods))
        }
        return out
    }

    private func sendPredictions(_ touches: Set<UITouch>, _ event: UIEvent?) {
        for touch in touches {
            let predicted = event?.predictedTouches(for: touch) ?? []
            guard let last = predicted.last else { continue }
            controller.predicted(
                id: Self.id(touch), points: predicted.map { $0.preciseLocation(in: self) }, time: last.timestamp
            )
        }
    }

    public override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        // The touch settles where focus goes before the keyboard follows.
        if !hasKeyboardFocus {
            passingFocus = true
            if becomeFirstResponder() { controller.focus(true) }
            passingFocus = false
        }
        controller.pointer(samples(touches, event, .down))
        super.touchesBegan(touches, with: event)
    }

    public override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        controller.pointer(samples(touches, event, .move))
        sendPredictions(touches, event)
        super.touchesMoved(touches, with: event)
    }

    public override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        controller.pointer(samples(touches, event, .up))
        super.touchesEnded(touches, with: event)
    }

    public override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        controller.pointer(samples(touches, event, .cancel))
        super.touchesCancelled(touches, with: event)
    }

    // MARK: Hardware keyboard

    /// The text card's view of a hardware key (see `TextKey`).
    private func textPress(_ key: UIKey) -> TextKey.Press? {
        let name: String? = switch key.keyCode {
        case .keyboardLeftArrow: "ArrowLeft"
        case .keyboardRightArrow: "ArrowRight"
        case .keyboardUpArrow: "ArrowUp"
        case .keyboardDownArrow: "ArrowDown"
        case .keyboardHome: "Home"
        case .keyboardEnd: "End"
        case .keyboardDeleteOrBackspace: "Backspace"
        case .keyboardDeleteForward: "Delete"
        case .keyboardReturnOrEnter, .keypadEnter: "Enter"
        case .keyboardEscape: "Escape"
        default: nil
        }
        let flags = key.modifierFlags
        return TextKey.press(
            name: name, characters: key.characters, unmodified: key.charactersIgnoringModifiers,
            shift: flags.contains(.shift), alt: flags.contains(.alternate), command: flags.contains(.command),
            control: flags.contains(.control), isRepeat: false
        )
    }

    /// A key pressed while the text field is first responder. The field's own
    /// text handling types and deletes; caret keys, Escape and Cmd shortcuts
    /// keep the shared mapping.
    private func fieldPress(_ press: UIPress) -> Bool {
        guard let key = press.key else { return false }
        let moves: Bool = switch key.keyCode {
        case .keyboardLeftArrow, .keyboardRightArrow, .keyboardUpArrow, .keyboardDownArrow,
             .keyboardHome, .keyboardEnd, .keyboardDeleteForward, .keyboardEscape: true
        default: key.modifierFlags.contains(.command)
        }
        guard moves, let p = textPress(key) else { return false }
        return controller.textKey(p, time: press.timestamp).handled
    }

    public override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        // What the text field passes on is UIKit's.
        if textField.isFirstResponder {
            super.pressesBegan(presses, with: event)
            return
        }
        // M8: the text card takes every key while it has focus.
        if controller.textFocused {
            var any = false
            for press in presses {
                guard let key = press.key else { continue }
                any = true
                if let p = textPress(key) { controller.textKey(p, time: press.timestamp) }
            }
            if !any { super.pressesBegan(presses, with: event) }
            return
        }
        var handled = false
        for press in presses {
            guard let key = press.key else { continue }
            let chars = key.charactersIgnoringModifiers.lowercased()
            let command = key.modifierFlags.contains(.command)
            let shift = key.modifierFlags.contains(.shift)
            // M9: Cmd+P opens and closes the print preview, which then owns
            // its plain keys (+ - 0 zoom, A paper, arrows, Escape closes), as
            // the area routes them (takes_shortcut agrees).
            let name = key.keyCode == .keyboardEscape ? "Escape" : chars
            if controller.previewOpen || (command && chars == "p") {
                let alt = key.modifierFlags.contains(.alternate)
                if controller.previewOpen, !command,
                   !controller.takesShortcut(name, shift: shift, alt: alt, command: command) {
                    continue
                }
                controller.areaKey(name, shift: shift, alt: alt, command: command, time: press.timestamp)
                handled = true
                continue
            }
            let plain = key.modifierFlags.intersection([.command, .control, .alternate]).isEmpty
            let arrow: String? = switch key.keyCode {
            case .keyboardUpArrow: ArrowKey.up
            case .keyboardDownArrow: ArrowKey.down
            case .keyboardLeftArrow: ArrowKey.left
            case .keyboardRightArrow: ArrowKey.right
            default: nil
            }
            if let arrow, plain {
                controller.areaKey(arrow, shift: shift, alt: false, command: false, time: press.timestamp)
                handled = true
            } else if key.modifierFlags.intersection([.control, .alternate]).isEmpty, chars.count == 1,
                      controller.areaKey(chars, shift: shift, alt: false, command: command, time: press.timestamp)
                          .handled {
                // The catalog's shortcuts and the cards' own keys (the M2
                // motion tile: M N R X T B O C L), routed by the area.
                handled = true
            }
        }
        if !handled { super.pressesBegan(presses, with: event) }
    }

    // MARK: Frames

    private func setFramesRunning(_ on: Bool) {
        if on {
            guard link == nil else { return }
            let link = CADisplayLink(target: self, selector: #selector(step(_:)))
            link.add(to: .main, forMode: .common)
            self.link = link
        } else {
            link?.invalidate()
            link = nil
            if accessPending { postLayoutChanged() }
        }
    }

    public var isAnimating: Bool { link != nil }

    @objc private func step(_ link: CADisplayLink) {
        controller.tick(time: link.timestamp)
    }

    // MARK: Accessibility (M11, see apple/ACCESSIBILITY.md)

    public override var isAccessibilityElement: Bool {
        get { false }
        set {}
    }

    public override var accessibilityElements: [Any]? {
        get { accessibility.syncIOS(self, into: accessElements) }
        set {}
    }

    /// Run an accessibility action from an element.
    @discardableResult
    public func performAccess(id: UInt64, action: AccessAction) -> Bool {
        if action == .focus, !hasKeyboardFocus { becomeFirstResponder() }
        return controller.accessAction(id: id, action: action).handled
    }

    /// Layout changed (zoom, pan, rewrap, card): posted once at rest,
    /// never during an animation.
    private func postLayoutChanged() {
        accessPending = false
        UIAccessibility.post(notification: .layoutChanged, argument: nil)
    }
}
#endif
