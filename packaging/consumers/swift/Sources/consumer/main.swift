// Runs the packaged engine on macOS: a native view, a frame, a click.
#if os(macOS)
import AppKit
import StavroGraphicsKit

func check(_ ok: Bool, _ what: String) {
    guard ok else {
        FileHandle.standardError.write(Data("failed: \(what)\n".utf8))
        exit(1)
    }
    print("  ok  \(what)")
}

try MainActor.assumeIsolated {
    let size = CGSize(width: 400, height: 300)
    let controller = try ChartController(page: .macWindow, size: size, scale: 2)
    let view = ChartNSView(controller: controller)
    check(view.frame.size == size, "the AppKit view takes the controller's size")

    let image = controller.currentImage()
    check(image?.width == 800 && image?.height == 600, "a frame at two pixels per point")
    let frame = try controller.engine.render()
    var colours = Set<[UInt8]>()
    for i in stride(from: 0, to: frame.rgba.count, by: 4) {
        colours.insert(Array(frame.rgba[(frame.rgba.startIndex + i)..<(frame.rgba.startIndex + i + 3)]))
    }
    check(colours.count > 20, "the view drew (\(colours.count) colours)")

    let word = controller.textElements().first { $0.role == .lyric && $0.visible }
    check(word != nil, "the view describes its text")
    if let bounds = word?.bounds {
        let at = CGPoint(x: bounds.x + 4, y: bounds.y + bounds.height / 2)
        check(controller.click(at: at, time: ChartController.now()).handled, "a click selects a word")
    }
}
print("consumer ok")
#endif
