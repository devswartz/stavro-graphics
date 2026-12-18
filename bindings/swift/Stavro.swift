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

public enum SurfaceFormat: UInt32 { case rgba, pdf, png, regional = 96, regional2x = 97 }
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
public enum LineCap: UInt32 { case butt, round, square }
public enum LineJoin: UInt32 { case miter, round, bevel }
public enum Easing: UInt32 { case linear, smooth, easeOut }
public struct Vertex {
    public let x,y,u,v: Double
    public let light,opacity: UInt32
    public init(_ x: Double,_ y: Double,_ u: Double,_ v: Double,_ light: UInt32 = 255,_ opacity: UInt32 = 255) {
        self.x=x; self.y=y; self.u=u; self.v=v; self.light=light; self.opacity=opacity
    }
}
private func valid(_ value: Int32) throws -> Int32 {
    guard value >= 0 else { throw DrawingError(code:value) }
    return value
}
private func finiteValue(_ value: Double) throws -> Double {
    guard value.isFinite else { throw DrawingError(code:-2) }
    return value
}
extension GraphicsContext {
    public func appendRun(_ font: UInt32,_ size: Double,_ color: UInt32,_ value: String) throws { try Array(value.utf8).withUnsafeBytes { try checked(sg_upload(handle,$0.baseAddress,$0.count)) }; try checked(sg_append_run(handle,font,size,color)) }
    public func wrap(_ width: Double) throws -> Int32 { return try valid(sg_wrap(handle,width)) }
    public func hitText(_ line: UInt32,_ x: Double,_ side: Bool) throws -> Int32 { return try valid(sg_hit_text(handle,line,x,side ? 1 : 0)) }
    public func glyphX(_ index: UInt32) throws -> Double { return try finiteValue(sg_glyph_x(handle,index)) }
    public func glyphY(_ index: UInt32) throws -> Double { return try finiteValue(sg_glyph_y(handle,index)) }
    public func sample(_ track: UInt32,_ ms: UInt32) throws -> Double { return try finiteValue(sg_animate(handle,track,0,ms,0,0,0)) }
    public func resetTrack(_ track: UInt32,_ ms: UInt32,_ value: Double) throws -> Double { return try finiteValue(sg_animate(handle,track,1,ms,value,0,0)) }
    public func moveBy(_ track: UInt32,_ ms: UInt32,_ value: Double,_ duration: UInt32,_ curve: Easing) throws -> Double { return try finiteValue(sg_animate(handle,track,2,ms,value,duration,curve.rawValue)) }
    public func redirect(_ track: UInt32,_ ms: UInt32,_ value: Double,_ duration: UInt32,_ curve: Easing) throws -> Double { return try finiteValue(sg_animate(handle,track,3,ms,value,duration,curve.rawValue)) }
    public func reverse(_ track: UInt32,_ ms: UInt32,_ duration: UInt32,_ curve: Easing) throws -> Double { return try finiteValue(sg_animate(handle,track,4,ms,0,duration,curve.rawValue)) }
    public func stop(_ track: UInt32,_ ms: UInt32) throws -> Double { return try finiteValue(sg_animate(handle,track,5,ms,0,0,0)) }
    public func activeMoves(_ track: UInt32,_ ms: UInt32) throws -> Double { return try finiteValue(sg_animate(handle,track,6,ms,0,0,0)) }
    public func takeCompletions(_ track: UInt32,_ ms: UInt32) throws -> Double { return try finiteValue(sg_animate(handle,track,7,ms,0,0,0)) }
    public func viewX(_ ms: UInt32) throws -> Double { return try finiteValue(sg_view(handle,0,ms,0,0,1,0,0)) }
    public func viewY(_ ms: UInt32) throws -> Double { return try finiteValue(sg_view(handle,1,ms,0,0,1,0,0)) }
    public func viewScale(_ ms: UInt32) throws -> Double { return try finiteValue(sg_view(handle,2,ms,0,0,1,0,0)) }
    public func setViewport(_ ms: UInt32,_ x: Double,_ y: Double,_ factor: Double,_ duration: UInt32,_ curve: Easing) throws -> Double { return try finiteValue(sg_view(handle,3,ms,x,y,factor,duration,curve.rawValue)) }
    public func zoomAt(_ ms: UInt32,_ x: Double,_ y: Double,_ factor: Double,_ duration: UInt32,_ curve: Easing) throws -> Double { return try finiteValue(sg_view(handle,4,ms,x,y,factor,duration,curve.rawValue)) }
    public func panBy(_ ms: UInt32,_ x: Double,_ y: Double,_ duration: UInt32,_ curve: Easing) throws -> Double { return try finiteValue(sg_view(handle,5,ms,x,y,1,duration,curve.rawValue)) }
    public func viewportMoves(_ ms: UInt32) throws -> Double { return try finiteValue(sg_view(handle,6,ms,0,0,1,0,0)) }
    public func stopViewport(_ ms: UInt32) throws -> Double { return try finiteValue(sg_view(handle,7,ms,0,0,1,0,0)) }
    public func documentX(_ ms: UInt32,_ x: Double) throws -> Double { return try finiteValue(sg_view(handle,8,ms,x,0,1,0,0)) }
    public func documentY(_ ms: UInt32,_ y: Double) throws -> Double { return try finiteValue(sg_view(handle,9,ms,0,y,1,0,0)) }
    public func destinationScale(_ ms: UInt32) throws -> Double { return try finiteValue(sg_view(handle,10,ms,0,0,1,0,0)) }
    public func resetViews() throws -> Double { return try finiteValue(sg_node(handle,0,0,0,0,0,0,0,1)) }
    public func defineView(_ node: UInt32,_ parent: UInt32,_ x: Double,_ y: Double,_ width: Double,_ height: Double,_ scale: Double) throws -> Double { return try finiteValue(sg_node(handle,1,node,parent,x,y,width,height,scale)) }
    public func hitView(_ x: Double,_ y: Double) throws -> Double { return try finiteValue(sg_node(handle,2,0,0,x,y,0,0,1)) }
    public func press(_ pointer: UInt32,_ x: Double,_ y: Double) throws -> Double { return try finiteValue(sg_node(handle,3,0,pointer,x,y,0,0,1)) }
    public func captured(_ pointer: UInt32) throws -> Double { return try finiteValue(sg_node(handle,4,0,pointer,0,0,0,0,1)) }
    public func releasePointer(_ pointer: UInt32) throws -> Double { return try finiteValue(sg_node(handle,5,0,pointer,0,0,0,0,1)) }
    public func cancelPointer(_ pointer: UInt32) throws -> Double { return try finiteValue(sg_node(handle,6,0,pointer,0,0,0,0,1)) }
    public func focus(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,7,node,0,0,0,0,0,1)) }
    public func focused() throws -> Double { return try finiteValue(sg_node(handle,8,0,0,0,0,0,0,1)) }
    public func capture() throws -> Double { return try finiteValue(sg_node(handle,9,0,0,0,0,0,0,1)) }
    public func localX(_ node: UInt32,_ x: Double,_ y: Double) throws -> Double { return try finiteValue(sg_node(handle,10,node,0,x,y,0,0,1)) }
    public func localY(_ node: UInt32,_ x: Double,_ y: Double) throws -> Double { return try finiteValue(sg_node(handle,11,node,0,x,y,0,0,1)) }
    public func worldX(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,12,node,0,0,0,0,0,1)) }
    public func worldY(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,13,node,0,0,0,0,0,1)) }
    public func worldScale(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,14,node,0,0,0,0,0,1)) }
    public func clipLeft(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,15,node,0,0,0,0,0,1)) }
    public func clipTop(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,16,node,0,0,0,0,0,1)) }
    public func clipRight(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,17,node,0,0,0,0,0,1)) }
    public func clipBottom(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,18,node,0,0,0,0,0,1)) }
    public func invalidate(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,19,node,0,0,0,0,0,1)) }
    public func dirty(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,20,node,0,0,0,0,0,1)) }
    public func acknowledge(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,21,node,0,0,0,0,0,1)) }
    public func invalidateRect(_ node: UInt32,_ x: Double,_ y: Double,_ width: Double,_ height: Double) throws -> Double { return try finiteValue(sg_node(handle,22,node,0,x,y,width,height,1)) }
    public func hideView(_ node: UInt32,_ hidden: Bool) throws -> Double { return try finiteValue(sg_node(handle,23,node,hidden ? 1 : 0,0,0,0,0,1)) }
    public func removeView(_ node: UInt32) throws -> Double { return try finiteValue(sg_node(handle,24,node,0,0,0,0,0,1)) }
    public func fullDamage() throws -> Double { return try finiteValue(sg_node(handle,25,0,0,0,0,0,0,1)) }
    public func effectOutset(_ node: UInt32,_ points: UInt32) throws -> Double { return try finiteValue(sg_node(handle,26,node,points,0,0,0,0,1)) }
    public func damageArea() throws -> Double { return try finiteValue(sg_node(handle,27,0,0,0,0,0,0,1)) }
    public func damageCount() throws -> Double { return try finiteValue(sg_node(handle,28,0,0,0,0,0,0,1)) }
    public func damageLeft(_ index: UInt32) throws -> Double { return try finiteValue(sg_node(handle,29,0,index,0,0,0,0,1)) }
    public func damageTop(_ index: UInt32) throws -> Double { return try finiteValue(sg_node(handle,30,0,index,0,0,0,0,1)) }
    public func damageRight(_ index: UInt32) throws -> Double { return try finiteValue(sg_node(handle,31,0,index,0,0,0,0,1)) }
    public func damageBottom(_ index: UInt32) throws -> Double { return try finiteValue(sg_node(handle,32,0,index,0,0,0,0,1)) }
    public func damageRect(_ x: Double,_ y: Double,_ width: Double,_ height: Double) throws -> Double { return try finiteValue(sg_node(handle,33,0,0,x,y,width,height,1)) }
    public func pendingDamage() throws -> Double { return try finiteValue(sg_node(handle,34,0,0,0,0,0,0,1)) }
    public func resetLayout() throws { try checked(sg_text(handle,0,0,0,0,0)) }
    public func glyphCount() throws -> Int32 { return try valid(sg_text(handle,3,0,0,0,0)) }
    public func caret(_ boundary: UInt32,_ preceding: Bool) throws -> Int32 { return try valid(sg_text(handle,7,boundary,preceding ? 1 : 0,0,0)) }
    public func cellStart(_ cell: UInt32) throws -> Int32 { return try valid(sg_text(handle,4,cell,0,0,0)) }
    public func cellEnd(_ cell: UInt32) throws -> Int32 { return try valid(sg_text(handle,4,cell,1,0,0)) }
    public func cellLeft64(_ cell: UInt32) throws -> Int32 { return try valid(sg_text(handle,4,cell,2,0,0)) }
    public func cellAdvance64(_ cell: UInt32) throws -> Int32 { return try valid(sg_text(handle,4,cell,3,0,0)) }
    public func cellLine(_ cell: UInt32) throws -> Int32 { return try valid(sg_text(handle,4,cell,4,0,0)) }
    public func cellRTL(_ cell: UInt32) throws -> Int32 { return try valid(sg_text(handle,4,cell,5,0,0)) }
    public func cellFont(_ cell: UInt32) throws -> Int32 { return try valid(sg_text(handle,4,cell,6,0,0)) }
    public func cellCluster(_ cell: UInt32) throws -> Int32 { return try valid(sg_text(handle,4,cell,7,0,0)) }
    public func budgetLayer(_ bytes: UInt32) throws { try checked(sg_surface_budget(handle,bytes)) }
    public func putLayer(_ key: UInt32) throws { try checked(sg_surface_put(handle,key)) }
    public func updateLayer(_ key: UInt32,_ highlight: Bool) throws { try checked(sg_surface_update(handle,key,highlight ? 1 : 0)) }
    public func forgetLayer(_ key: UInt32) throws { try checked(sg_surface_forget(handle,key)) }
    public func advance64(_ font: UInt32,_ scalar: UInt32,_ size64: UInt32) throws -> Int32 { return try valid(sg_advance(handle,font,scalar,size64)) }
    public func glyphLine(_ index: UInt32) throws -> Int32 { return try valid(sg_text(handle,5,index,6,0,0)) }
    public func glyphCluster(_ index: UInt32) throws -> Int32 { return try valid(sg_text(handle,5,index,7,0,0)) }
    public func blitLayer(_ key: UInt32,_ x: Int32,_ y: Int32,_ width: UInt32,_ height: UInt32,_ clear: Bool) throws { try checked(sg_surface_blit(handle,key,x,y,width,height,clear ? 1 : 0)) }
}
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
    public func pushTransform(_ x: Double,_ y: Double,_ scale: Double,_ degrees: Double) throws { try checked(sg_push_transform(id,x,y,scale,degrees)) }
    public func popTransform() throws { try checked(sg_pop_transform(id)) }
    public func clipRect(_ x: Double,_ y: Double,_ w: Double,_ h: Double) throws { try checked(sg_clip_rect(id,x,y,w,h)) }
    public func savePath(_ key: UInt32) throws { try checked(sg_save_path(id,key)) }
    public func usePath(_ key: UInt32) throws { try checked(sg_use_path(id,key)) }
    public func linearFill(_ x: Double,_ y: Double,_ x2: Double,_ y2: Double,_ start: UInt32,_ end: UInt32) throws { try checked(sg_linear_fill(id,x,y,x2,y2,start,end)) }
    public func pen(_ width: Double,_ color: UInt32,_ cap: LineCap,_ join: LineJoin,_ dash: Double,_ gap: Double) throws { try checked(sg_pen(id,width,color,cap.rawValue,join.rawValue,dash,gap)) }
    public func beginLayer(_ slot: UInt32,_ w: UInt32,_ h: UInt32,_ transparent: Bool) throws { try checked(sg_begin_layer(id,slot,w,h,transparent ? 1 : 0)) }
    public func endLayer() throws { try checked(sg_end_layer(id)) }
    public func imageRgba(_ slot: UInt32,_ w: UInt32,_ h: UInt32,_ pixels: [UInt8]) throws { try pixels.withUnsafeBytes { try checked(sg_upload(id,$0.baseAddress,$0.count)) }; try checked(sg_image_rgba(id,slot,w,h)) }
    public func releaseLayer(_ slot: UInt32) throws { try checked(sg_release_layer(id,slot)) }
    public func drawLayer(_ slot: UInt32,_ x: Double,_ y: Double,_ w: UInt32,_ h: UInt32,_ alpha: UInt32,_ radius: UInt32) throws { try checked(sg_draw_layer(id,slot,x,y,w,h,alpha,radius)) }
    public func cropLayer(_ slot: UInt32,_ left: UInt32,_ top: UInt32,_ sw: UInt32,_ sh: UInt32,_ x: Double,_ y: Double,_ w: UInt32,_ h: UInt32,_ alpha: UInt32,_ radius: UInt32) throws { try checked(sg_crop_layer(id,slot,left,top,sw,sh,x,y,w,h,alpha,radius)) }
    public func shadow(_ spread: UInt32,_ x: Double,_ y: Double,_ w: UInt32,_ h: UInt32,_ alpha: UInt32,_ radius: UInt32) throws { try checked(sg_shadow(id,spread,x,y,w,h,alpha,radius)) }
    public func triangle(_ slot: UInt32,_ a: Vertex,_ b: Vertex,_ c: Vertex) throws { try checked(sg_triangle(id,slot,a.x,a.y,a.u,a.v,a.light,a.opacity,b.x,b.y,b.u,b.v,b.light,b.opacity,c.x,c.y,c.u,c.v,c.light,c.opacity)) }
    public func ink(_ x: Double,_ y: Double,_ x2: Double,_ y2: Double,_ diameter: Double,_ color: UInt32) throws { try checked(sg_ink(id,x,y,x2,y2,diameter,color)) }
    public func inkTo(_ x: Double,_ y: Double,_ diameter: Double) throws { try checked(sg_ink_to(id,x,y,diameter)) }
    public func drawLayout(_ x: Double,_ baseline: Double,_ leading: Double) throws { try checked(sg_draw_layout(id,x,baseline,leading)) }
    public func setClip(_ x: Double,_ y: Double,_ w: Double,_ h: Double) throws { try checked(sg_set_clip(id,x,y,w,h)) }
    public func bitmap(_ x: Int32,_ y: Int32,_ w: UInt32,_ h: UInt32,_ columns: UInt32,_ rows: UInt32,_ pixels: [UInt8]) throws { try pixels.withUnsafeBytes { try checked(sg_upload(id,$0.baseAddress,$0.count)) }; try checked(sg_bitmap(id,x,y,w,h,columns,rows)) }
    public func drawGlyph(_ index: UInt32,_ x: Double,_ baseline: Double) throws { try checked(sg_draw_glyph(id,index,x,baseline)) }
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
