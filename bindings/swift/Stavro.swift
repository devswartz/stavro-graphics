import StavroC

/// Create and release on the host UI thread.
public final class GraphicsContext {
    public func text(_ op:UInt32, _ a:UInt32 = 0, _ b:UInt32 = 0, _ c:UInt32 = 0, _ d:UInt32 = 0) -> Int32 { sg_text(handle,op,a,b,c,d) }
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
    public func node(_ op: UInt32, id: UInt32, arg: UInt32 = 0, x: Double = 0, y: Double = 0,
                     width: Double = 0, height: Double = 0, scale: Double = 1) -> Double {
        sg_node(handle,op,id,arg,x,y,width,height,scale)
    }
    deinit { _ = sg_destroy(handle) }
}
