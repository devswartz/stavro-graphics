import XCTest
@testable import StavroGraphicsCore

final class FramePacerTests: XCTestCase {
    func testIdleUntilAFrameIsWantedAndStopsWhenSettled() {
        var p = FramePacer()
        XCTAssertEqual(p.apply(HostReply(repaint: true, wantsFrame: false)), .none)
        XCTAssertFalse(p.running)
        XCTAssertTrue(p.needsDisplay)
        p.didDisplay()
        XCTAssertEqual(p.apply(HostReply(repaint: true, wantsFrame: true)), .start)
        XCTAssertEqual(p.apply(HostReply(repaint: true, wantsFrame: true)), .none, "already running")
        for _ in 0..<11 { XCTAssertEqual(p.tick(HostReply(repaint: true, wantsFrame: true)), .none) }
        XCTAssertEqual(p.tick(HostReply(repaint: true, wantsFrame: false)), .stop)
        XCTAssertEqual(p.ticks, 12)
        XCTAssertFalse(p.running)
        XCTAssertTrue(p.needsDisplay, "the last fade frame is still drawn")
        XCTAssertEqual(p.tick(HostReply(repaint: false, wantsFrame: false)), .none, "no link, no ticks")
    }

    func testDetachStopsARunningLink() {
        var p = FramePacer()
        XCTAssertEqual(p.detach(), .none)
        _ = p.apply(HostReply(repaint: false, wantsFrame: true))
        XCTAssertEqual(p.detach(), .stop)
        XCTAssertEqual(p.apply(HostReply(repaint: false, wantsFrame: true)), .start)
    }
}

final class GestureTests: XCTestCase {
    func testPinchStepsMultiplyToTheGestureScaleAndKeepFocalPoints() {
        var t = PinchTracker()
        t.began(scale: 1)
        let scales = [1.1, 1.21, 1.331, 1.4641, 1.61051]
        var steps: [ZoomStep] = []
        for (i, s) in scales.enumerated() {
            if let z = t.changed(scale: s, x: 100 + Double(i), y: 50, time: Double(i) / 60) { steps.append(z) }
        }
        XCTAssertEqual(steps.count, 5)
        XCTAssertEqual(steps.map(\.factor).reduce(1, *), 1.61051, accuracy: 1e-12)
        XCTAssertEqual(steps.map(\.focalX), [100, 101, 102, 103, 104])
        XCTAssertEqual(steps.map(\.time), scales.indices.map { Double($0) / 60 })
        XCTAssertNil(t.changed(scale: 1.61051, x: 0, y: 0, time: 1), "no change, no sample")
        t.ended()
        XCTAssertNil(t.changed(scale: 2, x: 0, y: 0, time: 1), "no sample outside a gesture")
    }

    func testPinchRejectsInvalidScale() {
        var t = PinchTracker()
        t.began(scale: 1)
        XCTAssertNil(t.changed(scale: 0, x: 0, y: 0, time: 0))
        XCTAssertNil(t.changed(scale: .nan, x: 0, y: 0, time: 0))
        XCTAssertNil(t.changed(scale: 1.5, x: .infinity, y: 0, time: 0))
        XCTAssertEqual(t.changed(scale: 1.5, x: 1, y: 2, time: 3)?.factor, 1.5)
    }

    func testMagnifyKeepsTheFractionalFactor() {
        let z = Magnify.step(magnification: 0.0375, x: 10.5, y: 20.25, time: 7)
        XCTAssertEqual(z, ZoomStep(factor: 1.0375, focalX: 10.5, focalY: 20.25, time: 7))
        XCTAssertNil(Magnify.step(magnification: 0, x: 0, y: 0, time: 0))
        XCTAssertNil(Magnify.step(magnification: -1, x: 0, y: 0, time: 0))
    }

    func testButtonsUseTheZStepBothWays() {
        let a = ZoomButton.zoomIn(centerX: 5, centerY: 6, time: 1)
        let b = ZoomButton.zoomOut(centerX: 5, centerY: 6, time: 2)
        XCTAssertEqual(a.factor * b.factor, 1, accuracy: 1e-15)
    }

    func testScrollInputPansPreciseAndScrollsNotches() {
        XCTAssertEqual(ScrollInput.from(dx: 1.5, dy: -2, precise: true), .pan(dx: 1.5, dy: -2))
        XCTAssertEqual(ScrollInput.from(dx: 0, dy: 1, precise: false), .scroll(dx: -0.0, dy: -40))
        XCTAssertNil(ScrollInput.from(dx: 0, dy: 0, precise: false))
        XCTAssertNil(ScrollInput.from(dx: .nan, dy: 1, precise: true))
    }

    func testScrollAndPressure() {
        XCTAssertEqual(ScrollPan.delta(dx: 1.5, dy: -2, precise: true)?.dy, -2)
        XCTAssertEqual(ScrollPan.delta(dx: 0, dy: 1, precise: false)?.dy, 12)
        XCTAssertNil(ScrollPan.delta(dx: 0, dy: 0, precise: true))
        XCTAssertEqual(PencilPressure.pressure(force: 2, maximumPossibleForce: 4), 0.5)
        XCTAssertEqual(PencilPressure.pressure(force: 9, maximumPossibleForce: 4), 1)
        XCTAssertEqual(PencilPressure.pressure(force: 0, maximumPossibleForce: 0), 1)
    }
}
