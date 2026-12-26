// M11: the AppKit application. Several windows, one engine each (see
// ChartWindowController); the main menu is built from the command catalog.
//
// Catalog items are nil-targeted `runCatalogCommand:` items carrying their
// id. The responder chain reaches the chart view only while it is its key
// window's first responder, so a menu item (and its key equivalent) acts on
// the frontmost chart, and validateMenuItem gives each item its enabled
// state and checkmark from that chart's control state.

import AppKit
import StavroGraphicsKit

@MainActor
final class AppDelegate: NSObject, NSApplicationDelegate {
    /// The open windows (a closed window removes itself).
    private(set) var windows: [ChartWindowController] = []
    /// False for the integration check, which opens its own windows.
    var opensInitialWindow = true
    /// False for the integration check, which closes every window it opens.
    var terminatesAfterLastWindow = true
    /// The integration check's timer for the window being opened, else nil.
    var createSteps: CreateSteps?

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.mainMenu = Self.mainMenu(target: self)
        if opensInitialWindow {
            openWindow()
            NSApp.activate(ignoringOtherApps: true)
        }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        terminatesAfterLastWindow
    }

    // MARK: Windows

    @objc func newWindow(_ sender: Any?) {
        openWindow()
    }

    /// Open a chart window (its own controller and engine) in front.
    @discardableResult
    func openWindow(
        page: PageWidth = .macWindow, size: CGSize = CGSize(width: 1100, height: 800)
    ) -> ChartWindowController? {
        let scale = Double(NSScreen.main?.backingScaleFactor ?? 2)
        let controller: ChartController
        do {
            controller = try ChartController(page: page, size: size, scale: scale)
        } catch {
            NSAlert(error: error).runModal()
            return nil
        }
        createSteps?.mark("engine")
        let wc = ChartWindowController(controller: controller, frame: NSRect(origin: .zero, size: size)) {
            self.createSteps?.mark($0)
        }
        if createSteps != nil { timeFirstFrame(wc) }
        if let last = windows.last?.window, let window = wc.window {
            window.setFrameTopLeftPoint(window.cascadeTopLeft(from: NSPoint(x: last.frame.minX, y: last.frame.maxY)))
        } else {
            wc.window?.center()
        }
        wc.onClose = { [weak self] closed in
            self?.windows.removeAll { $0 === closed }
        }
        windows.append(wc)
        createSteps?.mark("placement")
        wc.showWindow(nil)
        createSteps?.mark("show_window")
        wc.window?.makeKeyAndOrderFront(nil)
        createSteps?.mark("make_key_and_order_front")
        return wc
    }

    /// Mark the first frame when it has been drawn, wherever AppKit asks for
    /// it (while the window is being shown or later from the run loop).
    private func timeFirstFrame(_ wc: ChartWindowController) {
        let shown = wc.chart.onFrameShown
        var first = true
        wc.chart.onFrameShown = { [weak self] in
            if first { self?.createSteps?.mark("until_first_frame_drawn") }
            shown()
            if first { self?.createSteps?.mark("controls_after_first_frame") }
            first = false
        }
    }

    // MARK: Main menu

    static func mainMenu(target: AppDelegate) -> NSMenu {
        let main = NSMenu()
        let name = "Stavro Graphics M0"

        let app = NSMenu(title: name)
        app.addItem(withTitle: "About \(name)", action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        app.addItem(.separator())
        app.addItem(withTitle: "Hide \(name)", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        let others = app.addItem(
            withTitle: "Hide Others", action: #selector(NSApplication.hideOtherApplications(_:)), keyEquivalent: "h"
        )
        others.keyEquivalentModifierMask = [.command, .option]
        app.addItem(withTitle: "Show All", action: #selector(NSApplication.unhideAllApplications(_:)), keyEquivalent: "")
        app.addItem(.separator())
        app.addItem(withTitle: "Quit \(name)", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        submenu(main, app)

        let file = NSMenu(title: "File")
        let new = file.addItem(withTitle: "New Window", action: #selector(newWindow(_:)), keyEquivalent: "n")
        new.target = target
        file.addItem(withTitle: "Close", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        file.addItem(.separator())
        let export = file.addItem(
            withTitle: "Export PDF…", action: #selector(ChartWindowController.exportPDF(_:)), keyEquivalent: "e"
        )
        export.keyEquivalentModifierMask = [.command, .shift]
        file.addItem(withTitle: "Export Page…", action: #selector(ChartWindowController.exportPage(_:)), keyEquivalent: "")
        file.addItem(.separator())
        // ⌘P is the catalog's print preview (View menu); the system print
        // panel takes ⌥⌘P.
        let print = file.addItem(
            withTitle: "Print…", action: #selector(ChartWindowController.printPage(_:)), keyEquivalent: "p"
        )
        print.keyEquivalentModifierMask = [.command, .option]
        submenu(main, file)

        let edit = catalogMenu(.edit)
        edit.addItem(.separator())
        // For the save panel's text field (the chart's text card takes its
        // own Cmd+A, Cmd+Z and Cmd+Shift+Z before the menus see them).
        edit.addItem(withTitle: "Cut", action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Paste", action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        submenu(main, edit)
        for g in [StavroGraphicsFFI.CommandGroup.view, .navigate, .pen] {
            submenu(main, catalogMenu(g))
        }

        let window = NSMenu(title: "Window")
        window.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        window.addItem(withTitle: "Zoom", action: #selector(NSWindow.performZoom(_:)), keyEquivalent: "")
        window.addItem(.separator())
        window.addItem(withTitle: "Bring All to Front", action: #selector(NSApplication.arrangeInFront(_:)), keyEquivalent: "")
        submenu(main, window)
        NSApp.windowsMenu = window
        return main
    }

    private static func submenu(_ main: NSMenu, _ menu: NSMenu) {
        let item = main.addItem(withTitle: menu.title, action: nil, keyEquivalent: "")
        main.setSubmenu(menu, for: item)
    }

    /// One catalog group as a menu, in catalog order, with a separator
    /// between radio sets and the commands around them.
    static func catalogMenu(_ group: StavroGraphicsFFI.CommandGroup) -> NSMenu {
        let menu = NSMenu(title: Catalog.title(group))
        var previous: CommandInfo?
        for c in Catalog.group(group) {
            if let p = previous, p.radio != c.radio { menu.addItem(.separator()) }
            previous = c
            menu.addItem(catalogItem(c))
        }
        return menu
    }

    static func catalogItem(_ c: CommandInfo) -> NSMenuItem {
        let item = NSMenuItem(
            title: c.label, action: #selector(ChartNSView.runCatalogCommand(_:)), keyEquivalent: keyEquivalent(c.shortcut)
        )
        item.representedObject = c.id
        item.identifier = NSUserInterfaceItemIdentifier(c.id)
        if let s = c.shortcut {
            var mask: NSEvent.ModifierFlags = []
            if s.command { mask.insert(.command) }
            if s.shift { mask.insert(.shift) }
            if s.alt { mask.insert(.option) }
            item.keyEquivalentModifierMask = mask
        }
        return item
    }

    /// The menu key for a catalog shortcut (its key is one character).
    static func keyEquivalent(_ s: Shortcut?) -> String {
        guard let s, s.key.count == 1 else { return "" }
        return s.key
    }

    /// Every catalog menu item in the main menu, by id.
    static func catalogItems(_ menu: NSMenu?) -> [String: NSMenuItem] {
        var out: [String: NSMenuItem] = [:]
        for item in menu?.items ?? [] {
            if let id = item.representedObject as? String, item.action == #selector(ChartNSView.runCatalogCommand(_:)) {
                out[id] = item
            }
            out.merge(catalogItems(item.submenu)) { a, _ in a }
        }
        return out
    }
}
