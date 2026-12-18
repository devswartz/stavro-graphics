#ifndef STAVRO_H
#define STAVRO_H
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef uint32_t SGContext;
int32_t sg_text(SGContext id,uint32_t op,uint32_t a,uint32_t b,uint32_t c,uint32_t d);
uint32_t sg_abi(void);
const char *sg_version(void);
const char *sg_commit(void);
SGContext sg_create(uint32_t abi);
int32_t sg_destroy(SGContext id);
uint8_t *sg_input(SGContext id, uint32_t bytes);
uint32_t sg_font(SGContext id);
int32_t sg_advance(SGContext id, uint32_t font, uint32_t scalar, uint32_t size);
/* Channel 0..15. Operations and completion semantics in API.md. */
double sg_node(SGContext ctx,uint32_t op,uint32_t id,uint32_t arg,double x,double y,double w,double h,double scale);
double sg_view(SGContext id, uint32_t op, uint32_t ms, double x, double y, double k, uint32_t duration, uint32_t curve);
double sg_animate(SGContext id, uint32_t channel, uint32_t op, uint32_t ms,
                  double value, uint32_t duration, uint32_t curve);
int32_t sg_render(SGContext id, uint32_t width, uint32_t height, uint32_t format);
const uint8_t *sg_output(SGContext id);
uint32_t sg_length(SGContext id);
#ifdef __cplusplus
}
#endif
#endif

#ifndef STAVRO_PAINTER_H
#define STAVRO_PAINTER_H
#include <string.h>
#ifdef __cplusplus
extern "C" {
#endif
typedef enum SGFormat { SG_RGBA=0, SG_PDF=1, SG_PNG=2 } SGFormat;
typedef struct SGBrush { uint32_t rgba; } SGBrush;
typedef struct SGStyle { uint32_t font; double size; SGBrush brush; } SGStyle;
int32_t sg_begin(SGContext,uint32_t width,uint32_t height);
int32_t sg_cancel(SGContext);
int32_t sg_rect(SGContext,double x,double y,double w,double h,uint32_t rgba);
int32_t sg_move_to(SGContext,double x,double y);
int32_t sg_line_to(SGContext,double x,double y);
int32_t sg_cubic_to(SGContext,double ax,double ay,double bx,double by,double x,double y);
int32_t sg_close_path(SGContext);
int32_t sg_fill(SGContext,uint32_t rgba,uint32_t even_odd);
int32_t sg_rounded_rect(SGContext,double x,double y,double w,double h,double radius);
int32_t sg_arc(SGContext,double cx,double cy,double rx,double ry,double start,double sweep);
int32_t sg_stroke(SGContext,double width,uint32_t rgba);
int32_t sg_label(SGContext,double x,double baseline,uint32_t font,double size,uint32_t rgba);
int32_t sg_finish(SGContext,uint32_t format);

static inline int32_t sg_upload(SGContext id,const void *data,size_t count){
    if(!data || !count || count>33554432u)return -2;
    uint8_t *dest=sg_input(id,(uint32_t)count);
    if(!dest)return -1;
    memcpy(dest,data,count);
    return 0;
}
static inline uint32_t sg_register_font(SGContext id,const void *data,size_t count){
    return sg_upload(id,data,count)==0?sg_font(id):0;
}
static inline int32_t sg_draw_text(SGContext id,double x,double baseline,SGStyle style,const char *utf8){
    if(!utf8)return -2;
    int32_t rc=sg_upload(id,utf8,strlen(utf8));
    return rc?rc:sg_label(id,x,baseline,style.font,style.size,style.brush.rgba);
}
#ifdef __cplusplus
}
#endif
#endif

#ifndef STAVRO_RENDERER_H
#define STAVRO_RENDERER_H
#ifdef __cplusplus
extern "C" {
#endif
/* Owner thread. Select CPU (0), automatic (1), allow virtual GL (2), or Skia raster (3).
   Result 0 CPU, 1 likely hardware, 2 unverified/software GL, 3 Skia CPU. */
int32_t sg_renderer(SGContext id, uint32_t mode);
int32_t sg_acceleration(SGContext id);
const char *sg_adapter(SGContext id);
#ifdef __cplusplus
}
#endif
#endif

#ifndef STAVRO_SURFACE_H
#define STAVRO_SURFACE_H
#ifdef __cplusplus
extern "C" {
#endif
/* Dedicated current RGBA8 GL framebuffer zero (2), raster diagnostic (3), detach (0). */
int32_t sg_surface_target(SGContext id,uint32_t mode,uint32_t width,uint32_t height);
int32_t sg_surface_store(SGContext id);
int32_t sg_surface_draw(SGContext id,int32_t x,int32_t y,uint32_t width,uint32_t height);
int32_t sg_surface_capture(SGContext id);
/* mode, stores, draws, captures, replacements, source bytes stored */
uint32_t sg_surface_stat(SGContext id,uint32_t key);
#ifdef __cplusplus
}
#endif
#endif

#ifndef STAVRO_SURFACE_LAYERS_H
#define STAVRO_SURFACE_LAYERS_H
#ifdef __cplusplus
extern "C" {
#endif
/* Up to eight opaque layers. Key zero is the legacy surface slot.
   Statistics 6..10 are resident bytes, count, evictions, invalidations and budget. */
int32_t sg_surface_budget(SGContext id,uint32_t bytes);
int32_t sg_surface_put(SGContext id,uint32_t key);
int32_t sg_surface_forget(SGContext id,uint32_t key);
int32_t sg_surface_blit(SGContext id,uint32_t key,int32_t x,int32_t y,uint32_t width,uint32_t height,uint32_t clear);
#ifdef __cplusplus
}
#endif
#endif

#ifndef STAVRO_RASTER_PRESENT_H
#define STAVRO_RASTER_PRESENT_H
#ifdef __cplusplus
extern "C" {
#endif
/* Native only. Borrow tightly packed RGBA8 from a drawn mode-3 target until
   the next context operation. Null for GL or no completed raster frame. */
const uint8_t *sg_surface_pixels(SGContext id);
#ifdef __cplusplus
}
#endif
#endif

#ifndef STAVRO_REGIONS_H
#define STAVRO_REGIONS_H
#ifdef __cplusplus
extern "C" {
#endif
/* sg_node 19 invalidates content, 22 a local rectangle, 23 hides (arg 1)
   or shows, 24 removes a subtree, 25 forces full damage, 26 sets effect
   outset. Query 27 pixels, 28 count, 29..32 bounds by arg, 34 pending.
   sg_finish/sg_render 96 or 97 replays the scene at 1x or 2x. */
int32_t sg_surface_update(SGContext id,uint32_t key,uint32_t highlight);
#ifdef __cplusplus
}
#endif
#endif
