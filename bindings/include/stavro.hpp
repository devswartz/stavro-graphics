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
