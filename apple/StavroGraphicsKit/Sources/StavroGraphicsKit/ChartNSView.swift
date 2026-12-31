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
/// - Text goes through AppKit's text system while a text block is being
///   edited (`NSTextInputClient`, see `ChartTextInput.swift`): input
///   methods, dead keys, press-and-hold accents and dictation.
/// - M11: keys reach the chart only while it is first responder (gaining
///   and losing it is the area's focus; losing it cancels open strokes).
///   Catalog commands from menus and toolbars arrive as
///   `runCatalogCommand(_:)` through the responder chain and are validated
///   (enabled, checked) from the area's control state. The area claims a
///   key before the menus only when it takes it (the focused text card's
///   Cmd+Z, Cmd+Shift+Z, Cmd+A, and its typing), and its plain-key catalog
///   shortcuts while it is first responder. Tab is never taken, so it moves
///   along the window's key-view loop.
/// - M11 accessibility: the view is the document root of the engine's
///   tree; its nodes are NSAccessibilityElements kept by id (see
///   `ChartAccessibility`). Layout, focus, value and selection
///   notifications are posted once the chart is at rest, never during a
///   fade or zoom animation.
/// - Memory pressure (warning or critical) drops the engine's caches and
///   redraws; the document and view state stay.
@MainActor
public final class ChartNSView: NSView, NSMenuItemValidation {
    public let controller: ChartController
    private var link: CADisplayLink?
    private let errorLabel = NSTextField(wrappingLabelWithString: "")
    private lazy var accessibility = ChartAccessibility(controller: controller)
    private let accessElements = ChartAccessibility.MacElements()
    private var accessChildren: [Any] = []
    private var accessPending = false
    private var accessScheduled = false
    private var postedTree: AccessTree?
    private var penEraser = false
    private var pointerDown = false
    private var resignObserver: NSObjectProtocol?
    private let memoryPressure = DispatchSource.makeMemoryPressureSource(
        eventMask: [.warning, .critical], queue: .main
    )

    /// What the text system said about the key event it is handling.
    struct TextEvent {
        /// Nil outside a key event (the character palette, dictation).
        var time: Double?
        var isRepeat = false
        /// It sent text.
        var received = false
        /// It sent an editing command, which the shared key mapping runs.
        var command = false
    }

    var textEvent = TextEvent()
    /// The input method has an open composition here.
    private var composing = false
    /// The input method itself is making the change.
    private var inInputMethod = false

    /// Accessibility notifications posted, by name (for the integration check).
    public private(set) var accessibilityNotifications: [String: Int] = [:]
    /// Notifications posted while a display link was running (must stay 0).
    public private(set) var accessibilityNotificationsWhileAnimating = 0
    /// Display-link callbacks and frames shown (for the idle and latency checks).
    public private(set) var ticks = 0
    public private(set) var framesShown = 0
    /// When the last display-link callback began (CACurrentMediaTime), for
    /// the frame-time measurement: tick start to the frame set on the layer.
    public private(set) var lastTickStart: Double = 0
    /// Called after each frame is set on the layer.
    public var onFrameShown: () -> Void = {}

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

        controller.onNeedsDisplay = { [weak self] in
            guard let self else { return }
            needsDisplay = true
            accessibilityChanged()
        }
        controller.onInput = { [weak self] in self?.syncInputMethod() }
        controller.onFramesNeeded = { [weak self] on in self?.setFramesRunning(on) }
        controller.onError = { [weak self] message in
            self?.errorLabel.stringValue = message ?? ""
            self?.errorLabel.isHidden = message == nil
        }
        memoryPressure.setEventHandler { [weak self] in
            MainActor.assumeIsolated { self?.memoryPressureReceived() }
        }
        memoryPressure.activate()
        KitLive.views.add(1)
    }

    deinit {
        memoryPressure.cancel()
        KitLive.views.add(-1)
    }

    /// The memory-pressure source's handler.
    func memoryPressureReceived() {
        controller.purge()
    }

    /// The window is closing: stop the display link (which retains the
    /// view), drop the observers and the controller's callbacks, so the
    /// view, the controller and its engine are released with the window.
    public func shutdown() {
        link?.invalidate()
        link = nil
        if let resignObserver { NotificationCenter.default.removeObserver(resignObserver) }
        resignObserver = nil
        memoryPressure.cancel()
        controller.detach()
        controller.onNeedsDisplay = {}
        controller.onInput = {}
        controller.onFramesNeeded = { _ in }
        controller.onError = { _ in }
        onFrameShown = {}
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    public override var isFlipped: Bool { true }
    public override var acceptsFirstResponder: Bool { true }
    public override var wantsUpdateLayer: Bool { true }

    public override func updateLayer() {
        guard let layer else { return }
        layer.contentsScale = backingScale
        let image = controller.currentImage()
        layer.contents = image
        if image != nil { controller.didPresent() }
        framesShown += 1
        onFrameShown()
    }

    private var backingScale: Double {
        Double(window?.backingScaleFactor ?? layer?.contentsScale ?? 2)
    }

    // MARK: Geometry

    public override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        controller.resize(newSize, scale: backingScale)
    }

    /// Moving to a display with another backing scale (or the scale
    /// changing under the window) re-renders at the new pixel density; the
    /// zoom, the page width and the ink are kept.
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
        pointerDown = true
        controller.pointer([sample(event, .down)])
    }

    public override func mouseDragged(with event: NSEvent) {
        controller.pointer([sample(event, .move)])
    }

    public override func mouseUp(with event: NSEvent) {
        pointerDown = false
        controller.pointer([sample(event, .up)])
        accessibilityChanged()
    }

    // MARK: Focus (M11)

    public override func becomeFirstResponder() -> Bool {
        let ok = super.becomeFirstResponder()
        if ok { controller.focus(true) }
        return ok
    }

    public override func resignFirstResponder() -> Bool {
        let ok = super.resignFirstResponder()
        if ok {
            pointerDown = false
            controller.focus(false)
        }
        return ok
    }

    /// True while this view is its window's first responder.
    public var hasKeyboardFocus: Bool { window?.firstResponder === self }

    // MARK: Catalog commands (M11)

    /// A menu item or toolbar control whose `representedObject` (or, for
    /// a sender that is a string, the sender itself) is a catalog id.
    @objc public func runCatalogCommand(_ sender: Any?) {
        guard let id = Self.commandId(sender) else { return }
        controller.command(id)
    }

    /// Enabled and checked from the area's control state; items that are
    /// not catalog commands fall through to AppKit.
    public func validateMenuItem(_ item: NSMenuItem) -> Bool {
        guard item.action == #selector(runCatalogCommand(_:)) else { return true }
        guard let id = item.representedObject as? String, let c = controller.controls(),
              let state = c.command(id) else { return false }
        item.state = state.checked ? .on : .off
        return state.enabled
    }

    static func commandId(_ sender: Any?) -> String? {
        if let item = sender as? NSMenuItem { return item.representedObject as? String }
        if let s = sender as? String { return s }
        if let c = sender as? NSControl { return c.identifier?.rawValue }
        return nil
    }

    public override func tabletProximity(with event: NSEvent) {
        penEraser = event.isEnteringProximity && event.pointingDeviceType == .eraser
    }

    /// AppKit offers every key here (to the whole view hierarchy) before
    /// the main menu sees it. The chart claims a key only while it is first
    /// responder, and then only (1) what the focused text card takes
    /// (Cmd+Z / Cmd+Shift+Z / Cmd+A and typing, M8), (2) every key while the
    /// print preview is open (M9), and (3) its plain-key catalog shortcuts,
    /// so a menu item showing one does not take it from the chart. Cmd keys
    /// otherwise go to the menus, which run the same catalog commands.
    public override func performKeyEquivalent(with event: NSEvent) -> Bool {
        guard hasKeyboardFocus, event.type == .keyDown else { return super.performKeyEquivalent(with: event) }
        let flags = event.modifierFlags
        let chars = event.charactersIgnoringModifiers?.lowercased() ?? ""
        if flags.contains(.control) || event.specialKey == .tab || event.specialKey == .backTab {
            return super.performKeyEquivalent(with: event)
        }
        if controller.textFocused {
            let name = Self.keyName(event) ?? chars
            let command = flags.contains(.command)
            if composing && !command || controller.takesShortcut(
                name, shift: flags.contains(.shift), alt: flags.contains(.option), command: command
            ) {
                // Plain keys go to the text system first.
                if !command {
                    keyDown(with: event)
                    return true
                }
                if let press = textPress(event) { controller.textKey(press, time: event.timestamp) }
                return true
            }
            return super.performKeyEquivalent(with: event)
        }
        if controller.previewOpen {
            // M9: the open preview is modal and owns its plain keys (the
            // area's takes_shortcut says which); Cmd keys stay the menus'.
            let name = Self.keyName(event) ?? chars
            let shift = flags.contains(.shift), alt = flags.contains(.option), command = flags.contains(.command)
            guard controller.takesShortcut(name, shift: shift, alt: alt, command: command) else {
                return super.performKeyEquivalent(with: event)
            }
            controller.areaKey(name, shift: shift, alt: alt, command: command, time: event.timestamp)
            return true
        }
        if !flags.contains(.command), !flags.contains(.option),
           Catalog.command(key: chars, shift: flags.contains(.shift), alt: false, command: false) != nil {
            keyDown(with: event)
            return true
        }
        return super.performKeyEquivalent(with: event)
    }

    /// The portable name of a special key, if it has one.
    static func keyName(_ event: NSEvent) -> String? {
        switch event.specialKey {
        case .leftArrow?: "ArrowLeft"
        case .rightArrow?: "ArrowRight"
        case .upArrow?: "ArrowUp"
        case .downArrow?: "ArrowDown"
        case .home?: "Home"
        case .end?: "End"
        case .delete?, .backspace?: "Backspace"
        case .deleteForward?: "Delete"
        case .carriageReturn?, .enter?, .newline?: "Enter"
        case .tab?, .backTab?: "Tab"
        case nil where event.keyCode == 53: "Escape"
        case _?: "Unknown"
        case nil: nil
        }
    }

    /// The text card's view of a key event (see `TextKey`).
    private func textPress(_ event: NSEvent) -> TextKey.Press? {
        let name = Self.keyName(event)
        let flags = event.modifierFlags
        return TextKey.press(
            name: name, characters: event.characters ?? "",
            unmodified: event.charactersIgnoringModifiers ?? "",
            shift: flags.contains(.shift), alt: flags.contains(.option), command: flags.contains(.command),
            control: flags.contains(.control), isRepeat: event.isARepeat
        )
    }

    /// Offer a key to the text system, then to the text card. An input
    /// method that takes the key says nothing; one that ends its composition
    /// with it may send both text and the command.
    private func textKeyDown(_ event: NSEvent) {
        textEvent = TextEvent(time: event.timestamp, isRepeat: event.isARepeat)
        let taken = inputContext?.handleEvent(event) ?? false
        let done = textEvent
        textEvent = TextEvent()
        if done.command || !taken && !done.received, controller.textFocused, let press = textPress(event) {
            controller.textKey(press, time: event.timestamp)
        }
    }

    /// The text system's editing commands: `textKeyDown` runs the key.
    public override func doCommand(by selector: Selector) {
        textEvent.command = true
    }

    func fromInputMethod(_ change: () -> Void) {
        inInputMethod = true
        change()
        inInputMethod = false
    }

    /// After every input: when the chart ended the composition itself (a
    /// click, undo, focus loss), the input method drops its own.
    private func syncInputMethod() {
        let was = composing
        composing = controller.textInput()?.marked != nil
        guard !inInputMethod, was else { return }
        if composing {
            inputContext?.invalidateCharacterCoordinates()
        } else {
            inputContext?.discardMarkedText()
        }
    }

    public override func keyDown(with event: NSEvent) {
        // Tab and Shift+Tab move along the key-view loop.
        if event.specialKey == .tab || event.specialKey == .backTab {
            super.keyDown(with: event)
            return
        }
        // M8: the text card takes every key while it has focus; keys it
        // does not know are swallowed rather than becoming ink shortcuts.
        if controller.textFocused {
            textKeyDown(event)
            return
        }
        let mods = event.modifierFlags.intersection([.command, .control, .option])
        let chars = event.charactersIgnoringModifiers?.lowercased() ?? ""
        // M9: while the print preview is open its plain keys are its own.
        if controller.previewOpen {
            let name = Self.keyName(event) ?? chars
            let shift = event.modifierFlags.contains(.shift)
            if controller.takesShortcut(name, shift: shift, alt: mods.contains(.option), command: mods.contains(.command)) {
                controller.areaKey(
                    name, shift: shift, alt: mods.contains(.option), command: mods.contains(.command), time: event.timestamp
                )
                return
            }
            super.keyDown(with: event)
            return
        }
        let arrow: String? = switch event.specialKey {
        case .upArrow?: ArrowKey.up
        case .downArrow?: ArrowKey.down
        case .leftArrow?: ArrowKey.left
        case .rightArrow?: ArrowKey.right
        default: nil
        }
        let shift = event.modifierFlags.contains(.shift)
        if let arrow, mods.isEmpty {
            // A held arrow repeats: each repeat is one more eased step.
            controller.areaKey(arrow, shift: shift, alt: false, command: false, time: event.timestamp)
        } else if mods.isEmpty, event.keyCode == 53 {
            controller.areaKey("Escape", shift: shift, alt: false, command: false, time: event.timestamp)
        } else if !mods.contains(.control), !mods.contains(.option), !event.isARepeat, chars.count == 1,
                  controller.areaKey(
                      chars, shift: shift, alt: false, command: mods.contains(.command), time: event.timestamp
                  ).handled {
            // The catalog's shortcuts (zoom, cards, pen, edit) and the
            // cards' own keys (the M2 motion tile: M N R X T B O C L), as
            // the area routes them on every host.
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
            accessibilityChanged()
        }
    }

    /// True while a display link exists (for diagnostics and tests).
    public var isAnimating: Bool { link != nil }

    @objc private func step(_ link: CADisplayLink) {
        ticks += 1
        lastTickStart = CACurrentMediaTime()
        controller.tick(time: link.timestamp)
    }

    // MARK: Accessibility (M11, see apple/ACCESSIBILITY.md)

    // The view is the tree's root (the document): AppKit does not promote
    // the custom children of an ignored view.
    public override func isAccessibilityElement() -> Bool { true }

    public override func accessibilityRole() -> NSAccessibility.Role? { .group }

    public override func accessibilityRoleDescription() -> String? { "document" }

    public override func accessibilityLabel() -> String? {
        accessibility.root?.label ?? "Chart"
    }

    public override func accessibilityChildren() -> [Any]? {
        if accessibility.refresh() || accessChildren.isEmpty {
            accessChildren = accessibility.syncMac(self, into: accessElements)
        }
        return accessChildren
    }

    public override var accessibilityFocusedUIElement: Any? {
        _ = accessibilityChildren()
        guard let id = accessibility.tree.focus, let e = accessElements.byId[id] else { return self }
        return e
    }

    public override func accessibilityHitTest(_ point: NSPoint) -> Any? {
        _ = accessibilityChildren()
        // The smallest element under the point (words inside their lines).
        var best: (Any, CGFloat)?
        for (id, e) in accessElements.byId {
            let r = accessibilityScreenFrame(of: id)
            guard r.contains(point) else { continue }
            let area = r.width * r.height
            if best == nil || area < best!.1 { best = (e, area) }
        }
        return best?.0 ?? self
    }

    public override func accessibilityPerformIncrement() -> Bool {
        guard let root = accessibility.root, root.actions.contains(.increment) else { return false }
        return performAccess(id: root.id, action: .increment)
    }

    public override func accessibilityPerformDecrement() -> Bool {
        guard let root = accessibility.root, root.actions.contains(.decrement) else { return false }
        return performAccess(id: root.id, action: .decrement)
    }

    public override func isAccessibilitySelectorAllowed(_ selector: Selector) -> Bool {
        switch selector {
        case #selector(NSView.accessibilityPerformIncrement), #selector(NSView.accessibilityPerformDecrement): true
        default: super.isAccessibilitySelectorAllowed(selector)
        }
    }

    /// The node's frame in screen coordinates (what AppKit expects), from
    /// its bounds in view points: right after zoom, pan, rewrap or a window
    /// move. Zero for an unknown node.
    public func accessibilityScreenFrame(of id: UInt64) -> NSRect {
        guard let n = accessibility.node(id), let window else { return .zero }
        return window.convertToScreen(convert(ChartAccessibility.rect(n.bounds), to: nil))
    }

    /// Whether node `id` has the area's keyboard focus.
    public func accessibilityNodeFocused(_ id: UInt64) -> Bool {
        accessibility.node(id)?.focused ?? false
    }

    /// The kept element for node `id` (the view itself for the root).
    public func accessibilityElement(for id: UInt64) -> Any? {
        _ = accessibilityChildren()
        if accessibility.root?.id == id { return self }
        return accessElements.byId[id]
    }

    /// The current tree (re-read after a change).
    public var accessTree: AccessTree {
        accessibility.refresh()
        return accessibility.tree
    }

    /// Run an accessibility action from an element.
    @discardableResult
    public func performAccess(id: UInt64, action: AccessAction) -> Bool {
        if action == .focus, !hasKeyboardFocus { window?.makeFirstResponder(self) }
        return controller.accessAction(id: id, action: action).handled
    }

    /// The engine may have changed: re-read the tree lazily, and post the
    /// notifications once the chart is at rest (never during an animation,
    /// never in the middle of a stroke), coalesced to one per run-loop turn.
    private func accessibilityChanged() {
        accessibility.invalidate()
        accessPending = true
        guard !accessScheduled else { return }
        accessScheduled = true
        RunLoop.main.perform(inModes: [.common]) { [weak self] in
            MainActor.assumeIsolated { self?.flushAccessibility() }
        }
    }

    /// Post what changed since the last post. Called when idle; also by the
    /// integration check.
    public func flushAccessibility() {
        accessScheduled = false
        guard accessPending, !pointerDown else { return }
        if isAnimating {
            // Posted when the animation stops (setFramesRunning(false)).
            return
        }
        accessPending = false
        accessibility.refresh()
        let tree = accessibility.tree
        guard tree != postedTree else { return }
        let before = postedTree
        postedTree = tree
        accessChildren = accessibility.syncMac(self, into: accessElements)
        post(self, .layoutChanged)
        if before?.focus != tree.focus {
            post(tree.focus.flatMap { accessElements.byId[$0] } ?? self, .focusedUIElementChanged)
        }
        let old = Dictionary((before?.nodes ?? []).map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        for n in tree.nodes where n.role == .textInput {
            guard let e = accessElements.byId[n.id], let o = old[n.id] else { continue }
            if o.value != n.value { post(e, .valueChanged) }
            if o.selectionStart != n.selectionStart || o.selectionLength != n.selectionLength {
                post(e, .selectedTextChanged)
            }
        }
    }

    private func post(_ element: Any, _ name: NSAccessibility.Notification) {
        if isAnimating { accessibilityNotificationsWhileAnimating += 1 }
        accessibilityNotifications[name.rawValue, default: 0] += 1
        NSAccessibility.post(element: element, notification: name)
    }
}
#endif
