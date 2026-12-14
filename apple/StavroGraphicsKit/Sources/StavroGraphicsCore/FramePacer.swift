// Host frame policy shared by the AppKit and UIKit hosts. Pure Swift so it
// can be tested without the engine, a window or a display.

/// What the engine said about one input or frame, reduced to the two facts a
/// host acts on. Mirrors the FFI `Reply` without depending on it.
public struct HostReply: Equatable, Sendable {
    public var repaint: Bool
    public var wantsFrame: Bool

    public init(repaint: Bool, wantsFrame: Bool) {
        self.repaint = repaint
        self.wantsFrame = wantsFrame
    }
}

/// Decides when a display link runs. The rule: a link exists only while the
/// engine asks for frames. When it settles the host stops the link and is
/// idle with no timers at all; the next input that wants frames starts it.
public struct FramePacer: Equatable, Sendable {
    public enum Action: Equatable, Sendable {
        case none
        case start
        case stop
    }

    public private(set) var running = false
    /// Display-link callbacks since the last start (for tests and diagnostics).
    public private(set) var ticks = 0
    /// Pending repaint that has not been drawn yet.
    public private(set) var needsDisplay = false

    public init() {}

    /// Apply a reply from input. Returns what to do with the display link.
    public mutating func apply(_ reply: HostReply) -> Action {
        if reply.repaint || reply.wantsFrame { needsDisplay = true }
        if reply.wantsFrame && !running {
            running = true
            ticks = 0
            return .start
        }
        return .none
    }

    /// Apply the reply to a display-link tick. Stops the link once the engine
    /// no longer wants frames; the final repaint is still drawn.
    public mutating func tick(_ reply: HostReply) -> Action {
        guard running else { return .none }
        ticks += 1
        if reply.repaint || reply.wantsFrame { needsDisplay = true }
        if !reply.wantsFrame {
            running = false
            return .stop
        }
        return .none
    }

    /// The host drew the latest frame.
    public mutating func didDisplay() {
        needsDisplay = false
    }

    /// The view left its window: stop any link.
    public mutating func detach() -> Action {
        guard running else { return .none }
        running = false
        return .stop
    }
}
