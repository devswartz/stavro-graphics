// The benchmark for a named device (docs/DEVICE-RESULTS.md): what the
// device is, and on an iPad the whole run. The macOS app's `--device-check`
// (App/macOS/main.swift) runs its own `--perf-check` and
// `--integration-check` and adds the identity from here.

import Foundation
import Metal
#if os(iOS)
import UIKit
#endif

/// What the device is: hardware and OS versions only. No device name, user,
/// serial number or identifier of the installation.
public enum DeviceIdentity {
    public static func current() -> [String: Any] {
        let info = ProcessInfo.processInfo
        let v = info.operatingSystemVersion
        var out: [String: Any] = [
            "os_version": "\(v.majorVersion).\(v.minorVersion).\(v.patchVersion)",
            "logical_cores": info.processorCount,
            "ram_gb": (Double(info.physicalMemory) / 1_073_741_824 * 100).rounded() / 100,
            "gpus": MTLCreateSystemDefaultDevice().map { [$0.name] } ?? [],
        ]
        #if os(iOS)
        out["os"] = "ipados"
        out["model"] = sysctl("hw.machine") ?? NSNull()
        // Apple's GPU name carries the chip's ("Apple M2 GPU").
        out["cpu"] = NSNull()
        #else
        out["os"] = "macos"
        out["model"] = sysctl("hw.model") ?? NSNull()
        out["cpu"] = sysctl("machdep.cpu.brand_string") ?? NSNull()
        #endif
        #if targetEnvironment(simulator)
        out["simulator"] = true
        #endif
        return out
    }

    private static func sysctl(_ name: String) -> String? {
        var size = 0
        guard sysctlbyname(name, nil, &size, nil, 0) == 0, size > 0 else { return nil }
        var bytes = [UInt8](repeating: 0, count: size)
        guard sysctlbyname(name, &bytes, &size, nil, 0) == 0 else { return nil }
        return String(decoding: bytes.prefix { $0 != 0 }, as: UTF8.self)
    }
}

#if os(iOS)
/// The iPad's run: the M10 performance suite, every frame shown on a layer
/// of `host`, then 5 + 50 chart views opened and closed (M11), judged by the
/// macOS app's budgets (docs/M10-BUDGETS.md, docs/M11-BUDGETS.md). It keeps
/// the main thread for a minute or more: leave the app in front.
@MainActor
public enum DeviceCheck {
    /// The JSON report, `"pass": false` when a budget or check missed.
    public static func run(in host: UIView) -> String {
        var report: [String: Any] = ["check": "device-check", "app": "Stavro Graphics M0 (iPad)", "version": libraryVersion()]
        var identity = DeviceIdentity.current()
        let scale = Double(host.traitCollection.displayScale)
        identity["display_scale"] = scale
        identity["view_points"] = [Double(host.bounds.width), Double(host.bounds.height)]
        report["identity"] = identity
        var pass = false
        do {
            let layer = CALayer()
            layer.contentsGravity = .resize
            host.layer.addSublayer(layer)
            defer { layer.removeFromSuperlayer() }
            // Larger frames than the screen are still drawn and shown whole.
            let presenter = LayerPerfPresenter(layer: layer) { size in
                layer.frame = CGRect(origin: .zero, size: size)
            }
            let m10 = try PerfCheck.run(scale: scale, presenter: presenter)
            report["m10"] = object(m10)
            pass = PerfCheck.passed(m10)
        } catch {
            report["error"] = "performance suite: \(error)"
        }
        let m11 = lifecycle(in: host, scale: scale)
        report["m11"] = m11
        report["pass"] = pass && m11["pass"] as? Bool == true
        let data = (try? JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])) ?? Data()
        return String(decoding: data, as: UTF8.self)
    }

    /// One line per check: its name, what was measured, the budget and
    /// whether it passed.
    public static func lines(_ report: String) -> [String] {
        let r = object(report)
        var out: [String] = []
        if let e = r["error"] as? String { out.append("Stopped: \(e)") }
        for part in ["m10", "m11"] {
            for c in (r[part] as? [String: Any])?["checks"] as? [[String: Any]] ?? [] {
                let name = c["check"] as? String ?? "?"
                let ok = c["pass"] as? Bool == true ? "pass" : "FAIL"
                if let m = c["measured"] as? NSNumber, let b = c["budget"] as? NSNumber {
                    out.append("\(name): \(m) of \(b), \(ok)")
                } else {
                    out.append("\(name): \(ok)")
                }
            }
        }
        return out
    }

    private static func object(_ s: String) -> [String: Any] {
        (try? JSONSerialization.jsonObject(with: Data(s.utf8))) as? [String: Any] ?? [:]
    }

    private static func lifecycle(in host: UIView, scale: Double) -> [String: Any] {
        let baseline = liveCounts()
        let views = KitLive.views.value
        var create: [Double] = []
        // The same creates by step (report only).
        var timed: [(ms: Double, steps: CreateSteps)] = []
        var dispose: [Double] = []
        var samples: [String] = []
        // Report only: the last view's draw time and work counters.
        var drawing: [String: Any] = [:]
        for cycle in 0 ..< 55 {
            var steps = CreateSteps()
            let start = ChartController.now()
            steps.start(at: start)
            var shown = false
            autoreleasepool {
                guard let controller = try? ChartController(page: .ipadPortrait, size: host.bounds.size, scale: scale) else { return }
                steps.mark("engine")
                let view = ChartUIView(controller: controller)
                steps.mark("chart_view")
                view.frame = host.bounds
                host.addSubview(view)
                view.layoutIfNeeded()
                steps.mark("add_and_layout")
                view.layer.displayIfNeeded()
                steps.mark("draw_first_frame")
                CATransaction.flush()
                steps.mark("commit_first_frame")
                shown = view.layer.contents != nil
                drawing = object(controller.workSummary())
                create.append(shown ? (ChartController.now() - start) * 1000 : .infinity)
                if shown, let ms = create.last { timed.append((ms, steps)) }
                turn()
            }
            let close = ChartController.now()
            autoreleasepool {
                for v in host.subviews where v is ChartUIView { v.removeFromSuperview() }
            }
            while liveCounts() != baseline || KitLive.views.value != views, ChartController.now() - close < 2 { turn() }
            let back = liveCounts() == baseline && KitLive.views.value == views
            dispose.append(back ? (ChartController.now() - close) * 1000 : .infinity)
            if cycle == 4 || cycle == 54 { samples.append(memorySample()) }
            if !shown { break }
        }
        let growth = object(memoryGrowthCheck(samples: samples))
        let warm = Array(create.dropFirst(5))
        let gone = Array(dispose.dropFirst(5))
        let checks: [[String: Any]] = [
            check("create_cold", create.first ?? .infinity, 600),
            check("create_warm_median", percentile(warm, 0.5), 200),
            check("create_warm_p95", percentile(warm, 0.95), 300),
            check("dispose_median", percentile(gone, 0.5), 20),
            check("dispose_p95", percentile(gone, 0.95), 50),
            ["check": "memory_growth", "measured": growth["growth_mb"] ?? NSNull(), "budget": 8, "pass": growth["pass"] as? Bool == true],
        ]
        // A cycle without a frame ends the loop, so these are the same cycles.
        let breakdown = CreateSteps.summary(
            cold: timed.first, warm: Array(timed.dropFirst(5)),
            median: percentile(warm, 0.5), p95: percentile(warm, 0.95)
        )
        return ["cycles": warm.count, "checks": checks, "create_breakdown": breakdown, "drawing": drawing, "pass": warm.count == 50 && checks.allSatisfy { $0["pass"] as? Bool == true }]
    }

    /// Let the main run loop deliver what the views posted.
    private static func turn() {
        autoreleasepool { _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.001)) }
    }

    private static func check(_ name: String, _ ms: Double, _ budget: Double) -> [String: Any] {
        ["check": name, "measured": ms.isFinite ? (ms * 100).rounded() / 100 : NSNull(), "budget": budget, "pass": ms <= budget]
    }

    private static func percentile(_ values: [Double], _ q: Double) -> Double {
        let v = values.sorted()
        guard !v.isEmpty else { return .infinity }
        return v[max(1, Int((q * Double(v.count)).rounded(.up))) - 1]
    }
}
#endif
