import StavroC

/// Create and release on the host UI thread.
public final class GraphicsContext {
    public let handle: SGContext
    public init?() {
        handle = sg_create(1)
        if handle == 0 { return nil }
    }
    public func animate(channel: UInt32, operation: UInt32, at ms: UInt32, value: Double = 0,
                        duration: UInt32 = 0, curve: UInt32 = 0) -> Double {
        sg_animate(handle,channel,operation,ms,value,duration,curve)
    }
    public func viewport(_ op: UInt32, at ms: UInt32, x: Double, y: Double, scale: Double = 1,
                         duration: UInt32 = 0, curve: UInt32 = 0) -> Double {
        sg_view(handle,op,ms,x,y,scale,duration,curve)
    }
    deinit { _ = sg_destroy(handle) }
}
