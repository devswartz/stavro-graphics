// Where a window's create time went (report only, docs/M11-BUDGETS.md).
//
// Internal on purpose, so not part of the Kit's API: the macOS app compiles
// this same file into its own target (apple/project.yml).

import Foundation
import QuartzCore

/// A lap timer beside a judged create time: each step runs from the mark
/// before it, so steps cannot overlap. A mark reads the clock the judged
/// time is taken with and stores a name; the judged time is measured without
/// it, and what no step covers is reported as `other_ms`.
struct CreateSteps {
    private var last: Double?
    private var laps: [(name: String, seconds: Double)] = []

    init() { laps.reserveCapacity(16) }

    /// The create began at `t`, the judged time's own start.
    mutating func start(at t: Double) {
        laps.removeAll(keepingCapacity: true)
        last = t
    }

    /// The step `name` ends now. Nothing before `start`.
    mutating func mark(_ name: String, at t: Double = CACurrentMediaTime()) {
        guard let from = last else { return }
        laps.append((name, t - from))
        last = t
    }

    /// The steps of a create judged at `totalMs`, in hundredths of a
    /// millisecond like the judged value: `total_ms`, `steps` in the order
    /// they ran, and `other_ms`, which is negative if steps overlap.
    func report(totalMs: Double) -> [String: Any] {
        guard totalMs.isFinite else { return [:] }
        let total = Int((totalMs * 100).rounded())
        let parts = laps.map { ($0.name, Int(($0.seconds * 100_000).rounded(.down))) }
        let named = parts.reduce(0) { $0 + $1.1 }
        return [
            "total_ms": Double(total) / 100,
            "steps": parts.map { ["step": $0.0, "ms": Double($0.1) / 100] as [String: Any] },
            "other_ms": Double(total - named) / 100,
        ]
    }

    /// Whether a report accounts for exactly the judged time: at least one
    /// step, nothing negative, and steps plus other are the total.
    static func addsUp(_ report: [String: Any], judgedMs: Double) -> Bool {
        func units(_ v: Any?) -> Int? { (v as? Double).map { Int(($0 * 100).rounded()) } }
        guard judgedMs.isFinite, let steps = report["steps"] as? [[String: Any]], !steps.isEmpty,
              let total = units(report["total_ms"]), let other = units(report["other_ms"])
        else { return false }
        let parts = steps.compactMap { units($0["ms"]) } + [other]
        return parts.count == steps.count + 1 && parts.allSatisfy { $0 >= 0 }
            && parts.reduce(0, +) == total && total == Int((judgedMs * 100).rounded())
    }

    /// The breakdowns of the cold create and of the warm cycles that are the
    /// median, the 95th percentile and the slowest (each is one real cycle).
    static func summary(
        cold: (ms: Double, steps: CreateSteps)?, warm: [(ms: Double, steps: CreateSteps)],
        median: Double, p95: Double
    ) -> [String: Any] {
        func of(_ ms: Double?) -> [String: Any] {
            warm.first { $0.ms == ms }.map { $0.steps.report(totalMs: $0.ms) } ?? [:]
        }
        return [
            "cold": cold.map { $0.steps.report(totalMs: $0.ms) } ?? [:],
            "warm_median_cycle": of(median),
            "warm_p95_cycle": of(p95),
            "warm_slowest_cycle": of(warm.map { $0.ms }.max()),
        ]
    }
}
