// Compiled against the package's iOS slices, not run.
#if os(iOS)
import StavroGraphicsKit
import UIKit

@MainActor
public func makeChart() throws -> UIView {
    ChartUIView(controller: try ChartController(page: .macWindow))
}
#endif
