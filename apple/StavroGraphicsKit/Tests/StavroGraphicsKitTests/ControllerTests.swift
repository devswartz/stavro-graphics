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
}
