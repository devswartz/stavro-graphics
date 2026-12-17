#if os(iOS)
import SwiftUI

/// SwiftUI owner of one chart: the toolbar buttons and the representable
/// share it. Errors are published so the shell can show them.
@MainActor
public final class ChartModel: ObservableObject {
    public let controller: ChartController?
    @Published public private(set) var error: String?
    @Published public private(set) var zoomPercent = 100
    @Published public private(set) var tool: InkTool = .select
    @Published public private(set) var color: InkColor?
    @Published public private(set) var width: Double = 2
    @Published public private(set) var smoothing = false
    @Published public private(set) var canUndo = false
    @Published public private(set) var canRedo = false
    /// M11: the shown card (`ControlState.card`) and whether Previous and
    /// Next are enabled, for the toolbar's navigation.
    @Published public private(set) var card = ""
    @Published public private(set) var canPrevious = false
    @Published public private(set) var canNext = false
    public let palette = penPalette()
    public let widths = penWidths()

    public init(page: PageWidth) {
        do {
            controller = try ChartController(page: page)
        } catch {
            controller = nil
            self.error = (error as? LocalizedError)?.errorDescription ?? String(describing: error)
        }
        // Set before the view exists; ChartUIView chains its own handler.
        controller?.onInkChanged = { [weak self] in self?.refreshInk() }
        // Keys, gestures and animations change the zoom and the card too:
        // re-read once per run-loop turn after the view is asked to draw.
        controller?.onNeedsDisplay = { [weak self] in self?.scheduleRefresh() }
        refreshInk()
        refresh()
    }

    public func setTool(_ t: InkTool) { controller?.control(.tool(tool: t)) }
    public func setColor(_ c: InkColor) { controller?.control(.color(r: c.r, g: c.g, b: c.b)) }
    public func setWidth(_ w: Double) { controller?.control(.width(width: w)) }
    public func setSmoothing(_ on: Bool) { controller?.control(.smoothing(on: on)) }
    public func undo() { controller?.control(.undo) }
    public func redo() { controller?.control(.redo) }
    public func clearInk() { controller?.control(.clear) }

    private func refreshInk() {
        guard let s = controller?.state() else { return }
        tool = s.tool
        color = s.penColor
        width = s.penWidth
        smoothing = s.smoothing
        canUndo = s.canUndo
        canRedo = s.canRedo
    }

    public func zoomIn() { controller?.zoomIn(); refresh() }
    public func zoomOut() { controller?.zoomOut(); refresh() }
    public func toggleZoom() { controller?.toggleZoom(); refresh() }

    /// Write the print sheet to a temporary file and return its URL.
    public func exportPDF() -> URL? {
        guard let controller else { return nil }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent("Stavro-Graphics-M0-ipad.pdf")
        do {
            _ = try controller.exportPDF(to: url)
            error = nil
            return url
        } catch {
            self.error = (error as? LocalizedError)?.errorDescription ?? String(describing: error)
            return nil
        }
    }

    /// M9: the annotated page as PDF in the paper the print preview shows
    /// (Cmd+P on a hardware keyboard; A toggles Letter/A4), at physical
    /// size, for the system print panel or a file export.
    public func pagePDF() -> (paper: String, data: Data)? {
        guard let controller else { return nil }
        let paper = controller.paper
        do {
            let data = try PrintPage.pdf(paper: paper)
            error = nil
            return (paper, data)
        } catch {
            self.error = (error as? LocalizedError)?.errorDescription ?? String(describing: error)
            return nil
        }
    }

    /// Run a catalog command (as a menu item or key would).
    public func run(_ id: String) {
        controller?.command(id)
        refresh()
    }

    private var refreshScheduled = false

    private func scheduleRefresh() {
        guard !refreshScheduled else { return }
        refreshScheduled = true
        DispatchQueue.main.async { [weak self] in
            guard let self else { return }
            refreshScheduled = false
            refresh()
        }
    }

    /// Publish only what changed (a set publishes even when equal).
    public func refresh() {
        guard let controller else { return }
        let z = controller.zoomPercent
        if z != zoomPercent { zoomPercent = z }
        guard let s = controller.controls() else { return }
        if s.card != card { card = s.card }
        let previous = s.command("navigate.previous")?.enabled ?? false
        let next = s.command("navigate.next")?.enabled ?? false
        if previous != canPrevious { canPrevious = previous }
        if next != canNext { canNext = next }
    }
}

/// The UIKit chart view wrapped for SwiftUI.
public struct ChartViewRepresentable: UIViewRepresentable {
    @ObservedObject var model: ChartModel

    public init(model: ChartModel) {
        self.model = model
    }

    public func makeUIView(context: Context) -> UIView {
        guard let controller = model.controller else {
            let label = UILabel()
            label.text = model.error ?? "The chart engine could not start."
            label.textColor = .systemRed
            label.numberOfLines = 0
            label.textAlignment = .center
            return label
        }
        return ChartUIView(controller: controller)
    }

    public func updateUIView(_ view: UIView, context: Context) {}
}
#endif
