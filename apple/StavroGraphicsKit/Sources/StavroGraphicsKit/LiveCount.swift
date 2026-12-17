// M11: live instance counts of the Kit's host objects, beside the engine's
// own (`liveCounts()`). Closing a window must release its view and its
// controller (and so the engine); the integration check reads both.

import Foundation

/// A thread-safe instance count (deinit runs off the main actor's
/// isolation, so this is a lock, not an actor-isolated property).
public final class LiveCount: @unchecked Sendable {
    private let lock = NSLock()
    private var count = 0

    public init() {}

    public var value: Int {
        lock.lock()
        defer { lock.unlock() }
        return count
    }

    func add(_ delta: Int) {
        lock.lock()
        count += delta
        lock.unlock()
    }
}

public enum KitLive {
    /// Live `ChartController`s (each owns one engine).
    public static let controllers = LiveCount()
    /// Live chart views (`ChartNSView` / `ChartUIView`).
    public static let views = LiveCount()
}
