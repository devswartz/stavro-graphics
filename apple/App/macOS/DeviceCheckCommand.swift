// `--device-check [dir]` (docs/DEVICE-RESULTS.md): this Mac's benchmark.
// Runs the app's own `--perf-check` and `--integration-check`, each in a
// fresh process as CI runs them, and joins their reports with what the
// machine is.

import Foundation
import StavroGraphicsKit

enum DeviceCheckCommand {
    /// The exit status: 0 when both suites passed.
    static func run(dir: String) -> Int32 {
        let folder = URL(fileURLWithPath: dir, isDirectory: true)
        var report: [String: Any] = [
            "check": "device-check", "app": "Stavro Graphics M0 (macOS)",
            "version": libraryVersion(), "identity": DeviceIdentity.current(),
        ]
        var pass = true
        do {
            guard let program = Bundle.main.executableURL else { throw CocoaError(.fileNoSuchFile) }
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            for (key, flag, name) in [
                ("m10", "--perf-check", "m10-perf-macos-app.json"),
                ("m11", "--integration-check", "m11-integration-macos-app.json"),
            ] {
                let file = folder.appendingPathComponent(name)
                // An older report must not stand in for a run that failed.
                try? FileManager.default.removeItem(at: file)
                say("\(flag): a window opens, leave it in front")
                let child = Process()
                child.executableURL = program
                child.arguments = [flag, dir]
                child.standardOutput = FileHandle.nullDevice
                try child.run()
                child.waitUntilExit()
                let ok = child.terminationReason == .exit && child.terminationStatus == 0
                let json = (try? Data(contentsOf: file)).flatMap { try? JSONSerialization.jsonObject(with: $0) }
                report[key] = json ?? ["pass": false, "error": "no report (exit \(child.terminationStatus))"]
                say("\(flag): \(ok ? "pass" : "FAIL")")
                pass = pass && ok && json != nil
            }
            report["pass"] = pass
            let data = try JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])
            let out = folder.appendingPathComponent("device-check-macos.json")
            try data.write(to: out)
            print(String(decoding: data, as: UTF8.self))
            say("saved in \(out.path)")
            return pass ? 0 : 1
        } catch {
            say("device check failed: \(error)")
            return 1
        }
    }

    private static func say(_ s: String) { FileHandle.standardError.write(Data((s + "\n").utf8)) }
}
