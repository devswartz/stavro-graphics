#if os(iOS)
import QuartzCore
import UIKit

/// UIKit host: a UIView that shows the engine's software-rendered frame as
/// its layer contents and forwards native input as portable samples.
///
/// - Finger tap selects a word; a hardware-keyboard Z toggles zoom.
/// - UIPinchGestureRecognizer sends one fractional sample per change, with
///   its own focal point and time (product of the steps = gesture scale).
/// - One- or two-finger pan (and trackpad scroll) pans.
/// - Apple Pencil draws ink: force / maximumPossibleForce is the pressure.
///   Coalesced touches are sent as one ordered batch per event; predicted
///   touches stay in Swift (not sent; predicted samples are M1 stylus and ink).
/// - A CADisplayLink exists only while the engine wants frames.
@MainActor
public final class ChartUIView: UIView, UIGestureRecognizerDelegate {
    public let controller: ChartController
    private var link: CADisplayLink?
    private var pinch = PinchTracker()
    private let errorLabel = UILabel()
    private lazy var accessibility = ChartAccessibility(view: self)

    public init(controller: ChartController) {
        self.controller = controller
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

        controller.onNeedsDisplay = { [weak self] in self?.layer.setNeedsDisplay() }
        controller.onFramesNeeded = { [weak self] on in self?.setFramesRunning(on) }
        controller.onError = { [weak self] message in
            self?.errorLabel.text = message
            self?.errorLabel.isHidden = message == nil
        }
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    public override var canBecomeFirstResponder: Bool { true }

    // UIView is its layer's delegate; supplying contents here replaces draw(_:).
    public override func display(_ layer: CALayer) {
        layer.contentsScale = displayScale
        layer.contents = controller.currentImage()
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
        let t = g.translation(in: self)
        g.setTranslation(.zero, in: self)
        if t != .zero { controller.pan(dx: t.x, dy: t.y, time: ChartController.now()) }
    }

    // MARK: Apple Pencil

    private func samples(_ touches: Set<UITouch>, _ event: UIEvent?, _ phase: StylusPhase) -> [StylusSample] {
        var out: [StylusSample] = []
        for touch in touches where touch.type == .pencil {
            let batch = phase == .moved ? (event?.coalescedTouches(for: touch) ?? [touch]) : [touch]
            for t in batch {
                let p = t.preciseLocation(in: self)
                let pressure = PencilPressure.pressure(
                    force: Double(t.force), maximumPossibleForce: Double(t.maximumPossibleForce)
                )
                out.append(StylusSample(x: p.x, y: p.y, pressure: pressure, phase: phase, time: t.timestamp))
            }
        }
        return out
    }

    public override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        controller.stylus(samples(touches, event, .began))
        super.touchesBegan(touches, with: event)
    }

    public override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        controller.stylus(samples(touches, event, .moved))
        super.touchesMoved(touches, with: event)
    }

    public override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        controller.stylus(samples(touches, event, .ended))
        super.touchesEnded(touches, with: event)
    }

    public override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        controller.stylus(samples(touches, event, .cancelled))
        super.touchesCancelled(touches, with: event)
    }

    // MARK: Hardware keyboard

    public override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
        var handled = false
        for press in presses {
            guard let key = press.key, key.modifierFlags.intersection([.command, .control, .alternate]).isEmpty,
                  key.charactersIgnoringModifiers.lowercased() == "z" else { continue }
            controller.key("z", time: press.timestamp)
            handled = true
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
        }
    }

    public var isAnimating: Bool { link != nil }

    @objc private func step(_ link: CADisplayLink) {
        controller.tick(time: link.timestamp)
    }

    // MARK: Accessibility (stub, see apple/ACCESSIBILITY.md)

    public override var isAccessibilityElement: Bool {
        get { false }
        set {}
    }

    public override var accessibilityElements: [Any]? {
        get { accessibility.iosElements() }
        set {}
    }
}
#endif
