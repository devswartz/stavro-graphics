// Stavro Graphics M0 for macOS: an AppKit window hosting ChartNSView, with a
// native NSToolbar for zoom and PDF export.
//
// Headless use (no window, for CI):
//   "Stavro Graphics M0.app/Contents/MacOS/Stavro Graphics M0" --export-pdf <path>
// writes the print sheet through the same engine and prints its summary JSON
// (the placements the poppler validator checks); exit 1 on failure.

import AppKit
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

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate, NSToolbarDelegate {
    private var window: NSWindow!
    private var chart: ChartNSView?

    private enum Item {
        static let zoomOut = NSToolbarItem.Identifier("zoomOut")
        static let zoomToggle = NSToolbarItem.Identifier("zoomToggle")
        static let zoomIn = NSToolbarItem.Identifier("zoomIn")
        static let export = NSToolbarItem.Identifier("export")
    }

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
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    // MARK: NSToolbarDelegate

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        [Item.zoomOut, Item.zoomToggle, Item.zoomIn, .flexibleSpace, Item.export]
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

let app = NSApplication.shared
let delegate = MainActor.assumeIsolated { AppDelegate() }
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
