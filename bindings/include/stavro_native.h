#ifndef STAVRO_NATIVE_H
#define STAVRO_NATIVE_H
#include "stavro.h"
#ifdef __cplusplus
extern "C" {
#endif
/* Trusted native UI host only. The window and display must remain live and
   dedicated to this context through sg_surface_target(id,0,0,0) or destruction.
   4 DX12 (0, HWND), 5 Metal (0, NSView*), 6 Vulkan (Display*, X11 Window),
   7 Metal (0, UIView*), 8 Vulkan (0, ANativeWindow*). */
int32_t sg_native_target(SGContext id,uint32_t mode,uint32_t width,uint32_t height,
                         uintptr_t display,uintptr_t window);
/* Opt-in, exclusive destination cache. sg_finish with this format
   returns 1 for a pending native frame, 0 for regional CPU output,
   negative on invalid input. Only the host calls present. */
#define SG_RETAINED 98
int32_t sg_native_present(SGContext id);
const char *sg_native_adapter(SGContext id);
uint32_t sg_native_kind(SGContext id);
#ifdef __cplusplus
}
#endif
#endif
