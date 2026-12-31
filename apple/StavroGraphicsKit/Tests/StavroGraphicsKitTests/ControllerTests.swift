import CoreGraphics
import QuartzCore
import XCTest
#if os(iOS)
import UIKit
#endif
@testable import StavroGraphicsKit

/// Runs the real engine (Rust + Skia from the XCFramework) through the
/// shared controller, without a window.
@MainActor
final class ControllerTests: XCTestCase {
    func testLinkedEngineReportsItsFonts() throws {
        XCTAssertFalse(libraryVersion().isEmpty)
        let fonts = try bundledFonts()
        XCTAssertTrue(fonts.contains { $0.family == "Bravura" }, "\(fonts)")
    }

    func testRendersAFrameAtTheBackingScale() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 400, height: 300), scale: 2)
        let image = try XCTUnwrap(c.currentImage())
        XCTAssertEqual(image.width, 800)
        XCTAssertEqual(image.height, 600)
        // Top-left pixel is the desk background (226, 224, 220), not the page.
        let frame = try c.engine.render()
        XCTAssertEqual(Array(frame.rgba.prefix(4)), [226, 224, 220, 255])
        c.resize(CGSize(width: 400, height: 300), scale: 1)
        XCTAssertEqual(c.currentImage()?.width, 400)
    }

    func testRepaintAndFramesFollowTheEngine() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 600, height: 500), scale: 1)
        var repaints = 0, starts = 0, stops = 0
        c.onNeedsDisplay = { repaints += 1 }
        c.onFramesNeeded = { $0 ? (starts += 1) : (stops += 1) }
        _ = c.currentImage()
        c.toggleZoom()
        XCTAssertEqual(c.state()?.zoom, 1.25)
        XCTAssertEqual(repaints, 1)
        XCTAssertEqual(starts, 0, "Z is instant: no display link")
        // Click the first lyric element: a word gets selected and fades in.
        let lyric = try XCTUnwrap(c.textElements().first { $0.role == .lyric && $0.visible })
        let t0 = ChartController.now()
        let r = c.click(at: CGPoint(x: lyric.bounds.x + 4, y: lyric.bounds.y + lyric.bounds.height / 2), time: t0)
        XCTAssertTrue(r.handled)
        XCTAssertTrue(r.wantsFrame)
        XCTAssertEqual(starts, 1)
        var t = t0
        for _ in 0..<60 where c.pacer.running {
            t += 1.0 / 60
            c.tick(time: t)
        }
        XCTAssertEqual(stops, 1, "the link stops once the fade settles")
        XCTAssertFalse(c.pacer.running)
        XCTAssertNotNil(c.state()?.selectedWord)
    }

    func testPinchStepsReachTheEngineInOrder() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 600, height: 500), scale: 1)
        var tracker = PinchTracker()
        tracker.began(scale: 1)
        let steps = [1.1, 1.21, 1.331].enumerated().compactMap { i, s in
            tracker.changed(scale: s, x: 300, y: 250, time: Double(i) / 60)
        }
        let r = c.zoom(steps)
        // M3: each sample eases over 200 ms about its own focal point.
        XCTAssertTrue(r.wantsFrame)
        c.tick(time: 2.0 / 60 + 0.1)
        let mid = try XCTUnwrap(c.state()?.zoom)
        XCTAssertGreaterThan(mid, 1)
        XCTAssertLessThan(mid, 1.331)
        c.tick(time: 2.0 / 60 + 0.2)
        XCTAssertEqual(try XCTUnwrap(c.state()?.zoom), 1.331, accuracy: 1e-12)
        XCTAssertFalse(c.pacer.running)
    }

    func testPathsCheckPassesThroughTheEngine() throws {
        let report = try PathsCheck.run()
        let json = try JSONSerialization.jsonObject(with: Data(report.utf8)) as? [String: Any]
        XCTAssertEqual(json?["pass"] as? Bool, true)
        let glyphs = try XCTUnwrap(json?["m0_glyphs"] as? [String: Any])
        XCTAssertEqual(glyphs["suffix_identical"] as? Bool, true)
    }

    func testImagesCheckPassesThroughTheEngine() throws {
        let report = try ImagesCheck.run()
        let json = try JSONSerialization.jsonObject(with: Data(report.utf8)) as? [String: Any]
        XCTAssertEqual(json?["pass"] as? Bool, true)
        let moving = try XCTUnwrap(json?["moving"] as? [String: Any])
        XCTAssertEqual(moving["page_renders_while_moving"] as? Int, 0)
    }

    func testNestedCheckPassesThroughTheEngine() throws {
        let report = try NestedCheck.run()
        let json = try JSONSerialization.jsonObject(with: Data(report.utf8)) as? [String: Any]
        XCTAssertEqual(json?["pass"] as? Bool, true)
        let move = try XCTUnwrap(json?["parent_move"] as? [String: Any])
        XCTAssertEqual(move["ops_changed"] as? Int, 1)
    }

    func testCurlCheckPassesThroughTheEngine() throws {
        let report = try CurlCheck.run()
        let json = try JSONSerialization.jsonObject(with: Data(report.utf8)) as? [String: Any]
        XCTAssertEqual(json?["pass"] as? Bool, true)
        let reuse = try XCTUnwrap(json?["reuse"] as? [String: Any])
        XCTAssertEqual(reuse["page_renders_during_turns"] as? Int, 0)
    }

    func testTextCheckPassesThroughTheEngine() throws {
        let report = try TextCheck.run()
        let json = try JSONSerialization.jsonObject(with: Data(report.utf8)) as? [String: Any]
        XCTAssertEqual(json?["pass"] as? Bool, true)
        let idle = try XCTUnwrap(json?["idle"] as? [String: Any])
        XCTAssertEqual(idle["frames_requested_idle_2s"] as? Int, 0)
    }

    func testTextKeyFollowsTheSharedRules() {
        func p(_ name: String?, _ chars: String, shift: Bool = false, alt: Bool = false,
               command: Bool = false, control: Bool = false, rep: Bool = false) -> TextKey.Press? {
            TextKey.press(name: name, characters: chars, unmodified: chars.lowercased(), shift: shift, alt: alt,
                          command: command, control: control, isRepeat: rep)
        }
        XCTAssertEqual(p("ArrowLeft", ""), TextKey.Press(key: "ArrowLeft"))
        XCTAssertEqual(p("ArrowDown", "", shift: true), TextKey.Press(key: "ArrowDown", shift: true))
        XCTAssertEqual(p("Backspace", "", rep: true), TextKey.Press(key: "Backspace"))
        XCTAssertNil(p("Enter", "", rep: true))
        XCTAssertNil(p("Unknown", ""))
        XCTAssertEqual(p(nil, "P", shift: true), TextKey.Press(key: "P"))
        XCTAssertEqual(p(nil, "Z", shift: true, command: true), TextKey.Press(key: "z", shift: true, command: true))
        XCTAssertEqual(p(nil, " "), TextKey.Press(key: " "))
        XCTAssertNil(p(nil, "a", rep: true))
        XCTAssertNil(p(nil, "a", control: true))
        XCTAssertNil(p(nil, "\u{1b}"))
    }

    /// The text card through the controller as the views drive it: 8, a
    /// click on the probe, text keys (an ink-shortcut letter types), Cmd+Z,
    /// Shift+click across the right-to-left block, Escape.
    func testTextCardThroughTheController() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 900, height: 700), scale: 2)
        func summary() throws -> [String: Any] {
            try XCTUnwrap(JSONSerialization.jsonObject(with: Data(c.textSummary().utf8)) as? [String: Any])
        }
        func mouse(_ at: [Double], _ phase: PointerPhase, _ t: Double, shift: Bool = false) -> PointerSample {
            PointerSample(id: 0, kind: .mouse, phase: phase, x: at[0], y: at[1], time: t, pressure: nil,
                          altitude: nil, azimuth: nil, eraser: false, shift: shift)
        }
        var t = 1.0
        c.key("8", time: t)
        for _ in 0..<120 {
            t += 1.0 / 60
            if !c.engine.frame(time: t).wantsFrame { break }
        }
        let s0 = try summary()
        XCTAssertEqual(s0["shown"] as? Bool, true)
        let probes = try XCTUnwrap(s0["probes"] as? [String: Any])
        let click = try XCTUnwrap(probes["click"] as? [String: Any])
        let at = try XCTUnwrap(click["at"] as? [Double])
        c.pointer([mouse(at, .down, t)])
        c.pointer([mouse(at, .up, t + 0.02)])
        XCTAssertTrue(c.textFocused)
        let s1 = try summary()
        XCTAssertEqual((s1["caret"] as? [Any])?.first as? Int, click["offset"] as? Int)
        let before = try XCTUnwrap((s1["texts"] as? [String])?.first)
        let tool = c.state()?.tool
        t += 0.1
        XCTAssertTrue(c.textKey(TextKey.Press(key: "p"), time: t).handled)
        XCTAssertEqual((try summary()["texts"] as? [String])?.first?.count, before.count + 1)
        XCTAssertEqual(c.state()?.tool, tool)
        t += 0.1
        c.textKey(TextKey.Press(key: "z", command: true), time: t)
        XCTAssertEqual((try summary()["texts"] as? [String])?.first, before)
        let from = try XCTUnwrap(probes["drag_from"] as? [String: Any])
        let to = try XCTUnwrap(probes["drag_to"] as? [String: Any])
        let a = try XCTUnwrap(from["offset"] as? Int), b = try XCTUnwrap(to["offset"] as? Int)
        let fromAt = try XCTUnwrap(from["at"] as? [Double]), toAt = try XCTUnwrap(to["at"] as? [Double])
        t += 0.1
        c.pointer([mouse(fromAt, .down, t)])
        c.pointer([mouse(fromAt, .up, t + 0.02)])
        t += 0.1
        c.pointer([mouse(toAt, .down, t, shift: true)])
        c.pointer([mouse(toAt, .up, t + 0.02, shift: true)])
        let s2 = try summary()
        XCTAssertEqual(s2["focus"] as? Int, 1)
        XCTAssertEqual(s2["selection"] as? [Int], [min(a, b), max(a, b)])
        t += 0.1
        c.textKey(TextKey.Press(key: "Escape"), time: t)
        XCTAssertFalse(c.textFocused)
    }

    /// A controller whose text card is open with the caret in its first
    /// block, and the time after that.
    private func editingText() throws -> (ChartController, Double) {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 900, height: 700), scale: 2)
        var t = 1.0
        c.key("8", time: t)
        for _ in 0..<120 {
            t += 1.0 / 60
            if !c.engine.frame(time: t).wantsFrame { break }
        }
        let summary = try XCTUnwrap(
            JSONSerialization.jsonObject(with: Data(c.textSummary().utf8)) as? [String: Any]
        )
        let click = try XCTUnwrap((summary["probes"] as? [String: Any])?["click"] as? [String: Any])
        let at = try XCTUnwrap(click["at"] as? [Double])
        for (phase, dt) in [(PointerPhase.down, 0.0), (.up, 0.02)] {
            c.pointer([PointerSample(id: 0, kind: .mouse, phase: phase, x: at[0], y: at[1], time: t + dt,
                                     pressure: nil, altitude: nil, azimuth: nil, eraser: false)])
        }
        return (c, t + 0.1)
    }

    /// Composition through the controller: marked text replaces itself, the
    /// final text replaces it, one undo takes it back, and offsets are
    /// UTF-16 units.
    func testCompositionThroughTheController() throws {
        let idle = try ChartController(page: .macWindow, size: CGSize(width: 400, height: 300), scale: 1)
        XCTAssertNil(idle.textInput(), "no text target outside the text card")
        XCTAssertFalse(idle.textCommit("a", time: 1).handled)

        let (c, start) = try editingText()
        var t = start
        let before = try XCTUnwrap(c.textInput())
        XCTAssertNil(before.marked)
        XCTAssertEqual(before.selection, TextSpan(start: before.caret, length: 0))
        let at = Int(before.caret)
        for composed in ["\u{1112}", "\u{D558}", "\u{D55C}"] {
            t += 0.1
            c.textPreedit(composed, selected: NSRange(location: 1, length: 0), time: t)
            let s = try XCTUnwrap(c.textInput())
            XCTAssertEqual(s.marked?.range, NSRange(location: at, length: 1))
            XCTAssertEqual(s.text(in: NSRange(location: at, length: 1)), composed)
            XCTAssertEqual(s.value.utf16.count, before.value.utf16.count + 1)
        }
        XCTAssertFalse(c.textBoxes(NSRange(location: at, length: 1)).isEmpty)
        t += 0.1
        c.textCommit("\u{D55C}", time: t)
        let after = try XCTUnwrap(c.textInput())
        XCTAssertNil(after.marked)
        XCTAssertEqual(Int(after.caret), at + 1)
        // Autocorrect replaces a range.
        t += 0.1
        c.textCommit("ab", replacing: NSRange(location: at, length: 1), time: t)
        XCTAssertEqual(c.textInput()?.text(in: NSRange(location: at, length: 2)), "ab")
        for _ in 0..<2 {
            t += 0.1
            c.textKey(TextKey.Press(key: "z", command: true), time: t)
        }
        XCTAssertEqual(c.textInput()?.value, before.value)
        t += 0.1
        c.textSelect(anchor: 3, caret: 1, time: t)
        XCTAssertEqual(c.textInput()?.selection.range, NSRange(location: 1, length: 2))
        XCTAssertEqual(c.textInput()?.caret, 1)
    }

    #if os(macOS)
    /// The AppKit view as AppKit's text system drives it.
    func testChartViewIsATextInputClient() throws {
        let none = NSRange(location: NSNotFound, length: 0)
        let (c, _) = try editingText()
        let view = ChartNSView(controller: c)
        let before = try XCTUnwrap(c.textInput())
        let at = Int(before.caret)
        XCTAssertFalse(view.hasMarkedText())
        XCTAssertEqual(view.selectedRange(), NSRange(location: at, length: 0))

        view.setMarkedText("\u{D558}", selectedRange: NSRange(location: 1, length: 0), replacementRange: none)
        XCTAssertTrue(view.hasMarkedText())
        XCTAssertEqual(view.markedRange(), NSRange(location: at, length: 1))
        view.insertText(NSAttributedString(string: "\u{D55C}"), replacementRange: none)
        XCTAssertFalse(view.hasMarkedText())
        var actual = none
        let read = view.attributedSubstring(forProposedRange: NSRange(location: at, length: 1), actualRange: &actual)
        XCTAssertEqual(read?.string, "\u{D55C}")
        XCTAssertEqual(actual, NSRange(location: at, length: 1))
        // An accent chosen for a held key replaces the plain letter.
        view.insertText("\u{E9}", replacementRange: NSRange(location: at, length: 1))
        XCTAssertEqual(c.textInput()?.text(in: NSRange(location: at, length: 1)), "\u{E9}")
        // Cancelled, then kept as it stands.
        view.setMarkedText("x", selectedRange: NSRange(location: 1, length: 0), replacementRange: none)
        view.setMarkedText("", selectedRange: NSRange(location: 0, length: 0), replacementRange: none)
        XCTAssertFalse(view.hasMarkedText())
        view.setMarkedText("y", selectedRange: NSRange(location: 1, length: 0), replacementRange: none)
        view.unmarkText()
        XCTAssertFalse(view.hasMarkedText())
        XCTAssertEqual(c.textInput()?.text(in: NSRange(location: at + 1, length: 1)), "y")
        // The chart ending the composition itself leaves nothing marked.
        view.setMarkedText("q", selectedRange: NSRange(location: 1, length: 0), replacementRange: none)
        c.focus(false)
        XCTAssertFalse(view.hasMarkedText())
    }
    #endif

    #if os(iOS)
    /// The text field as UIKit's keyboard drives it.
    func testTextFieldFollowsUIKit() throws {
        let (c, _) = try editingText()
        let field = ChartTextField(controller: c)
        c.onInput = { [weak field] in field?.sync() }
        field.sync()
        let before = try XCTUnwrap(c.textInput())
        let at = Int(before.caret)
        XCTAssertEqual(field.offset(from: field.beginningOfDocument, to: try XCTUnwrap(field.selectedTextRange).start), at)
        field.setMarkedText("\u{D558}", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertNotNil(field.markedTextRange)
        field.insertText("\u{D55C}")
        XCTAssertNil(field.markedTextRange)
        let caret = try XCTUnwrap(field.selectedTextRange).start
        let back = try XCTUnwrap(field.position(from: caret, offset: -1))
        let typed = try XCTUnwrap(field.textRange(from: back, to: caret))
        XCTAssertEqual(field.text(in: typed), "\u{D55C}")
        field.replace(typed, withText: "ab")
        XCTAssertEqual(c.textInput()?.text(in: NSRange(location: at, length: 2)), "ab")
        field.deleteBackward()
        field.deleteBackward()
        XCTAssertEqual(c.textInput()?.value, before.value)
        XCTAssertFalse(field.caretRect(for: field.endOfDocument).isEmpty)
    }
    #endif

    func testViewportCheckPassesThroughTheEngine() throws {
        let report = try ViewportCheck.run()
        let json = try JSONSerialization.jsonObject(with: Data(report.utf8)) as? [String: Any]
        let zooms = try XCTUnwrap(json?["five_zooms"] as? [[String: Any]])
        XCTAssertFalse(zooms.isEmpty)
        for z in zooms { XCTAssertEqual(z["scale"] as? Double, 1.1 * 1.1 * 1.1 * 1.1 * 1.1, "\(z)") }
    }

    /// M3 through the controller: five 10% magnify samples 50 ms apart about
    /// one focal point, display-link ticks at 120 Hz until the pacer stops.
    /// The zoom is exactly 1.1^5, the focal point's document point stays put,
    /// and the link stops on the first tick at or after 200 ms past the last
    /// sample. A wheel notch and an arrow then scroll by eased steps; a
    /// released pan flings and a touch-down catches it.
    func testFiveMagnifySamplesSettleExactly() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 800, height: 600), scale: 1)
        var running = false
        c.onFramesNeeded = { on in running = on }
        func summary() throws -> [String: Any] {
            try XCTUnwrap(JSONSerialization.jsonObject(with: Data(c.viewportSummary().utf8)) as? [String: Any])
        }
        let focal = (x: 400.0, y: 300.0)
        let s0 = try summary()
        let o0 = try XCTUnwrap(s0["offset"] as? [Double])
        let page = ((focal.x - o0[0]) / 1, (focal.y - o0[1]) / 1)
        let t0 = 10.0
        var t = t0
        for i in 0..<5 {
            let at = t0 + Double(i) * 0.05
            while running, t + 1.0 / 120 <= at { t += 1.0 / 120; c.tick(time: t) }
            let step = try XCTUnwrap(Magnify.step(magnification: 0.1, x: focal.x, y: focal.y, time: at))
            c.zoom([step])
        }
        var ticks = 0
        while running, ticks < 1000 { t += 1.0 / 120; c.tick(time: t); ticks += 1 }
        XCTAssertFalse(running)
        let last = t0 + 0.2
        XCTAssertGreaterThanOrEqual(t, last + 0.2 - 1e-9)
        XCTAssertLessThan(t, last + 0.2 + 1.0 / 120 + 1e-9)
        var s = try summary()
        let scale = try XCTUnwrap(s["scale"] as? Double)
        XCTAssertEqual(scale, 1.1 * 1.1 * 1.1 * 1.1 * 1.1, accuracy: 1e-12)
        let o = try XCTUnwrap(s["offset"] as? [Double])
        XCTAssertEqual(o[0] + page.0 * scale, focal.x, accuracy: 2e-3)
        XCTAssertEqual(o[1] + page.1 * scale, focal.y, accuracy: 2e-3)

        // A wheel notch down and an arrow down: two eased 40-point scrolls.
        let notch = try XCTUnwrap(ScrollInput.from(dx: 0, dy: -1, precise: false))
        XCTAssertEqual(notch, .scroll(dx: 0, dy: 40))
        t += 0.01
        c.scrollEvent(notch, time: t)
        c.key(ArrowKey.down, time: t)
        while running, ticks < 2000 { t += 1.0 / 120; c.tick(time: t); ticks += 1 }
        s = try summary()
        let o2 = try XCTUnwrap(s["offset"] as? [Double])
        XCTAssertEqual(o2[1], o[1] - 80, accuracy: 2e-3)
        XCTAssertFalse(running)

        // A released pan flings; a touch-down catches it.
        t += 0.01
        c.pan(dx: 0, dy: -20, time: t)
        c.panEnd(vx: 0, vy: -1500, time: t)
        XCTAssertTrue(running)
        t += 0.1
        c.tick(time: t)
        let moving = try XCTUnwrap((try summary())["offset"] as? [Double])
        c.pointer([PointerSample(id: 5, kind: .touch, phase: .down, x: 100, y: 100, time: t,
                                 pressure: nil, altitude: nil, azimuth: nil, eraser: false)])
        c.pointer([PointerSample(id: 5, kind: .touch, phase: .up, x: 100, y: 100, time: t + 0.05,
                                 pressure: nil, altitude: nil, azimuth: nil, eraser: false)])
        while running, ticks < 3000 { t += 1.0 / 120; c.tick(time: t); ticks += 1 }
        let caught = try XCTUnwrap((try summary())["offset"] as? [Double])
        XCTAssertEqual(caught[1], moving[1], accuracy: 1e-9)
        XCTAssertLessThan(caught[1], o2[1] - 20)
    }

    func testExportWritesThePrintSheet() throws {
        let c = try ChartController(page: .macWindow)
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("stavro-kit-test.pdf")
        let pdf = try c.exportPDF(to: url)
        XCTAssertGreaterThan(pdf.bytes, 1000)
        XCTAssertEqual(try Data(contentsOf: url).prefix(4), Data("%PDF".utf8))
        XCTAssertThrowsError(try c.exportPDF(to: url.appendingPathComponent("under-a-file.pdf")))
    }

    // MARK: M1 pointers and ink

    private func strokes(_ c: ChartController) throws -> [[String: Any]] {
        let json = try JSONSerialization.jsonObject(with: Data(c.engine.inkSummary().utf8)) as? [String: Any]
        return try XCTUnwrap(json?["strokes"] as? [[String: Any]])
    }

    private func line(
        _ id: UInt64, _ kind: PointerKind, from a: CGPoint, to b: CGPoint, t0: Double, pressure: Double? = nil
    ) -> [PointerSample] {
        (0...10).map { i in
            let f = Double(i) / 10
            let phase: PointerPhase = i == 0 ? .down : (i == 10 ? .up : .move)
            return PointerSample(
                id: id, kind: kind, phase: phase, x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f,
                time: t0 + f * 0.1, pressure: pressure.map { $0 * f + 0.1 },
                altitude: pressure == nil ? nil : 1.0, azimuth: pressure == nil ? nil : 0.5, eraser: false
            )
        }
    }

    func testBundledReplayFixturesMatchThroughTheEngine() throws {
        let lines = try ReplayCheck.run()
        XCTAssertEqual(lines.count, 5, "\(lines)")
    }

    func testMotionCheckPassesThroughTheEngine() throws {
        XCTAssertNoThrow(try MotionCheck.run())
    }

    /// M2 overlap through the controller and its frame pacer: five +100
    /// moves 50 ms apart, ticks at 60 Hz until the pacer stops. The sum is
    /// exactly 500 and the display link is released once settled.
    func testOverlappingMovesSettleAndStopFrames() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 800, height: 600), scale: 1)
        var running = false
        var starts = 0
        c.onFramesNeeded = { on in running = on; if on { starts += 1 } }
        let t0 = 10.0
        var t = t0
        var ticks = 0
        for i in 0..<5 {
            let press = t0 + Double(i) * 0.05
            while running, t + 1.0 / 60 <= press { t += 1.0 / 60; c.tick(time: t); ticks += 1 }
            XCTAssertTrue(c.key("m", time: press).handled)
        }
        while running, ticks < 1000 { t += 1.0 / 60; c.tick(time: t); ticks += 1 }
        XCTAssertFalse(running, "frames stop once settled")
        XCTAssertGreaterThanOrEqual(t - t0, 0.4)
        XCTAssertLessThan(t - t0, 0.4 + 1.0 / 60 + 1e-9, "settled on the first frame at or after 400 ms")
        XCTAssertEqual(starts, 1)
        let json = try JSONSerialization.jsonObject(with: Data(c.motionSummary().utf8)) as? [String: Any]
        let position = json?["position"] as? [Double]
        XCTAssertEqual(position, [500, 0], c.motionSummary())
        XCTAssertEqual(json?["active"] as? Int, 0)
        XCTAssertEqual(json?["capacity"] as? Int, 0)
        XCTAssertEqual(json?["finished"] as? Int, 5)
    }

    func testPencilPathCapturesAndDrawsWithPressure() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 800, height: 600), scale: 1)
        c.setPointerFallback(false)
        var changes = 0
        c.onInkChanged = { changes += 1 }
        // A pen always writes, even with the Select tool, and is followed
        // outside the view.
        let down = c.pointer(Array(line(7, .pen, from: CGPoint(x: 100, y: 100), to: CGPoint(x: 300, y: 120), t0: 1, pressure: 0.8).prefix(1)))
        XCTAssertTrue(down.capture)
        let rest = line(7, .pen, from: CGPoint(x: 100, y: 100), to: CGPoint(x: 900, y: 120), t0: 1, pressure: 0.8)
        c.pointer(Array(rest.dropFirst()))
        XCTAssertEqual(try strokes(c).count, 1)
        XCTAssertGreaterThan(changes, 0, "a finished stroke refreshes undo state")
        XCTAssertEqual(c.state()?.canUndo, true)
        XCTAssertEqual(c.state()?.activePointers, 0)
    }

    func testMouseAndFingerTakeTheOrdinaryPath() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 800, height: 600), scale: 1)
        // Select tool: a mouse drag does not ink.
        c.pointer(line(0, .mouse, from: CGPoint(x: 100, y: 100), to: CGPoint(x: 200, y: 100), t0: 1))
        XCTAssertEqual(try strokes(c).count, 0)
        c.control(.tool(tool: .pen))
        XCTAssertEqual(c.tool, .pen)
        c.pointer(line(0, .mouse, from: CGPoint(x: 100, y: 200), to: CGPoint(x: 200, y: 200), t0: 2))
        c.pointer(line(5, .touch, from: CGPoint(x: 100, y: 300), to: CGPoint(x: 200, y: 300), t0: 3))
        XCTAssertEqual(try strokes(c).count, 2)
        c.control(.undo)
        XCTAssertEqual(try strokes(c).count, 1)
        XCTAssertEqual(c.state()?.canRedo, true)
    }

    func testPredictionsAreDisplayOnlyAndCancelDropsTheStroke() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 800, height: 600), scale: 1)
        let s = line(3, .pen, from: CGPoint(x: 100, y: 100), to: CGPoint(x: 300, y: 100), t0: 1, pressure: 0.5)
        c.pointer(Array(s.prefix(5)))
        c.predicted(id: 3, points: [CGPoint(x: 400, y: 400)], time: 1.05)
        c.pointer(Array(s.dropFirst(5)))
        let d = try ChartController(page: .macWindow, size: CGSize(width: 800, height: 600), scale: 1)
        d.pointer(s)
        XCTAssertEqual(try strokes(c).count, 1)
        XCTAssertEqual(
            c.engine.inkSummary(), d.engine.inkSummary(),
            "the committed stroke is the same with and without predictions"
        )
        // Focus loss mid-stroke: nothing is committed.
        c.pointer(Array(line(4, .pen, from: CGPoint(x: 100, y: 300), to: CGPoint(x: 300, y: 300), t0: 3, pressure: 0.5).prefix(4)))
        c.cancelPointers(time: 3.1)
        XCTAssertEqual(try strokes(c).count, 1)
        XCTAssertEqual(c.state()?.activePointers, 0)
    }

    // MARK: Memory warnings

    /// A controller with an ink stroke, zoomed, on the 100-page document
    /// (7), at rest, so its caches are full.
    private func documentWithInk() throws -> ChartController {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 800, height: 600), scale: 1)
        c.pointer(line(7, .pen, from: CGPoint(x: 100, y: 100), to: CGPoint(x: 300, y: 140), t0: 1, pressure: 0.8))
        var t = 2.0
        func settle() {
            for _ in 0..<90 {
                t += 1.0 / 60
                c.tick(time: t)
                _ = c.currentImage()
            }
        }
        XCTAssertTrue(c.key("7", time: t).handled)
        settle()
        c.zoom([ZoomStep(factor: 1.1, focalX: 400, focalY: 300, time: t)])
        settle()
        return c
    }

    /// Run `purge` and check that one purge released the document's caches,
    /// and that the state and the next frame are the same as before.
    private func assertPurgeKeepsEverything(_ c: ChartController, _ purge: () -> Void) throws {
        func pixels() throws -> Data {
            try XCTUnwrap(try XCTUnwrap(c.currentImage()).dataProvider?.data) as Data
        }
        func offscreens() throws -> Int {
            let json = try JSONSerialization.jsonObject(with: Data(c.engine.offscreenSummary().utf8))
            return try XCTUnwrap((json as? [String: Any])?["live_surfaces"] as? Int)
        }
        let before = try pixels()
        var state = try XCTUnwrap(c.state())
        let ink = c.engine.inkSummary()
        let viewport = c.viewportSummary()
        let text = c.textElements()
        XCTAssertGreaterThan(try offscreens(), 0)
        XCTAssertEqual(c.purges, 0)

        purge()

        XCTAssertEqual(c.purges, 1)
        let report = try XCTUnwrap(c.lastPurge)
        XCTAssertGreaterThan(report.releasedSurfaces, 0)
        XCTAssertGreaterThan(report.releasedLayouts, 0)
        XCTAssertEqual(try offscreens(), 0)
        XCTAssertTrue(c.pacer.needsDisplay, "the view is asked to redraw")
        XCTAssertEqual(c.state(), state)
        XCTAssertEqual(c.engine.inkSummary(), ink)
        XCTAssertEqual(c.viewportSummary(), viewport)
        XCTAssertEqual(c.textElements(), text)
        XCTAssertEqual(try pixels(), before, "the next frame has the same pixels")
        state.renders += 1
        XCTAssertEqual(c.state(), state, "one frame was rendered again")
        XCTAssertGreaterThan(try offscreens(), 0, "the visible caches are rebuilt")
        XCTAssertNil(c.lastError)
    }

    func testPurgeKeepsStateAndPixels() throws {
        let c = try documentWithInk()
        try assertPurgeKeepsEverything(c) { c.purge() }
    }

    #if os(macOS)
    /// A shown frame is in the work report: drawn once, presented whole.
    func testTheViewReportsItsWork() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 400, height: 300), scale: 2)
        let view = ChartNSView(controller: c)
        defer { view.shutdown() }
        view.updateLayer()
        let json = try JSONSerialization.jsonObject(with: Data(c.workSummary().utf8))
        let report = try XCTUnwrap(json as? [String: Any])
        let work = try XCTUnwrap(report["work"] as? [String: Any])
        let frames = try XCTUnwrap(work["frames"] as? [String: Any])
        XCTAssertEqual(report["frames_drawn"] as? Int, 1)
        XCTAssertNotNil(report["draw_ms"] as? [String: Any])
        XCTAssertEqual(frames["replays"] as? Int, 1)
        let state = try XCTUnwrap(c.state())
        XCTAssertEqual(frames["presented_pixels"] as? Int, Int(state.pixelWidth) * Int(state.pixelHeight))
    }

    /// The view's memory-pressure handler purges. Only the system can raise
    /// the pressure event, so the test calls the handler itself.
    func testMemoryPressurePurgesAndKeepsStateAndPixels() throws {
        let c = try documentWithInk()
        let view = ChartNSView(controller: c)
        defer { view.shutdown() }
        try assertPurgeKeepsEverything(c) { view.memoryPressureReceived() }
    }
    #endif

    #if os(iOS)
    /// The notification UIKit posts for a memory warning reaches the view,
    /// which purges.
    func testMemoryWarningPurgesAndKeepsStateAndPixels() throws {
        let c = try documentWithInk()
        let view = ChartUIView(controller: c)
        try withExtendedLifetime(view) {
            try assertPurgeKeepsEverything(c) {
                NotificationCenter.default.post(
                    name: UIApplication.didReceiveMemoryWarningNotification, object: nil
                )
            }
        }
    }
    #endif

    func testSharedInkShortcuts() throws {
        let c = try ChartController(page: .macWindow)
        XCTAssertTrue(c.shortcut("p", command: false, shift: false).handled)
        XCTAssertEqual(c.tool, .pen)
        XCTAssertTrue(c.shortcut("]", command: false, shift: false).handled)
        XCTAssertEqual(c.state()?.penWidth, penWidths().last)
        XCTAssertFalse(c.shortcut("q", command: false, shift: false).handled)
    }

    func testPrintPreviewAndPageExports() throws {
        let c = try ChartController(page: .macWindow, size: CGSize(width: 900, height: 700), scale: 2)
        XCTAssertFalse(c.previewOpen)
        XCTAssertFalse(c.previewKey("q", command: false, shift: false, time: 1).handled)
        XCTAssertTrue(c.previewKey("p", command: true, shift: false, time: 1).handled)
        XCTAssertTrue(c.previewOpen)
        XCTAssertEqual(c.paper, "letter")
        XCTAssertTrue(c.previewKey("a", command: false, shift: false, time: 1.1).handled)
        XCTAssertEqual(c.paper, "a4")
        XCTAssertTrue(c.previewKey("Escape", command: false, shift: false, time: 1.2).handled)
        XCTAssertFalse(c.previewOpen)
        let pdf = try PrintPage.pdf(paper: "letter")
        XCTAssertTrue(pdf.starts(with: Data("%PDF".utf8)))
        let png = try PrintPage.png(paper: "a4", dpi: 72)
        XCTAssertTrue(png.starts(with: Data([0x89, 0x50, 0x4E, 0x47])))
        XCTAssertThrowsError(try PrintPage.pdf(paper: "tabloid"))
    }

    /// The M10 suite through the FFI with frames presented on a layer. Its
    /// checks must hold; the budgets are judged in the app's own
    /// `--perf-check` run (a test bundle under XCTest is not the app). That
    /// includes the growth check's memory figures (the physical footprint
    /// and Core Animation region on macOS), which here measure the test
    /// runner and every earlier test in it: the plateau of the caches and
    /// surfaces is asserted instead.
    func testPerfCheckRunsThroughTheEngine() throws {
        let layer = CALayer()
        let presenter = LayerPerfPresenter(layer: layer)
        let report = try PerfCheck.run(scale: 1, presenter: presenter)
        let json = try XCTUnwrap(try JSONSerialization.jsonObject(with: Data(report.utf8)) as? [String: Any])
        let checks = try XCTUnwrap(json["checks"] as? [[String: Any]])
        let budgeted: Set<String> = [
            "frame_median", "frame_p95", "frame_p99", "latency_first_p95",
            "latency_steady_median", "peak_rss",
        ]
        for c in checks where !budgeted.contains(c["check"] as? String ?? "") {
            if c["check"] as? String == "growth" {
                let m = try XCTUnwrap(c["measured"] as? [String: Any])
                XCTAssertGreaterThanOrEqual(m["runs"] as? Int ?? 0, 3, "\(c)")
                for key in ["cache_entries", "cache_bytes", "live_surfaces"] {
                    let values = try XCTUnwrap(m[key] as? [NSNumber], "\(key) in \(c)")
                    XCTAssertEqual(Set(values).count, 1, "\(key) must plateau: \(c)")
                }
                continue
            }
            XCTAssertEqual(c["pass"] as? Bool, true, "\(c)")
        }
        XCTAssertGreaterThan(presenter.frames, 1000)
        XCTAssertNotNil(layer.contents)
    }

    func testPrintCheckPasses() throws {
        // Throws unless the report says every check passed.
        XCTAssertFalse(try PrintCheck.run().isEmpty)
    }

    func testCreateStepsAndOtherAddUpToTheJudgedTime() throws {
        var s = CreateSteps()
        s.mark("before any start", at: 1)
        s.start(at: 10)
        s.mark("engine", at: 10.050)
        s.mark("window", at: 10.120)
        let r = s.report(totalMs: 125.25)
        XCTAssertTrue(CreateSteps.addsUp(r, judgedMs: 125.25), "\(r)")
        XCTAssertEqual((r["steps"] as? [[String: Any]])?.compactMap { $0["step"] as? String }, ["engine", "window"])
        XCTAssertEqual(try XCTUnwrap(r["other_ms"] as? Double), 5.25, accuracy: 0.03)
        XCTAssertTrue(JSONSerialization.isValidJSONObject(r))
        let all = CreateSteps.summary(cold: (125.25, s), warm: [(130, s), (140, s)], median: 130, p95: 140)
        XCTAssertEqual((all["warm_median_cycle"] as? [String: Any])?["total_ms"] as? Double, 130)
        XCTAssertEqual((all["warm_slowest_cycle"] as? [String: Any])?["total_ms"] as? Double, 140)
    }

    /// Negative controls: reports that do not account for the time.
    func testAWrongCreateBreakdownIsCaught() {
        var s = CreateSteps()
        s.start(at: 10)
        s.mark("engine", at: 10.050)
        let good = s.report(totalMs: 60)
        XCTAssertTrue(CreateSteps.addsUp(good, judgedMs: 60), "\(good)")
        XCTAssertFalse(CreateSteps.addsUp(good, judgedMs: 61), "another total")
        XCTAssertFalse(CreateSteps.addsUp(s.report(totalMs: 40), judgedMs: 40), "steps longer than the total")
        var bad = good
        bad["other_ms"] = nil
        XCTAssertFalse(CreateSteps.addsUp(bad, judgedMs: 60), "no other")
        bad = good
        bad["steps"] = [["step": "engine", "ms": 0.0] as [String: Any]]
        XCTAssertFalse(CreateSteps.addsUp(bad, judgedMs: 60), "a step lost its time")
        XCTAssertFalse(CreateSteps.addsUp(CreateSteps().report(totalMs: 60), judgedMs: 60), "no steps")
    }

    /// The device benchmark's report is shared: hardware and OS only.
    func testDeviceIdentityNamesNoPersonOrHost() throws {
        let identity = DeviceIdentity.current()
        XCTAssertTrue(JSONSerialization.isValidJSONObject(identity))
        XCTAssertNotNil(identity["model"] as? String)
        XCTAssertNotNil(identity["os_version"] as? String)
        XCTAssertNotNil(identity["gpus"] as? [String])
        var allowed: Set = ["os", "os_version", "model", "cpu", "logical_cores", "ram_gb", "gpus"]
        #if targetEnvironment(simulator)
        allowed.insert("simulator") // a simulator's report says it is one
        #endif
        XCTAssertEqual(Set(identity.keys), allowed)
    }
}
