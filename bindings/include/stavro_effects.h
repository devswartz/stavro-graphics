#pragma once
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Absolute host timeline in ms. Holds endpoints. Zero duration steps at
   start. Easing 0 linear, 1 smooth, 2 ease out. Invalid input returns NaN. */
double sg_effect_v1(double elapsed, double start, uint32_t duration,
                    uint32_t easing, double from, double to);
#ifdef __cplusplus
}
#endif
