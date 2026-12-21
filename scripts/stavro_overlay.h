#pragma once
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Diagnostic library only. Set before a frame on the destination owner thread.
   Bits 1 CPU repaint, 2 uploaded texture coverage, 4 changed mesh bounds.
   Zero clears all. Returns 0 success, -1 invalid context, -2 no native target,
   -3 invalid flags or busy. Settings expire with the target. */
int32_t sg_overlay_v1(uint32_t id,uint32_t mask);
#ifdef __cplusplus
}
#endif
