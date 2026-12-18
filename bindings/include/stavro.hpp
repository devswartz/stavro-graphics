#pragma once
#include "stavro.h"
#include <stdexcept>
namespace stavro {
class Context final {
    SGContext id = sg_create(1);
public:
    Context() { if (!id) throw std::runtime_error("SDK ABI mismatch"); }
    ~Context() { sg_destroy(id); }
    Context(const Context&) = delete;
    Context& operator=(const Context&) = delete;
    SGContext handle() const { return id; }
};
}

#include <vector>
#include <string>
namespace stavro {
using Brush = SGBrush;
using TextStyle = SGStyle;
enum class FillRule : uint32_t { Winding, EvenOdd };
enum class LineCap : uint32_t { Butt, Round, Square };
enum class LineJoin : uint32_t { Miter, Round, Bevel };
enum class Easing : uint32_t { Linear, Smooth, EaseOut };
struct Vertex { double x,y,u,v; uint32_t light=255,opacity=255; };
class Painter final {
    SGContext id;
    static void check(int32_t code) {
        if(code) throw std::runtime_error("Stavro drawing error "+std::to_string(code));
    }
public:
    Painter(const Context& ctx,uint32_t width,uint32_t height):id(ctx.handle()) {
        check(sg_begin(id,width,height));
    }
    Painter(Context&&,uint32_t,uint32_t)=delete;
    Painter(const Painter&)=delete;
    Painter& operator=(const Painter&)=delete;
    ~Painter(){ if(id)sg_cancel(id); }
    void rect(double x,double y,double w,double h,Brush b){check(sg_rect(id,x,y,w,h,b.rgba));}
    void moveTo(double x,double y){check(sg_move_to(id,x,y));}
    void lineTo(double x,double y){check(sg_line_to(id,x,y));}
    void cubicTo(double a,double b,double c,double d,double x,double y){check(sg_cubic_to(id,a,b,c,d,x,y));}
    void closePath(){check(sg_close_path(id));}
    void fill(Brush b,FillRule rule=FillRule::Winding){check(sg_fill(id,b.rgba,static_cast<uint32_t>(rule)));}
    void roundedRect(double x,double y,double w,double h,double radius){check(sg_rounded_rect(id,x,y,w,h,radius));}
    void arc(double cx,double cy,double rx,double ry,double start,double sweep){check(sg_arc(id,cx,cy,rx,ry,start,sweep));}
    void ellipse(double cx,double cy,double rx,double ry){arc(cx,cy,rx,ry,0,360);}
    void pushTransform(double x,double y,double scale,double degrees) { check(sg_push_transform(id,x,y,scale,degrees)); }
    void popTransform() { check(sg_pop_transform(id)); }
    void clipRect(double x,double y,double w,double h) { check(sg_clip_rect(id,x,y,w,h)); }
    void savePath(uint32_t key) { check(sg_save_path(id,key)); }
    void usePath(uint32_t key) { check(sg_use_path(id,key)); }
    void linearFill(double x,double y,double x2,double y2,uint32_t start,uint32_t end) { check(sg_linear_fill(id,x,y,x2,y2,start,end)); }
    void pen(double width,uint32_t color,LineCap cap,LineJoin join,double dash,double gap) { check(sg_pen(id,width,color,static_cast<uint32_t>(cap),static_cast<uint32_t>(join),dash,gap)); }
    void beginLayer(uint32_t slot,uint32_t w,uint32_t h,bool transparent) { check(sg_begin_layer(id,slot,w,h,transparent ? 1 : 0)); }
    void endLayer() { check(sg_end_layer(id)); }
    void imageRgba(uint32_t slot,uint32_t w,uint32_t h,const std::vector<uint8_t>& pixels) { check(sg_upload(id,pixels.data(),pixels.size())); check(sg_image_rgba(id,slot,w,h)); }
    void releaseLayer(uint32_t slot) { check(sg_release_layer(id,slot)); }
    void drawLayer(uint32_t slot,double x,double y,uint32_t w,uint32_t h,uint32_t alpha,uint32_t radius) { check(sg_draw_layer(id,slot,x,y,w,h,alpha,radius)); }
    void cropLayer(uint32_t slot,uint32_t left,uint32_t top,uint32_t sw,uint32_t sh,double x,double y,uint32_t w,uint32_t h,uint32_t alpha,uint32_t radius) { check(sg_crop_layer(id,slot,left,top,sw,sh,x,y,w,h,alpha,radius)); }
    void shadow(uint32_t spread,double x,double y,uint32_t w,uint32_t h,uint32_t alpha,uint32_t radius) { check(sg_shadow(id,spread,x,y,w,h,alpha,radius)); }
    void triangle(uint32_t slot,Vertex a,Vertex b,Vertex c) { check(sg_triangle(id,slot,a.x,a.y,a.u,a.v,a.light,a.opacity,b.x,b.y,b.u,b.v,b.light,b.opacity,c.x,c.y,c.u,c.v,c.light,c.opacity)); }
    void ink(double x,double y,double x2,double y2,double diameter,uint32_t color) { check(sg_ink(id,x,y,x2,y2,diameter,color)); }
    void inkTo(double x,double y,double diameter) { check(sg_ink_to(id,x,y,diameter)); }
    void drawLayout(double x,double baseline,double leading) { check(sg_draw_layout(id,x,baseline,leading)); }
    void setClip(double x,double y,double w,double h) { check(sg_set_clip(id,x,y,w,h)); }
    void bitmap(int32_t x,int32_t y,uint32_t w,uint32_t h,uint32_t columns,uint32_t rows,const std::vector<uint8_t>& pixels) { check(sg_upload(id,pixels.data(),pixels.size())); check(sg_bitmap(id,x,y,w,h,columns,rows)); }
    void drawGlyph(uint32_t index,double x,double baseline) { check(sg_draw_glyph(id,index,x,baseline)); }
    void stroke(double width,Brush b){check(sg_stroke(id,width,b.rgba));}
    void text(double x,double y,TextStyle style,const char* utf8){check(sg_draw_text(id,x,y,style,utf8));}
    std::vector<uint8_t> finish(SGFormat format){
        auto ctx=id;
        id=0;
        check(sg_finish(ctx,format));
        auto p=sg_output(ctx);
        return std::vector<uint8_t>(p,p+sg_length(ctx));
    }
};
}

namespace stavro {
class ViewDamage final {
    SGContext context;
    uint32_t node;
    void apply(uint32_t op,uint32_t arg=0,double x=0,double y=0,double w=0,double h=0)const{
        if(sg_node(context,op,node,arg,x,y,w,h,1)!=1)throw std::runtime_error("Invalid View damage request");
    }
public:
    ViewDamage(const Context& owner,uint32_t id):context(owner.handle()),node(id){}
    void invalidate()const{apply(19);}
    void invalidate(double x,double y,double w,double h)const{apply(22,0,x,y,w,h);}
    void hidden(bool value)const{apply(23,value);}
    void remove()const{apply(24);}
    void effectOutset(uint32_t points)const{apply(26,points);}
};
}

#include <cmath>
namespace stavro {
class Scene final {
    SGContext id;
    static int32_t valid(int32_t v) {
        if(v<0) throw std::runtime_error("Invalid layout operation");
        return v;
    }
    static void check(int32_t v) {
        if(v) throw std::runtime_error("Invalid scene operation");
    }
    static double finiteValue(double v) {
        if(!std::isfinite(v)) throw std::runtime_error("Invalid scene value");
        return v;
    }
public:
    explicit Scene(const Context& owner):id(owner.handle()){}
    Scene(Context&&)=delete;
    void appendRun(uint32_t font,double size,uint32_t color,const std::string& value) const { check(sg_upload(id,value.data(),value.size())); check(sg_append_run(id,font,size,color)); }
    int32_t wrap(double width) const { return valid(sg_wrap(id,width)); }
    int32_t hitText(uint32_t line,double x,bool side) const { return valid(sg_hit_text(id,line,x,side ? 1 : 0)); }
    double glyphX(uint32_t index) const { return finiteValue(sg_glyph_x(id,index)); }
    double glyphY(uint32_t index) const { return finiteValue(sg_glyph_y(id,index)); }
    double sample(uint32_t track,uint32_t ms) const { return finiteValue(sg_animate(id,track,0,ms,0,0,0)); }
    double resetTrack(uint32_t track,uint32_t ms,double value) const { return finiteValue(sg_animate(id,track,1,ms,value,0,0)); }
    double moveBy(uint32_t track,uint32_t ms,double value,uint32_t duration,Easing curve) const { return finiteValue(sg_animate(id,track,2,ms,value,duration,static_cast<uint32_t>(curve))); }
    double redirect(uint32_t track,uint32_t ms,double value,uint32_t duration,Easing curve) const { return finiteValue(sg_animate(id,track,3,ms,value,duration,static_cast<uint32_t>(curve))); }
    double reverse(uint32_t track,uint32_t ms,uint32_t duration,Easing curve) const { return finiteValue(sg_animate(id,track,4,ms,0,duration,static_cast<uint32_t>(curve))); }
    double stop(uint32_t track,uint32_t ms) const { return finiteValue(sg_animate(id,track,5,ms,0,0,0)); }
    double activeMoves(uint32_t track,uint32_t ms) const { return finiteValue(sg_animate(id,track,6,ms,0,0,0)); }
    double takeCompletions(uint32_t track,uint32_t ms) const { return finiteValue(sg_animate(id,track,7,ms,0,0,0)); }
    double viewX(uint32_t ms) const { return finiteValue(sg_view(id,0,ms,0,0,1,0,0)); }
    double viewY(uint32_t ms) const { return finiteValue(sg_view(id,1,ms,0,0,1,0,0)); }
    double viewScale(uint32_t ms) const { return finiteValue(sg_view(id,2,ms,0,0,1,0,0)); }
    double setViewport(uint32_t ms,double x,double y,double factor,uint32_t duration,Easing curve) const { return finiteValue(sg_view(id,3,ms,x,y,factor,duration,static_cast<uint32_t>(curve))); }
    double zoomAt(uint32_t ms,double x,double y,double factor,uint32_t duration,Easing curve) const { return finiteValue(sg_view(id,4,ms,x,y,factor,duration,static_cast<uint32_t>(curve))); }
    double panBy(uint32_t ms,double x,double y,uint32_t duration,Easing curve) const { return finiteValue(sg_view(id,5,ms,x,y,1,duration,static_cast<uint32_t>(curve))); }
    double viewportMoves(uint32_t ms) const { return finiteValue(sg_view(id,6,ms,0,0,1,0,0)); }
    double stopViewport(uint32_t ms) const { return finiteValue(sg_view(id,7,ms,0,0,1,0,0)); }
    double documentX(uint32_t ms,double x) const { return finiteValue(sg_view(id,8,ms,x,0,1,0,0)); }
    double documentY(uint32_t ms,double y) const { return finiteValue(sg_view(id,9,ms,0,y,1,0,0)); }
    double destinationScale(uint32_t ms) const { return finiteValue(sg_view(id,10,ms,0,0,1,0,0)); }
    double resetViews() const { return finiteValue(sg_node(id,0,0,0,0,0,0,0,1)); }
    double defineView(uint32_t node,uint32_t parent,double x,double y,double width,double height,double scale) const { return finiteValue(sg_node(id,1,node,parent,x,y,width,height,scale)); }
    double hitView(double x,double y) const { return finiteValue(sg_node(id,2,0,0,x,y,0,0,1)); }
    double press(uint32_t pointer,double x,double y) const { return finiteValue(sg_node(id,3,0,pointer,x,y,0,0,1)); }
    double captured(uint32_t pointer) const { return finiteValue(sg_node(id,4,0,pointer,0,0,0,0,1)); }
    double releasePointer(uint32_t pointer) const { return finiteValue(sg_node(id,5,0,pointer,0,0,0,0,1)); }
    double cancelPointer(uint32_t pointer) const { return finiteValue(sg_node(id,6,0,pointer,0,0,0,0,1)); }
    double focus(uint32_t node) const { return finiteValue(sg_node(id,7,node,0,0,0,0,0,1)); }
    double focused() const { return finiteValue(sg_node(id,8,0,0,0,0,0,0,1)); }
    double capture() const { return finiteValue(sg_node(id,9,0,0,0,0,0,0,1)); }
    double localX(uint32_t node,double x,double y) const { return finiteValue(sg_node(id,10,node,0,x,y,0,0,1)); }
    double localY(uint32_t node,double x,double y) const { return finiteValue(sg_node(id,11,node,0,x,y,0,0,1)); }
    double worldX(uint32_t node) const { return finiteValue(sg_node(id,12,node,0,0,0,0,0,1)); }
    double worldY(uint32_t node) const { return finiteValue(sg_node(id,13,node,0,0,0,0,0,1)); }
    double worldScale(uint32_t node) const { return finiteValue(sg_node(id,14,node,0,0,0,0,0,1)); }
    double clipLeft(uint32_t node) const { return finiteValue(sg_node(id,15,node,0,0,0,0,0,1)); }
    double clipTop(uint32_t node) const { return finiteValue(sg_node(id,16,node,0,0,0,0,0,1)); }
    double clipRight(uint32_t node) const { return finiteValue(sg_node(id,17,node,0,0,0,0,0,1)); }
    double clipBottom(uint32_t node) const { return finiteValue(sg_node(id,18,node,0,0,0,0,0,1)); }
    double invalidate(uint32_t node) const { return finiteValue(sg_node(id,19,node,0,0,0,0,0,1)); }
    double dirty(uint32_t node) const { return finiteValue(sg_node(id,20,node,0,0,0,0,0,1)); }
    double acknowledge(uint32_t node) const { return finiteValue(sg_node(id,21,node,0,0,0,0,0,1)); }
    double invalidateRect(uint32_t node,double x,double y,double width,double height) const { return finiteValue(sg_node(id,22,node,0,x,y,width,height,1)); }
    double hideView(uint32_t node,bool hidden) const { return finiteValue(sg_node(id,23,node,hidden ? 1 : 0,0,0,0,0,1)); }
    double removeView(uint32_t node) const { return finiteValue(sg_node(id,24,node,0,0,0,0,0,1)); }
    double fullDamage() const { return finiteValue(sg_node(id,25,0,0,0,0,0,0,1)); }
    double effectOutset(uint32_t node,uint32_t points) const { return finiteValue(sg_node(id,26,node,points,0,0,0,0,1)); }
    double damageArea() const { return finiteValue(sg_node(id,27,0,0,0,0,0,0,1)); }
    double damageCount() const { return finiteValue(sg_node(id,28,0,0,0,0,0,0,1)); }
    double damageLeft(uint32_t index) const { return finiteValue(sg_node(id,29,0,index,0,0,0,0,1)); }
    double damageTop(uint32_t index) const { return finiteValue(sg_node(id,30,0,index,0,0,0,0,1)); }
    double damageRight(uint32_t index) const { return finiteValue(sg_node(id,31,0,index,0,0,0,0,1)); }
    double damageBottom(uint32_t index) const { return finiteValue(sg_node(id,32,0,index,0,0,0,0,1)); }
    double damageRect(double x,double y,double width,double height) const { return finiteValue(sg_node(id,33,0,0,x,y,width,height,1)); }
    double pendingDamage() const { return finiteValue(sg_node(id,34,0,0,0,0,0,0,1)); }
    void resetLayout() const { check(sg_text(id,0,0,0,0,0)); }
    int32_t glyphCount() const { return valid(sg_text(id,3,0,0,0,0)); }
    int32_t caret(uint32_t boundary,bool preceding) const { return valid(sg_text(id,7,boundary,preceding ? 1 : 0,0,0)); }
    int32_t cellStart(uint32_t cell) const { return valid(sg_text(id,4,cell,0,0,0)); }
    int32_t cellEnd(uint32_t cell) const { return valid(sg_text(id,4,cell,1,0,0)); }
    int32_t cellLeft64(uint32_t cell) const { return valid(sg_text(id,4,cell,2,0,0)); }
    int32_t cellAdvance64(uint32_t cell) const { return valid(sg_text(id,4,cell,3,0,0)); }
    int32_t cellLine(uint32_t cell) const { return valid(sg_text(id,4,cell,4,0,0)); }
    int32_t cellRTL(uint32_t cell) const { return valid(sg_text(id,4,cell,5,0,0)); }
    int32_t cellFont(uint32_t cell) const { return valid(sg_text(id,4,cell,6,0,0)); }
    int32_t cellCluster(uint32_t cell) const { return valid(sg_text(id,4,cell,7,0,0)); }
    void budgetLayer(uint32_t bytes) const { check(sg_surface_budget(id,bytes)); }
    void putLayer(uint32_t key) const { check(sg_surface_put(id,key)); }
    void updateLayer(uint32_t key,bool highlight) const { check(sg_surface_update(id,key,highlight ? 1 : 0)); }
    void forgetLayer(uint32_t key) const { check(sg_surface_forget(id,key)); }
    int32_t advance64(uint32_t font,uint32_t scalar,uint32_t size64) const { return valid(sg_advance(id,font,scalar,size64)); }
    int32_t glyphLine(uint32_t index) const { return valid(sg_text(id,5,index,6,0,0)); }
    int32_t glyphCluster(uint32_t index) const { return valid(sg_text(id,5,index,7,0,0)); }
    void blitLayer(uint32_t key,int32_t x,int32_t y,uint32_t width,uint32_t height,bool clear) const { check(sg_surface_blit(id,key,x,y,width,height,clear ? 1 : 0)); }
};
}
