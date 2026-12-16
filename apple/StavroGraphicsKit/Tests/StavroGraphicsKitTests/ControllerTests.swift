import CoreGraphics
import XCTest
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
        c.zoom(steps)
        XCTAssertEqual(try XCTUnwrap(c.state()?.zoom), 1.331, accuracy: 1e-12)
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
        XCTAssertEqual(lines.count, 3, "\(lines)")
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
        let with = try strokes(c)
        let d = try ChartController(page: .macWindow, size: CGSize(width: 800, height: 600), scale: 1)
        d.pointer(s)
        XCTAssertEqual(
            try JSONSerialization.data(withJSONObject: with),
            try JSONSerialization.data(withJSONObject: try strokes(d)),
            "the committed stroke is the same with and without predictions"
        )
        // Focus loss mid-stroke: nothing is committed.
        c.pointer(Array(line(4, .pen, from: CGPoint(x: 100, y: 300), to: CGPoint(x: 300, y: 300), t0: 3, pressure: 0.5).prefix(4)))
        c.cancelPointers(time: 3.1)
        XCTAssertEqual(try strokes(c).count, 1)
        XCTAssertEqual(c.state()?.activePointers, 0)
    }

    func testSharedInkShortcuts() throws {
        let c = try ChartController(page: .macWindow)
        XCTAssertTrue(c.shortcut("p", command: false, shift: false).handled)
        XCTAssertEqual(c.tool, .pen)
        XCTAssertTrue(c.shortcut("]", command: false, shift: false).handled)
        XCTAssertEqual(c.state()?.penWidth, penWidths().last)
        XCTAssertFalse(c.shortcut("q", command: false, shift: false).handled)
    }
}
