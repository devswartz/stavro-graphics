// Stavro Graphics M0 for macOS: an AppKit window hosting ChartNSView, with a
// native NSToolbar for zoom and PDF export.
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
//
// In the window, Cmd+P opens the in-app print preview (zoom + - 0, A toggles
// Letter/A4, Escape closes); the toolbar's Print... button hands the page PDF
// to the native print panel at actual size, and Export Page... saves the
// PDF with a 300 dpi PNG beside it.

import AppKit
import PDFKit
import StavroGraphicsKit
import UniformTypeIdentifiers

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

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSToolbarDelegate {
    private var window: NSWindow!
    private var chart: ChartNSView?

    private enum Item {
        static let zoomOut = NSToolbarItem.Identifier("zoomOut")
        static let zoomToggle = NSToolbarItem.Identifier("zoomToggle")
        static let zoomIn = NSToolbarItem.Identifier("zoomIn")
        static let export = NSToolbarItem.Identifier("export")
        static let print = NSToolbarItem.Identifier("printPage")
        static let exportPage = NSToolbarItem.Identifier("exportPage")
        static let tool = NSToolbarItem.Identifier("inkTool")
        static let color = NSToolbarItem.Identifier("inkColor")
        static let width = NSToolbarItem.Identifier("inkWidth")
        static let smoothing = NSToolbarItem.Identifier("inkSmoothing")
        static let undo = NSToolbarItem.Identifier("undo")
        static let redo = NSToolbarItem.Identifier("redo")
        static let clear = NSToolbarItem.Identifier("clearInk")
    }

    private static let tools: [(InkTool, String, String)] = [
        (.select, "Select (V)", "cursorarrow"),
        (.pen, "Pen (P)", "pencil.tip"),
        (.highlighter, "Highlighter (H)", "highlighter"),
        (.eraser, "Eraser (E)", "eraser"),
    ]
    private let palette = penPalette()
    private let widths = penWidths()
    private var toolControl: NSSegmentedControl?
    private var colorControl: NSSegmentedControl?
    private var widthControl: NSSegmentedControl?
    private var smoothingButton: NSButton?
    private var undoItem: NSToolbarItem?
    private var redoItem: NSToolbarItem?

    func applicationDidFinishLaunching(_ notification: Notification) {
        window = NSWindow(
            contentRect: NSRect(x: 0, y: 0, width: 900, height: 700),
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered, defer: false
        )
        window.title = "Stavro Graphics M0"
        do {
            let controller = try ChartController(page: .macWindow, size: CGSize(width: 900, height: 700), scale: 2)
            let view = ChartNSView(controller: controller)
            chart = view
            window.contentView = view
            controller.onInkChanged = { [weak self] in self?.syncInk() }
        } catch {
            let label = NSTextField(wrappingLabelWithString: "The chart engine could not start:\n\(error)")
            label.textColor = .systemRed
            window.contentView = label
        }
        let toolbar = NSToolbar(identifier: "StavroGraphicsM0")
        toolbar.delegate = self
        toolbar.displayMode = .iconAndLabel
        window.toolbar = toolbar
        window.toolbarStyle = .unified
        window.center()
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        syncInk()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    // MARK: NSToolbarDelegate

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        [
            Item.tool, Item.color, Item.width, Item.smoothing, Item.undo, Item.redo, Item.clear,
            .flexibleSpace, Item.zoomOut, Item.zoomToggle, Item.zoomIn, Item.export,
            Item.exportPage, Item.print,
        ]
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        toolbarDefaultItemIdentifiers(toolbar) + [.space]
    }

    func toolbar(
        _ toolbar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier,
        willBeInsertedIntoToolbar flag: Bool
    ) -> NSToolbarItem? {
        let item = NSToolbarItem(itemIdentifier: id)
        item.target = self
        switch id {
        case Item.zoomOut:
            configure(item, "Zoom Out", "minus.magnifyingglass", #selector(zoomOut))
        case Item.zoomToggle:
            configure(item, "Zoom (Z)", "1.magnifyingglass", #selector(toggleZoom))
        case Item.zoomIn:
            configure(item, "Zoom In", "plus.magnifyingglass", #selector(zoomIn))
        case Item.export:
            configure(item, "Export PDF", "square.and.arrow.up", #selector(exportPDF))
        case Item.exportPage:
            configure(item, "Export Page", "doc.richtext", #selector(exportPage))
        case Item.print:
            configure(item, "Print", "printer", #selector(printPage))
        case Item.tool:
            let c = NSSegmentedControl(
                images: Self.tools.map { NSImage(systemSymbolName: $0.2, accessibilityDescription: $0.1)! },
                trackingMode: .selectOne, target: self, action: #selector(pickTool(_:))
            )
            for (i, t) in Self.tools.enumerated() { c.setToolTip(t.1, forSegment: i) }
            toolControl = c
            item.view = c
            item.label = "Tool"
        case Item.color:
            let c = NSSegmentedControl(
                images: palette.map(Self.swatch), trackingMode: .selectOne,
                target: self, action: #selector(pickColor(_:))
            )
            for i in palette.indices { c.setToolTip("Colour \(i + 1)", forSegment: i) }
            colorControl = c
            item.view = c
            item.label = "Colour (1-4)"
        case Item.width:
            let c = NSSegmentedControl(
                labels: widths.map { String(format: "%g pt", $0) }, trackingMode: .selectOne,
                target: self, action: #selector(pickWidth(_:))
            )
            widthControl = c
            item.view = c
            item.label = "Width ([ ])"
        case Item.smoothing:
            let b = NSButton(checkboxWithTitle: "Smooth", target: self, action: #selector(toggleSmoothing(_:)))
            smoothingButton = b
            item.view = b
            item.label = "Smoothing (S)"
        case Item.undo:
            configure(item, "Undo", "arrow.uturn.backward", #selector(undo))
            item.autovalidates = false
            undoItem = item
        case Item.redo:
            configure(item, "Redo", "arrow.uturn.forward", #selector(redo))
            item.autovalidates = false
            redoItem = item
        case Item.clear:
            configure(item, "Clear Ink", "trash", #selector(clearInk))
        default:
            return nil
        }
        return item
    }

    private func configure(_ item: NSToolbarItem, _ label: String, _ symbol: String, _ action: Selector) {
        item.label = label
        item.paletteLabel = label
        item.toolTip = label
        item.image = NSImage(systemSymbolName: symbol, accessibilityDescription: label)
        item.action = action
        item.isBordered = true
    }

    private static func swatch(_ c: InkColor) -> NSImage {
        let image = NSImage(size: NSSize(width: 14, height: 14), flipped: false) { rect in
            NSColor(srgbRed: CGFloat(c.r) / 255, green: CGFloat(c.g) / 255, blue: CGFloat(c.b) / 255, alpha: 1).setFill()
            NSBezierPath(ovalIn: rect.insetBy(dx: 1, dy: 1)).fill()
            return true
        }
        image.isTemplate = false
        return image
    }

    /// Reflect the engine's ink state in the toolbar (after a control or a
    /// keyboard shortcut).
    private func syncInk() {
        guard let s = chart?.controller.state() else { return }
        toolControl?.selectedSegment = Self.tools.firstIndex { $0.0 == s.tool } ?? 0
        colorControl?.selectedSegment = palette.firstIndex(of: s.penColor) ?? -1
        widthControl?.selectedSegment = widths.firstIndex(of: s.penWidth) ?? -1
        smoothingButton?.state = s.smoothing ? .on : .off
        undoItem?.isEnabled = s.canUndo
        redoItem?.isEnabled = s.canRedo
    }

    @objc private func pickTool(_ c: NSSegmentedControl) {
        chart?.controller.control(.tool(tool: Self.tools[c.selectedSegment].0))
    }

    @objc private func pickColor(_ c: NSSegmentedControl) {
        let p = palette[c.selectedSegment]
        chart?.controller.control(.color(r: p.r, g: p.g, b: p.b))
    }

    @objc private func pickWidth(_ c: NSSegmentedControl) {
        chart?.controller.control(.width(width: widths[c.selectedSegment]))
    }

    @objc private func toggleSmoothing(_ b: NSButton) {
        chart?.controller.control(.smoothing(on: b.state == .on))
    }

    @objc private func undo() { chart?.controller.control(.undo) }
    @objc private func redo() { chart?.controller.control(.redo) }
    @objc private func clearInk() { chart?.controller.control(.clear) }

    @objc private func zoomOut() { chart?.controller.zoomOut() }
    @objc private func zoomIn() { chart?.controller.zoomIn() }
    @objc private func toggleZoom() { chart?.controller.toggleZoom() }

    @objc private func exportPDF() {
        guard let controller = chart?.controller else { return }
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.pdf]
        panel.nameFieldStringValue = "Stavro-Graphics-M0-macos.pdf"
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let url = panel.url else { return }
            MainActor.assumeIsolated {
                do {
                    _ = try controller.exportPDF(to: url)
                } catch {
                    NSAlert(error: error).beginSheetModal(for: self.window)
                }
            }
        }
    }
}

extension AppDelegate {
    /// M9: the annotated page as PDF in the paper the preview shows, saved
    /// with a 300 dpi PNG of the same page beside it.
    @objc fileprivate func exportPage() {
        guard let controller = chart?.controller else { return }
        let paper = controller.paper
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.pdf]
        panel.nameFieldStringValue = "Stavro-Graphics-M9-\(paper)-macos.pdf"
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let url = panel.url else { return }
            MainActor.assumeIsolated {
                do {
                    try PrintPage.pdf(paper: paper).write(to: url)
                    let png = url.deletingPathExtension().appendingPathExtension("png")
                    try PrintPage.png(paper: paper, dpi: 300).write(to: png)
                } catch {
                    NSAlert(error: error).beginSheetModal(for: self.window)
                }
            }
        }
    }

    /// M9 native printing (opt-in, beside the shared preview): the same page
    /// PDF the exports write, through PDFKit to the system print panel at
    /// actual size (never scaled to fit, so the 100 mm rule prints 100 mm).
    @objc fileprivate func printPage() {
        guard let controller = chart?.controller else { return }
        do {
            let data = try PrintPage.pdf(paper: controller.paper)
            guard let doc = PDFDocument(data: data) else {
                throw EngineError.Render(message: "the page PDF did not reopen")
            }
            let info = NSPrintInfo.shared.copy() as! NSPrintInfo
            info.horizontalPagination = .clip
            info.verticalPagination = .clip
            info.topMargin = 0
            info.bottomMargin = 0
            info.leftMargin = 0
            info.rightMargin = 0
            guard let op = doc.printOperation(for: info, scalingMode: .pageScaleNone, autoRotate: false) else {
                throw EngineError.Render(message: "PDFKit offered no print operation")
            }
            op.runModal(for: window, delegate: nil, didRun: nil, contextInfo: nil)
        } catch {
            NSAlert(error: error).beginSheetModal(for: window)
        }
    }
}

let app = NSApplication.shared
let delegate = MainActor.assumeIsolated { AppDelegate() }
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
