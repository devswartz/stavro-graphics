// Stavro Graphics M0 for macOS: an AppKit application (M11). Each window
// hosts a ChartNSView on its own engine, with an NSToolbar and a main menu
// built from the demo's command catalog (AppDelegate.swift,
// ChartWindowController.swift).
//
// Headless use (no window, for CI):
//   "Stavro Graphics M0.app/Contents/MacOS/Stavro Graphics M0" --export-pdf <path>
// writes the print sheet through the same engine and prints its summary JSON
// (the placements the poppler validator checks); exit 1 on failure.
//   ... --replay-check
// replays the bundled ink recordings through the engine (the same check every
// target runs) and prints one line per fixture; exit 1 on any difference.
//   ... --motion-check
// runs the M2 animation checks headless and prints the JSON report; exit 1
// on any failure.
//   ... --viewport-check
// runs the M3 viewport checks headless and prints the JSON report; exit 1
// on any failure.
//   ... --paths-check / --images-check / --nested-check / --curl-check
// run the M4 path, M5 image/offscreen, M6 nested-view and M7 page curl
// checks headless and print the JSON report; exit 1 on any failure.
//   ... --text-check [dir]
// runs the M8 rich text checks headless and prints the JSON report; with a
// directory, also writes text-check.json and m8-geometry.json there (the
// paragraph geometry every target compares exactly); exit 1 on any failure.
//   ... --print-check [dir]
// runs the M9 print checks headless (the annotated page to PDF and PNG on
// Letter and A4, reopened and measured; the Cmd+P preview flow) and prints
// the JSON report; with a directory, also writes the PDFs, PNGs, recorded
// draw ops and print-check.json there; exit 1 on any failure.
//   ... --perf-check [dir]
// runs the M10 performance suite in a window (the 100-page document, every
// frame presented on the window's layer), judges it against the macOS app
// budget and prints the JSON report; with a directory, also writes
// m10-perf-macos-app.json there; exit 1 on a miss.
//   ... --integration-check [dir]
// runs the M11 application check in real windows (IntegrationCheck.swift):
// menus and toolbar during a stroke, first-responder key routing,
// accessibility, display change and resize, 55 window open/close cycles
// with live counts and memory, frame time, latency and idle; prints the
// JSON report and with a directory writes m11-integration-macos-app.json
// there; exit 1 on a miss.
//   ... --device-check [dir]
// measures this Mac for docs/DEVICE-RESULTS.md: runs --perf-check and
// --integration-check in turn and prints both reports with the machine's
// identity (GPU, CPU, OS; no user or host name) as one JSON, also written to
// device-check-macos.json in the directory (default stavro-device-check);
// exit 1 on a miss.
//
// In the window, Cmd+P opens the in-app print preview (zoom + - 0, A toggles
// Letter/A4, Escape closes); File > Print... (Option-Cmd-P) hands the page
// PDF to the native print panel at actual size, and File > Export Page...
// saves the PDF with a 300 dpi PNG beside it.

import AppKit
import StavroGraphicsKit

let args = CommandLine.arguments
if let i = args.firstIndex(of: "--export-pdf") {
    guard i + 1 < args.count else {
        FileHandle.standardError.write(Data("usage: --export-pdf <path>\n".utf8))
        exit(2)
    }
    do {
        let engine = try ChartEngine(page: .macWindow, viewWidth: 800, viewHeight: 600, deviceScale: 1)
        let pdf = try engine.exportPdf(path: args[i + 1])
        print(pdf.summaryJson)
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("export failed: \(error)\n".utf8))
        exit(1)
    }
}

if args.contains("--replay-check") {
    do {
        for line in try ReplayCheck.run() { print(line) }
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("replay check failed: \(error)\n".utf8))
        exit(1)
    }
}

if args.contains("--paths-check") {
    do {
        print(try PathsCheck.run())
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("paths check failed: \(error)\n".utf8))
        exit(1)
    }
}

if args.contains("--images-check") {
    do {
        print(try ImagesCheck.run())
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("images check failed: \(error)\n".utf8))
        exit(1)
    }
}

if args.contains("--nested-check") {
    do {
        print(try NestedCheck.run())
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("nested check failed: \(error)\n".utf8))
        exit(1)
    }
}

if args.contains("--curl-check") {
    do {
        print(try CurlCheck.run())
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("curl check failed: \(error)\n".utf8))
        exit(1)
    }
}

if let i = args.firstIndex(of: "--text-check") {
    do {
        let report = try TextCheck.run()
        if i + 1 < args.count {
            let dir = URL(fileURLWithPath: args[i + 1], isDirectory: true)
            try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
            try Data((report + "\n").utf8).write(to: dir.appendingPathComponent("text-check.json"))
            try Data(TextCheck.geometry().utf8).write(to: dir.appendingPathComponent("m8-geometry.json"))
        }
        print(report)
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("text check failed: \(error)\n".utf8))
        exit(1)
    }
}

if let i = args.firstIndex(of: "--print-check") {
    do {
        let dir = i + 1 < args.count && !args[i + 1].hasPrefix("--") ? args[i + 1] : nil
        print(try PrintCheck.run(dir: dir))
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("print check failed: \(error)\n".utf8))
        exit(1)
    }
}

if args.contains("--viewport-check") {
    do {
        print(try ViewportCheck.run())
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("viewport check failed: \(error)\n".utf8))
        exit(1)
    }
}

if args.contains("--motion-check") {
    do {
        print(try MotionCheck.run())
        exit(0)
    } catch {
        FileHandle.standardError.write(Data("motion check failed: \(error)\n".utf8))
        exit(1)
    }
}

if let i = args.firstIndex(of: "--device-check") {
    let dir = i + 1 < args.count && !args[i + 1].hasPrefix("--") ? args[i + 1] : "stavro-device-check"
    exit(DeviceCheckCommand.run(dir: dir))
}

if let i = args.firstIndex(of: "--perf-check") {
    let dir = i + 1 < args.count && !args[i + 1].hasPrefix("--") ? args[i + 1] : nil
    let app = NSApplication.shared
    app.setActivationPolicy(.regular)
    let window = NSWindow(
        contentRect: NSRect(x: 0, y: 0, width: 1024, height: 768),
        styleMask: [.titled, .closable, .resizable],
        backing: .buffered, defer: false
    )
    window.title = "Stavro Graphics M0 (M10 perf check)"
    let view = NSView(frame: NSRect(x: 0, y: 0, width: 1024, height: 768))
    view.wantsLayer = true
    view.layerContentsRedrawPolicy = .never
    window.contentView = view
    window.center()
    window.makeKeyAndOrderFront(nil)
    app.activate(ignoringOtherApps: true)
    guard let layer = view.layer else {
        FileHandle.standardError.write(Data("perf check failed: the view has no layer\n".utf8))
        exit(1)
    }
    let presenter = LayerPerfPresenter(layer: layer) { size in
        window.setContentSize(size)
    }
    do {
        let report = try PerfCheck.run(dir: dir, scale: window.backingScaleFactor, presenter: presenter)
        print(report)
        if PerfCheck.passed(report) { exit(0) }
        FileHandle.standardError.write(Data("perf check: a budget or check failed (\(presenter.frames) frames presented)\n".utf8))
        exit(1)
    } catch {
        FileHandle.standardError.write(Data("perf check failed: \(error)\n".utf8))
        exit(1)
    }
}

// Every drag event at the device rate, so fast ink curves keep their samples.
NSEvent.isMouseCoalescingEnabled = false

let app = NSApplication.shared
let delegate = MainActor.assumeIsolated { AppDelegate() }

if let i = args.firstIndex(of: "--integration-check") {
    let dir = i + 1 < args.count && !args[i + 1].hasPrefix("--") ? args[i + 1] : nil
    let ok = MainActor.assumeIsolated { () -> Bool in
        delegate.opensInitialWindow = false
        delegate.terminatesAfterLastWindow = false
        app.delegate = delegate
        app.setActivationPolicy(.regular)
        app.finishLaunching()
        app.activate(ignoringOtherApps: true)
        return AppIntegrationCheck(app: delegate).run(dir: dir)
    }
    exit(ok ? 0 : 1)
}

app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
