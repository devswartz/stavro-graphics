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

public enum SurfaceFormat: UInt32 { case rgba, pdf, png }
public struct Brush {
    public let rgba: UInt32
    public init(_ rgba: UInt32) { self.rgba = rgba }
}
public struct TextStyle {
    public let font: UInt32
    public let size: Double
    public let brush: Brush
    public init(font: UInt32, size: Double, brush: Brush) {
        self.font = font
        self.size = size
        self.brush = brush
    }
}
public struct DrawingError: Error { public let code: Int32 }
private func checked(_ code: Int32) throws {
    if code != 0 { throw DrawingError(code: code) }
}
public enum FillRule: UInt32 { case winding, evenOdd }
public final class Painter {
    private let context: GraphicsContext
    private var id: SGContext = 0
    public init(_ context: GraphicsContext, width: UInt32, height: UInt32) throws {
        self.context = context
        try checked(sg_begin(context.handle,width,height))
        id = context.handle
    }
    deinit { if id != 0 { _ = sg_cancel(id) } }
    public func rect(_ x: Double,_ y: Double,_ w: Double,_ h: Double,_ brush: Brush) throws {
        try checked(sg_rect(id,x,y,w,h,brush.rgba))
    }
    public func moveTo(_ x: Double,_ y: Double) throws { try checked(sg_move_to(id,x,y)) }
    public func lineTo(_ x: Double,_ y: Double) throws { try checked(sg_line_to(id,x,y)) }
    public func cubicTo(_ a: Double,_ b: Double,_ c: Double,_ d: Double,_ x: Double,_ y: Double) throws {
        try checked(sg_cubic_to(id,a,b,c,d,x,y))
    }
    public func closePath() throws { try checked(sg_close_path(id)) }
    public func fill(_ brush: Brush,_ rule: FillRule = .winding) throws { try checked(sg_fill(id,brush.rgba,rule.rawValue)) }
    public func roundedRect(_ x: Double,_ y: Double,_ w: Double,_ h: Double,_ radius: Double) throws {
        try checked(sg_rounded_rect(id,x,y,w,h,radius))
    }
    public func arc(_ cx: Double,_ cy: Double,_ rx: Double,_ ry: Double,_ start: Double,_ sweep: Double) throws {
        try checked(sg_arc(id,cx,cy,rx,ry,start,sweep))
    }
    public func ellipse(_ cx: Double,_ cy: Double,_ rx: Double,_ ry: Double) throws { try arc(cx,cy,rx,ry,0,360) }
    public func stroke(_ width: Double,_ brush: Brush) throws { try checked(sg_stroke(id,width,brush.rgba)) }
    public func text(_ x: Double,_ y: Double,_ style: TextStyle,_ value: String) throws {
        let data = Array(value.utf8)
        try data.withUnsafeBytes { try checked(sg_upload(id,$0.baseAddress,$0.count)) }
        try checked(sg_label(id,x,y,style.font,style.size,style.brush.rgba))
    }
    public func finish(_ format: SurfaceFormat) throws -> [UInt8] {
        let handle = id
        id = 0
        try checked(sg_finish(handle,format.rawValue))
        return Array(UnsafeBufferPointer(start:sg_output(handle),count:Int(sg_length(handle))))
    }
}
