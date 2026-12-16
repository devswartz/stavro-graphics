import StavroC

/// Create and release on the host UI thread.
public final class GraphicsContext {
    public let handle: SGContext
    public init?() {
        handle = sg_create(1)
        if handle == 0 { return nil }
    }
    deinit { _ = sg_destroy(handle) }
}
