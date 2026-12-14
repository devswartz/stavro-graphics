#if os(iOS)
import SwiftUI

/// SwiftUI owner of one chart: the toolbar buttons and the representable
/// share it. Errors are published so the shell can show them.
@MainActor
public final class ChartModel: ObservableObject {
    public let controller: ChartController?
    @Published public private(set) var error: String?
    @Published public private(set) var zoomPercent = 100

    public init(page: PageWidth) {
        do {
            controller = try ChartController(page: page)
        } catch {
            controller = nil
            self.error = (error as? LocalizedError)?.errorDescription ?? String(describing: error)
        }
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

    public func refresh() {
        if let z = controller?.state()?.zoom { zoomPercent = Int((z * 100).rounded()) }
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
