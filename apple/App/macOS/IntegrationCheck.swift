// M11: the AppKit application's integration check (`--integration-check
// [dir]`). Everything runs in real NSWindows of this app, driven through
// AppKit: NSWindow.sendEvent for the mouse, NSApplication.sendEvent for keys
// (so key equivalents go window first, then the main menu), the menus'
// performActionForItem and the toolbar controls' own actions.
//
// Sections (each adds to `failures`; the JSON report has one object each):
//
// - ffi: the engine's own integrationCheck (55 engines, live counts,
//   commands == shortcuts, M0 ops parity at zoom 100/125 and scale
//   1/1.25/2, the display-change sequence).
// - lifecycle: 5 warm-up + 50 windows opened and closed; after each close
//   the FFI's live counts, the Kit's live views and controllers and the
//   app's window list are back at the baseline (a missing reading fails);
//   create -> first frame and dispose times; phys-footprint growth with the
//   Core Animation guard, per docs/M11-BUDGETS.md.
// - multiWindow: three windows at once, one engine each, a key in one
//   leaves the others alone.
// - menus: every catalog id has an item with the catalog's key; enabled and
//   checkmarks from validateMenuItem; a colour menu item, the width popup
//   and the zoom-in button during a stroke; the chart keeps first
//   responder; the toolbar follows.
// - keys: a shortcut does nothing while the chart is not first responder
//   and works when it is; Cmd+] through the menu; the text card takes
//   typing and Cmd+Z without touching the ink; Tab is not taken; the open
//   print preview takes plain keys and Cmd+P closes it.
// - accessibility: children, roles, frames (words inside their lines,
//   lines inside the view), AXPress selects a word, the text area's value
//   and selected range, the staff's description, AXIncrement /
//   AXDecrement zoom with frames scaling, a pan shifting every frame, a
//   narrow resize re-wrapping, notifications posted and none during an
//   animation.
// - display: backing scale 1, 1.25, 2 and back (pixels equal a fresh
//   controller at that scale), then live resize steps.
// - timing: frame time, first and steady input latency over a pen stroke,
//   animation frames, and 0 frames in 2 s idle.

import AppKit
import StavroGraphicsKit

@MainActor
final class AppIntegrationCheck {
    let app: AppDelegate
    private(set) var failures: [String] = []
    private var report: [String: Any] = [:]
    private var keyWindowMissed = false

    init(app: AppDelegate) {
        self.app = app
    }

    private func check(_ ok: Bool, _ what: @autoclosure () -> String) {
        if !ok { failures.append(what()) }
    }

    private static func now() -> Double { ChartController.now() }

    // MARK: Run loop

    /// Deliver queued events and run the main run loop (display cycle,
    /// display links, deferred accessibility posts) for `seconds`.
    private func pump(_ seconds: Double = 0) {
        let end = Self.now() + seconds
        repeat {
            autoreleasepool {
                while let e = NSApp.nextEvent(matching: .any, until: Date(), inMode: .default, dequeue: true) {
                    NSApp.sendEvent(e)
                }
                _ = RunLoop.main.run(mode: .default, before: Date(timeIntervalSinceNow: 0.001))
            }
        } while Self.now() < end
    }

    @discardableResult
    private func until(_ timeout: Double, _ condition: () -> Bool) -> Bool {
        let end = Self.now() + timeout
        while true {
            if condition() { return true }
            if Self.now() > end { return false }
            pump()
        }
    }

    /// Wait for animations to stop and the frame to be shown.
    private func settle(_ wc: ChartWindowController, _ timeout: Double = 3) {
        until(timeout) { !wc.chart.isAnimating && !wc.chart.needsDisplay }
        pump(0.02)
    }

    // MARK: Synthesised input

    private func mouse(_ type: NSEvent.EventType, _ p: CGPoint, _ wc: ChartWindowController) {
        guard let window = wc.window else { return }
        let location = wc.chart.convert(p, to: nil)
        guard let e = NSEvent.mouseEvent(
            with: type, location: location, modifierFlags: [], timestamp: ProcessInfo.processInfo.systemUptime,
            windowNumber: window.windowNumber, context: nil, eventNumber: 0, clickCount: 1,
            pressure: type == .leftMouseUp ? 0 : 1
        ) else {
            failures.append("could not make a \(type) event")
            return
        }
        if window.isKeyWindow {
            window.sendEvent(e)
        } else {
            // A non-key window takes its first click to activate; the
            // check already reports the missing key window.
            switch type {
            case .leftMouseDown: wc.chart.mouseDown(with: e)
            case .leftMouseDragged: wc.chart.mouseDragged(with: e)
            default: wc.chart.mouseUp(with: e)
            }
        }
    }

    static let keyCodes: [String: UInt16] = [
        "1": 18, "2": 19, "3": 20, "4": 21, "x": 7, "z": 6, "]": 30, "[": 33, "p": 35, "v": 9,
        "\t": 48, "\u{1b}": 53, "+": 24, "-": 27, "0": 29,
    ]

    /// A key press through NSApplication (window key equivalents, then the
    /// main menu, then the first responder's keyDown), as typed.
    private func key(_ chars: String, _ flags: NSEvent.ModifierFlags = [], _ wc: ChartWindowController) {
        guard let window = wc.window else { return }
        let code = Self.keyCodes[chars] ?? 0
        for type in [NSEvent.EventType.keyDown, .keyUp] {
            guard let e = NSEvent.keyEvent(
                with: type, location: .zero, modifierFlags: flags, timestamp: ProcessInfo.processInfo.systemUptime,
                windowNumber: window.windowNumber, context: nil, characters: chars,
                charactersIgnoringModifiers: chars, isARepeat: false, keyCode: code
            ) else {
                failures.append("could not make a key event for \(chars)")
                return
            }
            if NSApp.keyWindow === window {
                NSApp.sendEvent(e)
            } else if type == .keyDown {
                // The same order NSApplication uses, for a window that is
                // not key (reported separately).
                if !window.performKeyEquivalent(with: e), !(NSApp.mainMenu?.performKeyEquivalent(with: e) ?? false) {
                    window.sendEvent(e)
                }
            }
        }
        pump()
    }

    // MARK: Windows

    private func open(
        _ page: PageWidth = .macWindow, size: CGSize = CGSize(width: 1000, height: 760)
    ) -> ChartWindowController? {
        guard let wc = app.openWindow(page: page, size: size) else {
            failures.append("could not open a window")
            return nil
        }
        if !until(5, { wc.chart.framesShown >= 1 }) { failures.append("a new window showed no frame in 5 s") }
        if !until(3, { wc.window?.isKeyWindow == true }), !keyWindowMissed {
            keyWindowMissed = true
            failures.append("a new window did not become key (app active: \(NSApp.isActive))")
        }
        return wc
    }

    private func close(_ wc: ChartWindowController?) {
        autoreleasepool { wc?.window?.close() }
        pump()
    }

    private struct Live: Equatable {
        var ffi: LiveCounts
        var views: Int
        var controllers: Int
        var windows: Int
    }

    private func live() -> Live {
        Live(ffi: liveCounts(), views: KitLive.views.value, controllers: KitLive.controllers.value, windows: app.windows.count)
    }

    // MARK: Statistics

    private static func percentile(_ values: [Double], _ q: Double) -> Double {
        let v = values.filter { $0.isFinite }.sorted()
        guard !v.isEmpty else { return .nan }
        let rank = max(1, Int((q * Double(v.count)).rounded(.up)))
        return v[min(rank, v.count) - 1]
    }

    private static func median(_ values: [Double]) -> Double { percentile(values, 0.5) }

    private static func round(_ v: Double) -> Any { v.isFinite ? (v * 100).rounded() / 100 : NSNull() }

    private func budget(_ name: String, _ measured: Double, max: Double) -> [String: Any] {
        let ok = measured.isFinite && measured <= max
        check(ok, "\(name): \(measured.isFinite ? String(format: "%.2f", measured) : "no reading") > \(max)")
        return ["measured": Self.round(measured), "max": max, "pass": ok]
    }

    private static func json(_ s: String) -> [String: Any] {
        (try? JSONSerialization.jsonObject(with: Data(s.utf8))) as? [String: Any] ?? [:]
    }

    // MARK: Run

    func run(dir: String?) -> Bool {
        let started = Self.now()
        report["check"] = "m11-integration-app"
        report["target"] = "AppKit"
        report["os"] = "macos"
        report["key_window_note"] = "events go through NSApplication/NSWindow when the window is key"
        section("ffi", ffi)
        section("lifecycle", lifecycle)
        section("multiWindow", multiWindow)
        section("menus", menusAndKeys)
        section("accessibility", accessibility)
        section("display", display)
        section("timing", timing)
        report["failures"] = failures
        report["pass"] = failures.isEmpty
        report["seconds"] = Self.round(Self.now() - started)
        let data = (try? JSONSerialization.data(withJSONObject: report, options: [.prettyPrinted, .sortedKeys])) ?? Data()
        let text = String(decoding: data, as: UTF8.self)
        print(text)
        if let dir {
            do {
                try FileManager.default.createDirectory(atPath: dir, withIntermediateDirectories: true)
                try data.write(to: URL(fileURLWithPath: dir).appendingPathComponent("m11-integration-macos-app.json"))
            } catch {
                FileHandle.standardError.write(Data("integration check: could not write the report: \(error)\n".utf8))
                return false
            }
        }
        if !failures.isEmpty {
            FileHandle.standardError.write(Data("integration check: \(failures.count) failure(s)\n".utf8))
            for f in failures { FileHandle.standardError.write(Data("  \(f)\n".utf8)) }
        }
        return failures.isEmpty
    }

    private func section(_ name: String, _ body: () -> [String: Any]) {
        let before = failures.count
        let t = Self.now()
        var out = autoreleasepool { body() }
        out["failures"] = Array(failures[before...])
        out["pass"] = failures.count == before
        out["seconds"] = Self.round(Self.now() - t)
        report[name] = out
    }

    // MARK: FFI

    private func ffi() -> [String: Any] {
        do {
            let v = Self.json(try integrationCheck())
            let ok = v["pass"] as? Bool == true
            check(ok, "ffi integrationCheck: \(v["failures"] ?? "no pass field")")
            return ["report": v]
        } catch {
            failures.append("ffi integrationCheck threw \(error)")
            return [:]
        }
    }

    // MARK: Lifecycle

    private func lifecycle() -> [String: Any] {
        let base = live()
        var create: [Double] = []
        var dispose: [Double] = []
        var cold = Double.nan
        // The same creates by step (report only).
        var coldSteps: (ms: Double, steps: CreateSteps)?
        var warmSteps: [(ms: Double, steps: CreateSteps)] = []
        var samples: [String] = []
        var countMisses = 0
        for cycle in 0..<55 {
            var wc: ChartWindowController?
            var first = Double.nan
            app.createSteps = CreateSteps()
            var steps: CreateSteps?
            autoreleasepool {
                let t0 = Self.now()
                app.createSteps?.start(at: t0)
                wc = app.openWindow(page: .macWindow, size: CGSize(width: 900, height: 700))
                guard let w = wc else { return }
                if until(5, { w.chart.framesShown >= 1 }) { first = (Self.now() - t0) * 1000 }
                steps = app.createSteps
                app.createSteps = nil
                let c = CGPoint(x: 450, y: 320)
                mouse(.leftMouseDown, c, w)
                mouse(.leftMouseUp, c, w)
                key("2", [], w)
                settle(w, 2)
            }
            app.createSteps = nil
            guard wc != nil else {
                failures.append("cycle \(cycle): no window")
                break
            }
            check(first.isFinite, "cycle \(cycle): no first frame in 5 s")
            let t1 = Self.now()
            autoreleasepool {
                wc?.window?.close()
                wc = nil
            }
            let back = until(2) { live() == base }
            let gone = (Self.now() - t1) * 1000
            if !back {
                countMisses += 1
                if countMisses <= 5 {
                    failures.append("cycle \(cycle): after close \(live()), baseline \(base)")
                }
            }
            if cycle == 0 { cold = first }
            if let steps, first.isFinite {
                check(
                    CreateSteps.addsUp(steps.report(totalMs: first), judgedMs: first),
                    "cycle \(cycle): create steps do not add up: \(steps.report(totalMs: first))"
                )
                if cycle == 0 { coldSteps = (first, steps) }
                if cycle >= 5 { warmSteps.append((first, steps)) }
            }
            if cycle >= 5 {
                create.append(first)
                dispose.append(back ? gone : .nan)
            }
            if cycle == 4 || (cycle > 4 && (cycle - 4) % 10 == 0) {
                pump(0.05)
                samples.append(memorySample())
            }
        }
        check(countMisses == 0, "live counts missed the baseline after \(countMisses) of 55 closes")
        let growth = Self.json(memoryGrowthCheck(samples: samples))
        check(growth["pass"] as? Bool == true, "memory growth: \(growth)")
        return [
            "cycles": 55,
            "warm_cycles": create.count,
            "baseline": "\(base)",
            "count_misses": countMisses,
            "create_first_frame_ms": [
                "cold": budget("create->first frame cold", cold, max: 600),
                "warm_median": budget("create->first frame warm median", Self.median(create), max: 200),
                "warm_p95": budget("create->first frame warm p95", Self.percentile(create, 0.95), max: 300),
            ],
            "create_breakdown": CreateSteps.summary(
                cold: coldSteps, warm: warmSteps,
                median: Self.median(create), p95: Self.percentile(create, 0.95)
            ),
            "dispose_ms": [
                "median": budget("dispose median", Self.median(dispose), max: 20),
                "p95": budget("dispose p95", Self.percentile(dispose, 0.95), max: 50),
            ],
            "memory": growth,
            "memory_samples": samples.map(Self.json),
        ]
    }

    // MARK: Several windows

    private func multiWindow() -> [String: Any] {
        let base = live()
        // Opening and using the windows autoreleases references to them;
        // drain those before checking that closing released everything.
        let (during, independent) = autoreleasepool { () -> (Live, Bool) in
        var opened: [ChartWindowController] = []
        for _ in 0..<3 {
            if let wc = open(.macWindow, size: CGSize(width: 700, height: 560)) { opened.append(wc) }
        }
        let during = live()
        check(opened.count == 3, "opened \(opened.count) of 3 windows")
        check(during.ffi.engines == base.ffi.engines + 3, "3 windows: \(during.ffi.engines) engines (baseline \(base.ffi.engines))")
        check(during.controllers == base.controllers + 3, "3 windows: \(during.controllers) controllers")
        var independent = false
        if opened.count == 3, let w = opened[1].window {
            w.makeKeyAndOrderFront(nil)
            until(2) { w.isKeyWindow }
            let colors = Catalog.radio("color")
            if let target = colors.first(where: { !(opened[1].controller.controls()?.command($0.id)?.checked ?? true) }),
               let s = target.shortcut {
                key(s.key, [], opened[1])
                let here = opened[1].controller.controls()?.command(target.id)?.checked ?? false
                let others = [opened[0], opened[2]].map { $0.controller.controls()?.command(target.id)?.checked ?? false }
                independent = here && !others.contains(true)
                check(independent, "a key in window 2 of 3: here \(here), others \(others)")
            }
        }
        for wc in opened { close(wc) }
        opened.removeAll()
        return (during, independent)
        }
        let back = until(2) { live() == base }
        check(back, "after closing 3 windows: \(live()), baseline \(base)")
        return ["engines_with_3_open": during.ffi.engines - base.ffi.engines, "independent": independent, "released": back]
    }

    // MARK: Menus, toolbar and keys

    private func menuItem(_ id: String) -> NSMenuItem? {
        AppDelegate.catalogItems(NSApp.mainMenu)[id]
    }

    /// Run a catalog menu item as a click on it would.
    @discardableResult
    private func runMenu(_ id: String) -> Bool {
        guard let item = menuItem(id), let menu = item.menu else {
            failures.append("no menu item for \(id)")
            return false
        }
        menu.update()
        guard item.isEnabled else { return false }
        menu.performActionForItem(at: menu.index(of: item))
        pump()
        return true
    }

    /// Catalog items whose enabled state or checkmark differs from the
    /// chart's control state, after the menus validate.
    private func menuMismatches(_ wc: ChartWindowController) -> [String] {
        guard let s = wc.controller.controls() else { return ["no control state"] }
        for item in NSApp.mainMenu?.items ?? [] { item.submenu?.update() }
        let items = AppDelegate.catalogItems(NSApp.mainMenu)
        return Catalog.commands.compactMap { c in
            guard let item = items[c.id], let st = s.command(c.id) else { return nil }
            let checked = item.state == .on
            return item.isEnabled == st.enabled && checked == st.checked
                ? nil : "\(c.id) enabled \(item.isEnabled)/\(st.enabled) checked \(checked)/\(st.checked)"
        }
    }

    private func menusAndKeys() -> [String: Any] {
        var out: [String: Any] = [:]
        let items = AppDelegate.catalogItems(NSApp.mainMenu)
        let missing = Catalog.commands.map(\.id).filter { items[$0] == nil }
        check(missing.isEmpty, "menu items missing: \(missing)")
        let wrongKeys = Catalog.commands.compactMap { c -> String? in
            guard let item = items[c.id] else { return nil }
            let want = AppDelegate.keyEquivalent(c.shortcut)
            let mask = item.keyEquivalentModifierMask.intersection([.command, .shift, .option])
            var wantMask: NSEvent.ModifierFlags = []
            if c.shortcut?.command == true { wantMask.insert(.command) }
            if c.shortcut?.shift == true { wantMask.insert(.shift) }
            if c.shortcut?.alt == true { wantMask.insert(.option) }
            return item.keyEquivalent == want && (want.isEmpty || mask == wantMask) ? nil : c.id
        }
        check(wrongKeys.isEmpty, "menu key equivalents differ from the catalog: \(wrongKeys)")
        out["menu_items"] = items.count
        out["catalog_commands"] = Catalog.commands.count

        guard let wc = open() else { return out }
        defer { close(wc) }
        let chart = wc.chart
        check(chart.hasKeyboardFocus, "the chart is not first responder in a new window")
        let initial = menuMismatches(wc)
        check(initial.isEmpty, "menu validation (new window): \(initial)")

        // Toolbar: every control refuses first responder.
        let takers = wc.toolbarControls.filter { !$0.refusesFirstResponder }.map { $0.identifier?.rawValue ?? "\(type(of: $0))" }
        check(wc.toolbarControls.count >= 9, "toolbar has \(wc.toolbarControls.count) controls")
        check(takers.isEmpty, "toolbar controls that take focus: \(takers)")

        // A stroke with a menu item, a toolbar popup and a toolbar button
        // in the middle of it.
        runMenu("pen.pen")
        let s0 = wc.controller.controls()
        let strokes0 = wc.controller.state()?.inkStrokes ?? 0
        let color = Catalog.radio("color").first { !(s0?.command($0.id)?.checked ?? true) }
        let widths = Catalog.radio("width")
        let widthIndex = widths.firstIndex { !(s0?.command($0.id)?.checked ?? true) }
        mouse(.leftMouseDown, CGPoint(x: 300, y: 260), wc)
        mouse(.leftMouseDragged, CGPoint(x: 330, y: 270), wc)
        pump()
        let menuRan = color.map { runMenu($0.id) } ?? false
        var popupRan = false
        if let p = wc.widthPopup, let i = widthIndex {
            p.selectItem(at: i)
            popupRan = p.sendAction(p.action, to: p.target)
        }
        if let b = wc.zoomInButton {
            b.performClick(nil)
        }
        pump()
        mouse(.leftMouseDragged, CGPoint(x: 360, y: 285), wc)
        mouse(.leftMouseDragged, CGPoint(x: 390, y: 300), wc)
        mouse(.leftMouseUp, CGPoint(x: 390, y: 300), wc)
        settle(wc)
        let s1 = wc.controller.controls()
        let st1 = wc.controller.state()
        check(menuRan, "the colour menu item did not run mid-stroke")
        check(popupRan, "the width popup did not send its action mid-stroke")
        check(st1?.inkStrokes == strokes0 + 1, "stroke with mid-stroke controls: \(st1?.inkStrokes ?? 0) strokes (was \(strokes0))")
        check(st1?.activePointers == 0, "a pointer is still down after the stroke")
        if let color { check(s1?.command(color.id)?.checked == true, "colour \(color.id) not selected after its menu item") }
        if let i = widthIndex { check(s1?.command(widths[i].id)?.checked == true, "width \(widths[i].id) not selected after the popup") }
        check((s1?.zoomPercent ?? 0) > (s0?.zoomPercent ?? 0), "zoom-in button: zoom \(s1?.zoomPercent ?? 0) (was \(s0?.zoomPercent ?? 0))")
        check(chart.hasKeyboardFocus, "the chart lost first responder to a toolbar control")
        check(wc.zoomLabel?.stringValue == "\(wc.controller.zoomPercent)%", "zoom readout \(wc.zoomLabel?.stringValue ?? "-") vs \(wc.controller.zoomPercent)%")
        let toolIndex = Catalog.radio("tool").firstIndex { $0.id == "pen.pen" }
        check(wc.toolControl?.selectedSegment == toolIndex, "tool segment \(wc.toolControl?.selectedSegment ?? -1) is not the pen")
        if let color {
            check(wc.colorPopup?.selectedItem?.representedObject as? String == color.id, "colour popup does not show \(color.id)")
        }
        let afterStroke = menuMismatches(wc)
        check(afterStroke.isEmpty, "menu validation (after the stroke): \(afterStroke)")
        // Undo and redo from the toolbar.
        wc.undoButton?.performClick(nil)
        pump()
        let undone = wc.controller.state()?.inkStrokes == strokes0
        wc.redoButton?.performClick(nil)
        pump()
        let redone = wc.controller.state()?.inkStrokes == strokes0 + 1
        check(undone && redone, "toolbar undo/redo: undone \(undone), redone \(redone)")
        check(chart.hasKeyboardFocus, "the chart lost first responder to undo/redo")
        out["stroke"] = [
            "menu_mid_stroke": menuRan, "popup_mid_stroke": popupRan, "strokes": st1?.inkStrokes ?? 0,
            "zoom_percent": s1?.zoomPercent ?? 0, "undo_redo": undone && redone,
        ]
        runMenu("view.zoom-actual")
        settle(wc)

        // First-responder key routing: a plain shortcut reaches the chart
        // only while it is first responder.
        let colors = Catalog.radio("color").filter { $0.shortcut != nil }
        if let target = colors.first(where: { !(wc.controller.controls()?.command($0.id)?.checked ?? true) }),
           let s = target.shortcut, let window = wc.window {
            window.makeFirstResponder(nil)
            key(s.key, [], wc)
            let without = wc.controller.controls()?.command(target.id)?.checked ?? false
            check(!without, "key \(s.key) changed the colour while the chart was not first responder")
            window.makeFirstResponder(chart)
            key(s.key, [], wc)
            let with = wc.controller.controls()?.command(target.id)?.checked ?? false
            check(with, "key \(s.key) did not change the colour with the chart first responder")
            out["first_responder_routing"] = ["without_focus_ran": without, "with_focus_ran": with]
        } else {
            failures.append("no colour shortcut to route")
        }

        // Cmd+] goes through the menu (Navigate > Next).
        let card0 = wc.controller.controls()?.card
        key("]", [.command], wc)
        settle(wc)
        let card1 = wc.controller.controls()?.card
        check(card0 != nil && card1 != card0, "Cmd+] left the card at \(card1 ?? "-")")
        out["cmd_bracket"] = ["from": card0 ?? "-", "to": card1 ?? "-"]

        // The text card takes typing and Cmd+Z; the ink is untouched.
        runMenu(Catalog.cardCommand("text"))
        settle(wc)
        let inkBefore = wc.controller.state().map { ($0.inkStrokes, $0.canUndo, $0.canRedo) }
        if let block = chart.accessTree.nodes.first(where: { $0.role == .textInput }) {
            chart.performAccess(id: block.id, action: .focus)
            pump()
            check(wc.controller.textFocused, "the text block did not take focus")
            let v0 = chart.accessTree.nodes.first { $0.id == block.id }?.value
            key("x", [], wc)
            let v1 = chart.accessTree.nodes.first { $0.id == block.id }?.value
            check(v1 != v0, "typing x did not change the text block")
            check(wc.controller.takesShortcut("z", shift: false, alt: false, command: true), "the focused text does not take Cmd+Z")
            key("z", [.command], wc)
            let v2 = chart.accessTree.nodes.first { $0.id == block.id }?.value
            check(v2 == v0, "Cmd+Z did not restore the text block")
            check(!wc.controller.takesShortcut("Tab", shift: false, alt: false, command: false), "the text card takes Tab")
            key("\u{1b}", [], wc)
            if wc.controller.textFocused { mouse(.leftMouseDown, CGPoint(x: 8, y: 8), wc); mouse(.leftMouseUp, CGPoint(x: 8, y: 8), wc) }
            settle(wc)
            let inkAfter = wc.controller.state().map { ($0.inkStrokes, $0.canUndo, $0.canRedo) }
            check(inkBefore.map { "\($0)" } == inkAfter.map { "\($0)" }, "the text card's keys changed the ink: \(String(describing: inkBefore)) -> \(String(describing: inkAfter))")
            out["text_card"] = ["typed": v1 != v0, "cmd_z_restored": v2 == v0]
        } else {
            failures.append("no text input in the access tree")
        }
        check(!wc.controller.takesShortcut("Tab", shift: false, alt: false, command: false), "the area takes Tab")

        // The open print preview takes plain keys; Cmd+P closes it.
        runMenu("view.print-preview")
        settle(wc)
        check(wc.controller.previewOpen, "View > Print Preview did not open the preview")
        let before = wc.controller.controls()
        check(wc.controller.takesShortcut("2", shift: false, alt: false, command: false), "the preview does not take plain keys")
        key("2", [], wc)
        let after = wc.controller.controls()
        check(before?.color == after?.color && wc.controller.previewOpen, "a plain key in the preview reached the ink or closed it")
        key("p", [.command], wc)
        settle(wc)
        check(!wc.controller.previewOpen, "Cmd+P did not close the preview")
        out["preview"] = ["plain_key_kept": before?.color == after?.color]
        let final = menuMismatches(wc)
        check(final.isEmpty, "menu validation (end): \(final)")
        return out
    }

    // MARK: Accessibility

    private static func role(_ r: AccessRole) -> NSAccessibility.Role {
        switch r {
        case .document, .group: .group
        case .heading: NSAccessibility.Role(rawValue: "AXHeading")
        case .staticText: .staticText
        case .button: .button
        case .image, .figure: .image
        case .textInput: .textArea
        }
    }

    private func frames(_ chart: ChartNSView) -> [UInt64: NSRect] {
        var out: [UInt64: NSRect] = [:]
        for n in chart.accessTree.nodes where n.parent != nil {
            if let e = chart.accessibilityElement(for: n.id) as? NSAccessibilityElement { out[n.id] = e.accessibilityFrame() }
        }
        return out
    }

    private func accessibility() -> [String: Any] {
        var out: [String: Any] = [:]
        guard let wc = open(.followView, size: CGSize(width: 900, height: 700)), let window = wc.window else { return out }
        defer { close(wc) }
        let chart = wc.chart
        settle(wc)
        let kids = chart.accessibilityChildren() ?? []
        check(!kids.isEmpty, "the chart has no accessibility children")
        check(chart.accessibilityRole() == .group && chart.accessibilityRoleDescription() == "document", "the chart's role is \(String(describing: chart.accessibilityRole()))")
        let tree = chart.accessTree
        let viewScreen = window.convertToScreen(chart.convert(chart.bounds, to: nil))
        var roleBad: [String] = []
        var frameBad: [String] = []
        var outside: [String] = []
        var visible = 0
        let byId = Dictionary(tree.nodes.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        let f0 = frames(chart)
        for n in tree.nodes where n.parent != nil {
            guard let e = chart.accessibilityElement(for: n.id) as? NSAccessibilityElement else {
                roleBad.append("\(n.id): no element")
                continue
            }
            if e.accessibilityRole() != Self.role(n.role) { roleBad.append("\(n.id) \(n.role)") }
            let f = f0[n.id] ?? .zero
            let expect = window.convertToScreen(chart.convert(CGRect(x: n.bounds.x, y: n.bounds.y, width: n.bounds.width, height: n.bounds.height), to: nil))
            if f.width <= 0 || f.height <= 0 || abs(f.minX - expect.minX) > 0.5 || abs(f.minY - expect.minY) > 0.5 {
                frameBad.append("\(n.id)")
            }
            if viewScreen.intersects(f) { visible += 1 }
            // A word lies inside its line.
            if n.role == .button, let p = n.parent, let line = f0[p], byId[p]?.role == .group,
               !line.insetBy(dx: -1, dy: -1).contains(f) {
                outside.append("\(n.id)")
            }
        }
        check(roleBad.isEmpty, "accessibility roles: \(roleBad.prefix(10))")
        check(frameBad.isEmpty, "accessibility frames: \(frameBad.prefix(10))")
        check(outside.isEmpty, "words outside their line: \(outside.prefix(10))")
        check(visible > 0, "no element frame inside the window")
        out["nodes"] = tree.nodes.count
        out["visible"] = visible

        // AXPress on a word selects it.
        let word = tree.nodes.first { $0.role == .button && $0.actions.contains(.click) && viewScreen.intersects(f0[$0.id] ?? .zero) }
        if let word, let e = chart.accessibilityElement(for: word.id) as? NSAccessibilityElement {
            let pressed = e.accessibilityPerformPress()
            settle(wc)
            let selected = chart.accessTree.nodes.first { $0.id == word.id }?.selected ?? false
            check(pressed && selected, "AXPress on \(word.label): pressed \(pressed), selected \(selected)")
            out["press"] = ["word": word.label, "selected": selected]
        } else {
            failures.append("no clickable word on screen")
        }

        // The staff's description; the text area's value and range.
        if let staff = tree.nodes.first(where: { $0.role == .figure && !$0.description.isEmpty }),
           let e = chart.accessibilityElement(for: staff.id) as? NSAccessibilityElement {
            let label = e.accessibilityLabel() ?? ""
            check(label.contains(staff.description) && e.accessibilityRole() == .image, "figure \(staff.id): label \(label)")
            out["image_description"] = label
        } else {
            failures.append("no described figure")
        }
        if let text = tree.nodes.first(where: { $0.role == .textInput }),
           let e = chart.accessibilityElement(for: text.id) as? NSAccessibilityElement {
            let value = e.accessibilityValue() as? String
            let range = e.accessibilitySelectedTextRange()
            check(value == text.value, "text area value \(value ?? "nil") vs \(text.value ?? "nil")")
            check(range.location == Int(text.selectionStart) && range.length == Int(text.selectionLength), "text area range \(range)")
            out["text_area"] = ["value_chars": (value ?? "").utf16.count, "selection": [range.location, range.length]]
        } else {
            failures.append("no text area element")
        }

        // AXIncrement zooms (frames scale), AXDecrement zooms back.
        let z0 = wc.controller.controls()?.zoomPercent ?? 0
        let w0 = word.flatMap { frames(chart)[$0.id] }
        let inc = chart.accessibilityPerformIncrement()
        settle(wc)
        let z1 = wc.controller.controls()?.zoomPercent ?? 0
        let w1 = word.flatMap { frames(chart)[$0.id] }
        var scaled = false
        if let w0, let w1, z0 > 0 {
            let want = w0.width * z1 / z0
            scaled = abs(w1.width - want) <= max(1, want * 0.03)
        }
        check(inc && z1 > z0, "AXIncrement: zoom \(z0) -> \(z1)")
        check(scaled, "AXIncrement: word width \(w0?.width ?? 0) -> \(w1?.width ?? 0) at zoom \(z0) -> \(z1)")
        let dec = chart.accessibilityPerformDecrement()
        settle(wc)
        let z2 = wc.controller.controls()?.zoomPercent ?? 0
        check(dec && z2 < z1, "AXDecrement: zoom \(z1) -> \(z2)")
        out["zoom"] = ["before": z0, "increment": z1, "decrement": z2, "frames_scaled": scaled]

        // A pan moves every frame by the same amount.
        let p0 = frames(chart)
        wc.controller.scroll(dx: 0, dy: 60, time: Self.now())
        settle(wc)
        let p1 = frames(chart)
        var deltas = Set<String>()
        for (id, a) in p0 {
            guard let b = p1[id] else { continue }
            // + 0 turns -0.0 into 0.0 so equal deltas print the same.
            let d = [b.minX - a.minX, b.minY - a.minY, b.width - a.width, b.height - a.height].map { ($0 * 10).rounded() / 10 + 0 }
            deltas.insert(d.map { String(format: "%.1f", $0) }.joined(separator: ","))
        }
        let moved = deltas.count == 1 && deltas.first != "0.0,0.0,0.0,0.0"
        check(moved, "pan: frame deltas \(Array(deltas).prefix(5))")
        out["pan_deltas"] = Array(Array(deltas).prefix(3))

        // A narrow window re-wraps: more lines, words inside the view.
        let layouts0 = wc.controller.state()?.layouts ?? 0
        let lines0 = chart.accessTree.nodes.filter { (10_000..<100_000).contains($0.id) }.count
        window.setContentSize(NSSize(width: 520, height: 700))
        settle(wc)
        let layouts1 = wc.controller.state()?.layouts ?? 0
        let lines1 = chart.accessTree.nodes.filter { (10_000..<100_000).contains($0.id) }.count
        let narrow = window.convertToScreen(chart.convert(chart.bounds, to: nil))
        let f2 = frames(chart)
        let spill = chart.accessTree.nodes.filter { n in
            guard n.role == .button, let f = f2[n.id], f.maxY > narrow.minY, f.minY < narrow.maxY else { return false }
            return f.minX < narrow.minX - 0.5 || f.maxX > narrow.maxX + 0.5
        }.count
        check(layouts1 > layouts0 && lines1 > lines0, "rewrap: layouts \(layouts0) -> \(layouts1), lines \(lines0) -> \(lines1)")
        check(spill == 0, "rewrap: \(spill) words outside the narrow view")
        out["rewrap"] = ["lines": [lines0, lines1], "layouts": [layouts0, layouts1], "words_outside": spill]

        // Notifications: posted, and never while an animation ran.
        chart.flushAccessibility()
        let notes = chart.accessibilityNotifications
        check((notes[NSAccessibility.Notification.layoutChanged.rawValue] ?? 0) > 0, "no layoutChanged notification")
        check(chart.accessibilityNotificationsWhileAnimating == 0, "\(chart.accessibilityNotificationsWhileAnimating) notifications during an animation")
        // Focus a text block: focusedUIElementChanged follows.
        if let text = chart.accessTree.nodes.first(where: { $0.role == .textInput }),
           let e = chart.accessibilityElement(for: text.id) as? NSAccessibilityElement {
            e.setAccessibilityFocused(true)
            settle(wc)
            chart.flushAccessibility()
            let focused = chart.accessibilityNotifications[NSAccessibility.Notification.focusedUIElementChanged.rawValue] ?? 0
            check(focused > 0, "no focusedUIElementChanged after focusing a text block")
            check((chart.accessibilityFocusedUIElement as? NSAccessibilityElement) === e, "the focused element is not the text block")
        }
        check(chart.accessibilityNotificationsWhileAnimating == 0, "notifications during an animation")
        out["notifications"] = chart.accessibilityNotifications
        out["notifications_while_animating"] = chart.accessibilityNotificationsWhileAnimating
        return out
    }

    // MARK: Display change and resize

    private static func pixels(_ image: CGImage?) -> Data? {
        guard let image, let data = image.dataProvider?.data else { return nil }
        return (data as Data) + Data("\(image.width)x\(image.height)/\(image.bytesPerRow)".utf8)
    }

    private func display() -> [String: Any] {
        var out: [String: Any] = [:]
        guard let wc = open(.macWindow, size: CGSize(width: 900, height: 700)), let window = wc.window else { return out }
        defer { close(wc) }
        let chart = wc.chart
        settle(wc)
        let backing = Double(window.backingScaleFactor)
        out["backing_scale"] = backing
        var rows: [[String: Any]] = []
        for scale in [1.0, 1.25, 2.0, backing] {
            let shown = chart.framesShown
            if scale == backing {
                chart.viewDidChangeBackingProperties()
            } else {
                wc.controller.resize(chart.bounds.size, scale: scale)
            }
            let drew = until(2) { chart.framesShown > shown }
            let got = Self.pixels(wc.controller.currentImage())
            var same = false
            if let fresh = try? ChartController(page: .macWindow, size: chart.bounds.size, scale: scale) {
                same = got != nil && got == Self.pixels(fresh.currentImage())
            }
            let st = wc.controller.state()
            check(drew, "scale \(scale): no frame shown")
            check(same, "scale \(scale): pixels differ from a fresh controller")
            check(st?.deviceScale == scale, "scale \(scale): engine at \(st?.deviceScale ?? 0)")
            rows.append(["scale": scale, "frame": drew, "pixels_identical": same, "pixel_width": st?.pixelWidth ?? 0])
        }
        out["scales"] = rows

        // Live resize: each step re-renders at the new size.
        var steps: [[String: Any]] = []
        for size in [NSSize(width: 800, height: 600), NSSize(width: 640, height: 520), NSSize(width: 1100, height: 820), NSSize(width: 900, height: 700)] {
            let shown = chart.framesShown
            let t = Self.now()
            window.setContentSize(size)
            let drew = until(2) { chart.framesShown > shown }
            let ms = (Self.now() - t) * 1000
            let st = wc.controller.state()
            // AppKit keeps the window on screen, so a small display can
            // cap the requested height: the engine must match the view.
            let view = chart.bounds.size
            let ok = drew && view.width == size.width && st?.viewWidth == Double(view.width)
                && st?.viewHeight == Double(view.height)
                && st?.pixelWidth == UInt32((Double(view.width) * backing).rounded())
                && st?.pixelHeight == UInt32((Double(view.height) * backing).rounded())
            check(ok, "resize to \(size): frame \(drew), view \(view.width)x\(view.height), engine \(st?.viewWidth ?? 0)x\(st?.viewHeight ?? 0) px \(st?.pixelWidth ?? 0)x\(st?.pixelHeight ?? 0)")
            steps.append(["size": [size.width, size.height], "view": [view.width, view.height], "ok": ok, "ms": Self.round(ms)])
        }
        out["resize"] = steps
        return out
    }

    // MARK: Timing

    private func timing() -> [String: Any] {
        var out: [String: Any] = [:]
        guard let wc = open() else { return out }
        defer { close(wc) }
        let chart = wc.chart
        settle(wc)
        var frameTimes: [Double] = []
        var tickFrames = 0
        var lastTick = chart.lastTickStart
        let previous = chart.onFrameShown
        chart.onFrameShown = {
            previous()
            if chart.lastTickStart > lastTick {
                lastTick = chart.lastTickStart
                frameTimes.append((Self.now() - lastTick) * 1000)
                tickFrames += 1
            }
        }
        defer { chart.onFrameShown = previous }

        // Input latency over a pen stroke: injection to the frame shown.
        runMenu("pen.pen")
        settle(wc)
        var latency: [Double] = []
        var missed = 0
        for i in 0..<40 {
            let p = CGPoint(x: 200 + Double(i) * 8, y: 300 + 40 * sin(Double(i) / 5))
            let shown = chart.framesShown
            let t = Self.now()
            mouse(i == 0 ? .leftMouseDown : .leftMouseDragged, p, wc)
            if until(0.5, { chart.framesShown > shown }) {
                let ms = (Self.now() - t) * 1000
                latency.append(ms)
                frameTimes.append(ms)
            } else {
                missed += 1
            }
            pump(0.008)
        }
        mouse(.leftMouseUp, CGPoint(x: 520, y: 300), wc)
        settle(wc)
        check(missed == 0, "\(missed) of 40 stroke inputs showed no frame within 0.5 s")
        let first = latency.first ?? .nan
        let steady = Self.median(Array(latency.dropFirst()))

        // Animation frames: eased zoom and pan.
        for k in ["z", "z", "+", "0"] {
            key(k, [], wc)
            settle(wc)
        }
        check(tickFrames > 0, "no display-link frames during the zoom animations")

        // Idle: nothing for 2 s.
        settle(wc)
        let ticks = chart.ticks
        let frames = chart.framesShown
        pump(2)
        let idleTicks = chart.ticks - ticks
        let idleFrames = chart.framesShown - frames
        check(idleTicks == 0 && idleFrames == 0, "idle 2 s: \(idleTicks) ticks, \(idleFrames) frames")

        out["frame_ms"] = [
            "count": frameTimes.count,
            "tick_frames": tickFrames,
            "median": budget("frame median", Self.median(frameTimes), max: 33),
            "p95": budget("frame p95", Self.percentile(frameTimes, 0.95), max: 66),
            "p99": budget("frame p99", Self.percentile(frameTimes, 0.99), max: 120),
        ]
        out["latency_ms"] = [
            "first": budget("latency first", first, max: 120),
            "steady": budget("latency steady", steady, max: 50),
            "samples": latency.count,
        ]
        out["idle_2s"] = ["ticks": idleTicks, "frames": idleFrames]
        // Report only: the engine's own draw time and work counters.
        out["drawing"] = Self.json(wc.controller.workSummary())
        out["backing_scale"] = Double(wc.window?.backingScaleFactor ?? 0)
        return out
    }
}
