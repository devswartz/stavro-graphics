// M11: one chart window. Each window owns its own ChartController (its own
// engine and worker thread); closing the window releases them, which the
// integration check proves with the FFI's live counts.
//
// The toolbar is built from the command catalog: previous/next and a card
// popup, zoom out / percentage / zoom in, the tool segments, colour and
// width popups, and undo/redo. Every control refuses first responder, so a
// click on it never takes keyboard focus from the chart, and every one runs
// the same catalog command as its menu item and shortcut.

import AppKit
import PDFKit
import StavroGraphicsKit
import UniformTypeIdentifiers

@MainActor
final class ChartWindowController: NSWindowController, NSWindowDelegate, NSToolbarDelegate {
    let chart: ChartNSView
    /// Called once the window has closed and released its chart.
    var onClose: (ChartWindowController) -> Void = { _ in }

    enum Item {
        static let nav = NSToolbarItem.Identifier("nav")
        static let card = NSToolbarItem.Identifier("card")
        static let zoom = NSToolbarItem.Identifier("zoom")
        static let tool = NSToolbarItem.Identifier("tool")
        static let color = NSToolbarItem.Identifier("color")
        static let width = NSToolbarItem.Identifier("width")
        static let undoRedo = NSToolbarItem.Identifier("undoRedo")
    }

    // The toolbar's controls (the integration check drives them).
    private(set) var navControl: NSSegmentedControl?
    private(set) var cardPopup: NSPopUpButton?
    private(set) var zoomOutButton: NSButton?
    private(set) var zoomInButton: NSButton?
    private(set) var zoomLabel: NSTextField?
    private(set) var toolControl: NSSegmentedControl?
    private(set) var colorPopup: NSPopUpButton?
    private(set) var widthPopup: NSPopUpButton?
    private(set) var undoButton: NSButton?
    private(set) var redoButton: NSButton?

    /// Every control in the toolbar.
    var toolbarControls: [NSControl] {
        [navControl, cardPopup, zoomOutButton, zoomInButton, toolControl, colorPopup, widthPopup, undoButton, redoButton]
            .compactMap { $0 }
    }

    private static let toolSymbols: [String: String] = [
        "pen.select": "cursorarrow", "pen.pen": "pencil.tip",
        "pen.highlighter": "highlighter", "pen.eraser": "eraser",
    ]

    /// `mark` is told the name of each step as it ends (timing reports).
    init(controller: ChartController, frame: NSRect, mark: (String) -> Void = { _ in }) {
        chart = ChartNSView(controller: controller)
        mark("chart_view")
        let window = NSWindow(
            contentRect: frame,
            styleMask: [.titled, .closable, .miniaturizable, .resizable],
            backing: .buffered, defer: false
        )
        window.isReleasedWhenClosed = false
        window.title = "Stavro Graphics M0"
        window.tabbingMode = .disallowed
        window.contentMinSize = NSSize(width: 360, height: 300)
        mark("ns_window")
        super.init(window: window)
        window.delegate = self
        window.contentView = chart
        let toolbar = NSToolbar(identifier: "StavroGraphicsM11")
        toolbar.delegate = self
        toolbar.displayMode = .iconOnly
        window.toolbar = toolbar
        window.toolbarStyle = .unified
        window.initialFirstResponder = chart
        let previous = controller.onInkChanged
        controller.onInkChanged = { [weak self] in
            previous()
            self?.syncControls()
        }
        chart.onFrameShown = { [weak self] in self?.syncControls() }
        syncControls()
        mark("toolbar_and_controls")
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) { fatalError("init(coder:) is not supported") }

    var controller: ChartController { chart.controller }

    // MARK: Closing

    func windowWillClose(_ notification: Notification) {
        release()
    }

    /// Drop everything that keeps the chart (and so its engine) alive.
    private func release() {
        guard let window else { return }
        chart.shutdown()
        chart.onFrameShown = {}
        controller.onInkChanged = {}
        window.toolbar?.delegate = nil
        window.toolbar = nil
        window.contentView = nil
        window.delegate = nil
        onClose(self)
    }

    // MARK: NSToolbarDelegate

    func toolbarDefaultItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        [Item.nav, Item.card, .flexibleSpace, Item.zoom, .flexibleSpace, Item.tool, Item.color, Item.width, Item.undoRedo]
    }

    func toolbarAllowedItemIdentifiers(_ toolbar: NSToolbar) -> [NSToolbarItem.Identifier] {
        toolbarDefaultItemIdentifiers(toolbar) + [.space]
    }

    func toolbar(
        _ toolbar: NSToolbar, itemForItemIdentifier id: NSToolbarItem.Identifier,
        willBeInsertedIntoToolbar flag: Bool
    ) -> NSToolbarItem? {
        let item = NSToolbarItem(itemIdentifier: id)
        switch id {
        case Item.nav:
            let c = NSSegmentedControl(
                images: [symbol("chevron.left", "Previous Card"), symbol("chevron.right", "Next Card")],
                trackingMode: .momentary, target: self, action: #selector(navigate(_:))
            )
            c.setToolTip(tip("navigate.previous"), forSegment: 0)
            c.setToolTip(tip("navigate.next"), forSegment: 1)
            navControl = c
            item.view = c
            item.label = "Navigate"
        case Item.card:
            let p = NSPopUpButton(frame: .zero, pullsDown: false)
            for c in Catalog.cards {
                p.addItem(withTitle: c.label)
                p.lastItem?.representedObject = c.id
            }
            p.target = self
            p.action = #selector(pickFromPopup(_:))
            p.toolTip = "Card"
            p.setAccessibilityLabel("Card")
            cardPopup = p
            item.view = p
            item.label = "Card"
        case Item.zoom:
            let out = button("minus.magnifyingglass", "view.zoom-out")
            let inn = button("plus.magnifyingglass", "view.zoom-in")
            let label = NSTextField(labelWithString: "100%")
            label.alignment = .center
            label.font = .monospacedDigitSystemFont(ofSize: NSFont.systemFontSize, weight: .regular)
            label.widthAnchor.constraint(equalToConstant: 48).isActive = true
            label.setAccessibilityLabel("Zoom")
            let stack = NSStackView(views: [out, label, inn])
            stack.spacing = 4
            zoomOutButton = out
            zoomInButton = inn
            zoomLabel = label
            item.view = stack
            item.label = "Zoom"
        case Item.tool:
            let tools = Catalog.radio("tool")
            let c = NSSegmentedControl(
                images: tools.map { symbol(Self.toolSymbols[$0.id] ?? "pencil", $0.label) },
                trackingMode: .selectOne, target: self, action: #selector(pickTool(_:))
            )
            for (i, t) in tools.enumerated() { c.setToolTip(tip(t.id), forSegment: i) }
            c.setAccessibilityLabel("Tool")
            toolControl = c
            item.view = c
            item.label = "Tool"
        case Item.color:
            let p = popup(Catalog.radio("color"), image: { [palette = penPalette()] c in
                c.index.flatMap { Int($0) < palette.count ? Self.swatch(palette[Int($0)]) : nil }
            })
            p.toolTip = "Pen Colour"
            p.setAccessibilityLabel("Pen Colour")
            colorPopup = p
            item.view = p
            item.label = "Colour"
        case Item.width:
            let p = popup(Catalog.radio("width"), image: { _ in nil })
            p.toolTip = "Pen Width"
            p.setAccessibilityLabel("Pen Width")
            widthPopup = p
            item.view = p
            item.label = "Width"
        case Item.undoRedo:
            let u = button("arrow.uturn.backward", "edit.undo")
            let r = button("arrow.uturn.forward", "edit.redo")
            let stack = NSStackView(views: [u, r])
            stack.spacing = 4
            undoButton = u
            redoButton = r
            item.view = stack
            item.label = "Undo"
        default:
            return nil
        }
        item.paletteLabel = item.label
        // Toolbar controls never take keyboard focus from the chart.
        for case let control as NSControl in [item.view] + (item.view?.subviews ?? []) {
            control.refusesFirstResponder = true
        }
        return item
    }

    private func symbol(_ name: String, _ label: String) -> NSImage {
        NSImage(systemSymbolName: name, accessibilityDescription: label) ?? NSImage()
    }

    private func tip(_ id: String) -> String {
        guard let c = Catalog.info(id) else { return id }
        return c.shortcut.map { "\(c.label) (\(Self.describe($0)))" } ?? c.label
    }

    static func describe(_ s: Shortcut) -> String {
        (s.command ? "⌘" : "") + (s.shift ? "⇧" : "") + (s.alt ? "⌥" : "") + s.key.uppercased()
    }

    private func button(_ symbolName: String, _ id: String) -> NSButton {
        let label = Catalog.info(id)?.label ?? id
        let b = NSButton(image: symbol(symbolName, label), target: self, action: #selector(runControl(_:)))
        b.bezelStyle = .texturedRounded
        b.identifier = NSUserInterfaceItemIdentifier(id)
        b.toolTip = tip(id)
        b.setAccessibilityLabel(label)
        b.refusesFirstResponder = true
        return b
    }

    private func popup(_ commands: [CommandInfo], image: (CommandInfo) -> NSImage?) -> NSPopUpButton {
        let p = NSPopUpButton(frame: .zero, pullsDown: false)
        for c in commands {
            p.addItem(withTitle: c.label)
            p.lastItem?.representedObject = c.id
            p.lastItem?.image = image(c)
            p.lastItem?.toolTip = tip(c.id)
        }
        p.target = self
        p.action = #selector(pickFromPopup(_:))
        p.refusesFirstResponder = true
        return p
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

    // MARK: Actions (each runs a catalog command)

    @objc private func navigate(_ c: NSSegmentedControl) {
        controller.command(c.selectedSegment == 0 ? "navigate.previous" : "navigate.next")
    }

    @objc private func pickFromPopup(_ p: NSPopUpButton) {
        guard let id = p.selectedItem?.representedObject as? String else { return }
        controller.command(id)
    }

    @objc private func pickTool(_ c: NSSegmentedControl) {
        let tools = Catalog.radio("tool")
        guard tools.indices.contains(c.selectedSegment) else { return }
        controller.command(tools[c.selectedSegment].id)
    }

    @objc private func runControl(_ c: NSControl) {
        guard let id = c.identifier?.rawValue else { return }
        controller.command(id)
    }

    /// Reflect the area's control state (after a command, a key, or a frame
    /// of a zoom animation).
    func syncControls() {
        guard let s = controller.controls() else { return }
        let enabled = { (id: String) in s.command(id)?.enabled ?? false }
        navControl?.setEnabled(enabled("navigate.previous"), forSegment: 0)
        navControl?.setEnabled(enabled("navigate.next"), forSegment: 1)
        if let p = cardPopup {
            let id = Catalog.cardCommand(s.card)
            for item in p.itemArray {
                item.isEnabled = enabled(item.representedObject as? String ?? "")
            }
            p.autoenablesItems = false
            if let i = p.itemArray.firstIndex(where: { $0.representedObject as? String == id }) {
                p.selectItem(at: i)
            }
        }
        zoomLabel?.stringValue = "\(Int(s.zoomPercent.rounded()))%"
        let tools = Catalog.radio("tool")
        toolControl?.selectedSegment = tools.firstIndex { s.command($0.id)?.checked ?? false } ?? -1
        for p in [colorPopup, widthPopup].compactMap({ $0 }) {
            if let i = p.itemArray.firstIndex(where: { s.command($0.representedObject as? String ?? "")?.checked ?? false }) {
                p.selectItem(at: i)
            }
        }
        undoButton?.isEnabled = s.canUndo
        redoButton?.isEnabled = s.canRedo
    }

    // MARK: File menu actions (the responder chain reaches the window controller)

    @objc func exportPDF(_ sender: Any?) {
        guard let window else { return }
        let controller = controller
        let panel = NSSavePanel()
        panel.allowedContentTypes = [.pdf]
        panel.nameFieldStringValue = "Stavro-Graphics-M0-macos.pdf"
        panel.beginSheetModal(for: window) { response in
            guard response == .OK, let url = panel.url else { return }
            MainActor.assumeIsolated {
                do {
                    _ = try controller.exportPDF(to: url)
                } catch {
                    NSAlert(error: error).beginSheetModal(for: window)
                }
            }
        }
    }

    /// M9: the annotated page as PDF in the paper the preview shows, saved
    /// with a 300 dpi PNG of the same page beside it.
    @objc func exportPage(_ sender: Any?) {
        guard let window else { return }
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
                    NSAlert(error: error).beginSheetModal(for: window)
                }
            }
        }
    }

    /// M9 native printing (opt-in, beside the shared preview): the same page
    /// PDF the exports write, through PDFKit to the system print panel at
    /// actual size (never scaled to fit, so the 100 mm rule prints 100 mm).
    @objc func printPage(_ sender: Any?) {
        guard let window else { return }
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
