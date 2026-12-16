// Conversions from native gesture values to the engine's portable samples.
// Each conversion keeps the native precision: a fractional pinch stays
// fractional, and every sample keeps its own focal point and time.

/// One incremental zoom step in view points. Mirrors the FFI `ZoomSample`.
public struct ZoomStep: Equatable, Sendable {
    public var factor: Double
    public var focalX: Double
    public var focalY: Double
    public var time: Double

    public init(factor: Double, focalX: Double, focalY: Double, time: Double) {
        self.factor = factor
        self.focalX = focalX
        self.focalY = focalY
        self.time = time
    }
}

/// Fixed zoom step for keyboard and toolbar buttons, the same ratio as the
/// engine's Z toggle (1.25).
public enum ZoomButton {
    public static let step = 1.25

    public static func zoomIn(centerX: Double, centerY: Double, time: Double) -> ZoomStep {
        ZoomStep(factor: step, focalX: centerX, focalY: centerY, time: time)
    }

    public static func zoomOut(centerX: Double, centerY: Double, time: Double) -> ZoomStep {
        ZoomStep(factor: 1 / step, focalX: centerX, focalY: centerY, time: time)
    }
}

/// AppKit trackpad magnify: `NSEvent.magnification` is the change since the
/// previous event, so the factor is `1 + magnification`.
public enum Magnify {
    public static func step(magnification: Double, x: Double, y: Double, time: Double) -> ZoomStep? {
        let factor = 1 + magnification
        guard factor.isFinite, factor > 0, factor != 1, x.isFinite, y.isFinite else { return nil }
        return ZoomStep(factor: factor, focalX: x, focalY: y, time: time)
    }
}

/// UIKit pinch: `UIPinchGestureRecognizer.scale` is cumulative since the
/// gesture began. Each change becomes the ratio to the previous scale, so the
/// product of the steps equals the gesture's total scale.
public struct PinchTracker: Equatable, Sendable {
    private var last: Double?

    public init() {}

    public mutating func began(scale: Double) {
        last = scale.isFinite && scale > 0 ? scale : 1
    }

    public mutating func changed(scale: Double, x: Double, y: Double, time: Double) -> ZoomStep? {
        guard let previous = last, scale.isFinite, scale > 0, x.isFinite, y.isFinite else { return nil }
        last = scale
        let factor = scale / previous
        guard factor != 1 else { return nil }
        return ZoomStep(factor: factor, focalX: x, focalY: y, time: time)
    }

    public mutating func ended() {
        last = nil
    }
}

/// What a native scroll event becomes (M3). A precise delta (trackpad
/// two-finger scroll, Magic Mouse), including the OS's own momentum samples
/// after the fingers lift, pans at once so the content follows the fingers;
/// a line-based wheel notch scrolls by an eased step of `pointsPerLine`
/// per line. AppKit's deltas move the content, the engine's scroll moves
/// the view, hence the sign change.
public enum ScrollInput: Equatable, Sendable {
    case pan(dx: Double, dy: Double)
    case scroll(dx: Double, dy: Double)

    public static let pointsPerLine = 40.0

    public static func from(dx: Double, dy: Double, precise: Bool) -> ScrollInput? {
        guard dx.isFinite, dy.isFinite, dx != 0 || dy != 0 else { return nil }
        if precise { return .pan(dx: dx, dy: dy) }
        return .scroll(dx: -dx * pointsPerLine, dy: -dy * pointsPerLine)
    }
}

/// Arrow keys to the engine's key names (the demo scrolls by them).
public enum ArrowKey {
    public static let up = "ArrowUp"
    public static let down = "ArrowDown"
    public static let left = "ArrowLeft"
    public static let right = "ArrowRight"
}

/// Scroll-wheel and trackpad scroll deltas to a pan in view points. Precise
/// (trackpad) deltas are already points; line-based wheels are scaled.
public enum ScrollPan {
    public static let pointsPerLine = 12.0

    public static func delta(dx: Double, dy: Double, precise: Bool) -> (dx: Double, dy: Double)? {
        guard dx.isFinite, dy.isFinite, dx != 0 || dy != 0 else { return nil }
        let k = precise ? 1 : pointsPerLine
        return (dx * k, dy * k)
    }
}

/// Apple Pencil force to engine pressure in 0...1. A touch with no force
/// reading (maximumPossibleForce 0) is treated as full pressure so the
/// stroke is still visible.
public enum PencilPressure {
    public static func pressure(force: Double, maximumPossibleForce: Double) -> Double {
        guard maximumPossibleForce > 0, force.isFinite else { return 1 }
        return min(max(force / maximumPossibleForce, 0), 1)
    }
}
