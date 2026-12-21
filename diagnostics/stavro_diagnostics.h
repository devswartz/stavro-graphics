#pragma once
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* Diagnostic builds only. Use the drawing thread. 0 version, 1 enable(0/1),
   2 frame ID, 3 drain up to eight UTF-8 bytes packed little-endian, zero
   padded, 4 clear, 5 dropped lines. Unknown op returns UINT64_MAX.
   Stop preserves data. Clear preserves enable state. Max queued 32 KiB. */
uint64_t sg_diagnostics_v1(uint32_t op,uint64_t value);
#ifdef __cplusplus
}
#endif
