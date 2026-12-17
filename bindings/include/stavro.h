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
