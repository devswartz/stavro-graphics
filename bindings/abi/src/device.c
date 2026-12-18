// Owner-thread offscreen GL context. No application window, event loop or swap.
// Preserve the embedding application's current context around every SDK call.
#include <stdlib.h>
#if defined(_WIN32)
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <GL/gl.h>
typedef struct {HWND win;HDC dc,oldDC;HGLRC ctx,old;} Device;
static int init(Device *d){
    d->win=CreateWindowW(L"STATIC",L"",WS_POPUP,0,0,1,1,NULL,NULL,GetModuleHandleW(NULL),NULL);
    if(!d->win || !(d->dc=GetDC(d->win)))return 0;
    PIXELFORMATDESCRIPTOR p={0};
    p.nSize=sizeof(p);p.nVersion=1;p.dwFlags=PFD_DRAW_TO_WINDOW|PFD_SUPPORT_OPENGL;
    p.iPixelType=PFD_TYPE_RGBA;p.cColorBits=32;p.cAlphaBits=8;
    int format=ChoosePixelFormat(d->dc,&p);
    if(!format || !SetPixelFormat(d->dc,format,&p))return 0;
    d->ctx=wglCreateContext(d->dc);return d->ctx!=NULL;
}
int stavro_enter(Device *d){
    d->old=wglGetCurrentContext();d->oldDC=wglGetCurrentDC();
    if(wglMakeCurrent(d->dc,d->ctx))return 1;
    wglMakeCurrent(d->oldDC,d->old);return 0;
}
void stavro_leave(Device*d){wglMakeCurrent(d->oldDC,d->old);}
static void release(Device*d){
    if(d->ctx)wglDeleteContext(d->ctx);
    if(d->dc)ReleaseDC(d->win,d->dc);
    if(d->win)DestroyWindow(d->win);
}
#elif defined(__APPLE__)
#define GL_SILENCE_DEPRECATION
#include <OpenGL/OpenGL.h>
#include <OpenGL/gl3.h>
typedef struct {CGLContextObj ctx,old;} Device;
static int init(Device*d){
    CGLPixelFormatAttribute attrs[]={kCGLPFAOpenGLProfile,(CGLPixelFormatAttribute)kCGLOGLPVersion_3_2_Core,kCGLPFAAccelerated,0};
    CGLPixelFormatObj fmt=NULL;GLint n=0;
    if(CGLChoosePixelFormat(attrs,&fmt,&n)!=kCGLNoError||!fmt)return 0;
    CGLError err=CGLCreateContext(fmt,NULL,&d->ctx);CGLReleasePixelFormat(fmt);return err==kCGLNoError;
}
int stavro_enter(Device*d){d->old=CGLGetCurrentContext();return CGLSetCurrentContext(d->ctx)==kCGLNoError;}
void stavro_leave(Device*d){CGLSetCurrentContext(d->old);}
static void release(Device*d){if(d->ctx)CGLReleaseContext(d->ctx);}
#else
#include <GL/glx.h>
typedef struct { Display *display,*prior; GLXContext ctx,old; GLXDrawable draw,read; GLXPbuffer buffer;} Device;
static int init(Device*d){
    Display *x=d->display=XOpenDisplay(NULL);
    int major,minor;
    if(!x||!glXQueryVersion(x,&major,&minor)||(major==1 && minor<3))return 0;
    int n=0,attrs[]={GLX_DRAWABLE_TYPE,GLX_PBUFFER_BIT,GLX_RENDER_TYPE,GLX_RGBA_BIT,GLX_RED_SIZE,8,GLX_ALPHA_SIZE,8,None};
    GLXFBConfig *f=glXChooseFBConfig(x,DefaultScreen(x),attrs,&n);
    if(!f || n<1){if(f)XFree(f);return 0;}
    int size[]={GLX_PBUFFER_WIDTH,1,GLX_PBUFFER_HEIGHT,1,None};
    d->buffer=glXCreatePbuffer(x,f[0],size);
    d->ctx=glXCreateNewContext(x,f[0],GLX_RGBA_TYPE,NULL,True);
    XFree(f);return d->buffer && d->ctx;
}
int stavro_enter(Device*d){
    d->old=glXGetCurrentContext();d->prior=glXGetCurrentDisplay();
    d->draw=glXGetCurrentDrawable();d->read=glXGetCurrentReadDrawable();
    return glXMakeContextCurrent(d->display,d->buffer,d->buffer,d->ctx);
}
void stavro_leave(Device*d){glXMakeContextCurrent(d->prior?d->prior:d->display,d->draw,d->read,d->old);}
static void release(Device*d){
    if(d->ctx)glXDestroyContext(d->display,d->ctx);
    if(d->buffer)glXDestroyPbuffer(d->display,d->buffer);
    if(d->display)XCloseDisplay(d->display);
}
#endif
void stavro_free(Device*d){release(d);free(d);}
Device* stavro_device(void){
    Device*d=calloc(1,sizeof(Device));if(!d)return NULL;
    if(!init(d)){stavro_free(d);return NULL;}return d;
}
const unsigned char* stavro_name(void){return glGetString(GL_RENDERER);}

// Use the same provider that created the current context. A Skia build with
// portable GL support need not include its own GLX entry-point resolver.
#ifdef __APPLE__
#include <dlfcn.h>
#endif
const void *stavro_proc(const char *name){
#if defined(_WIN32)
    PROC proc=wglGetProcAddress(name);
    if(proc && (ULONG_PTR)proc>3 && (ULONG_PTR)proc!=(ULONG_PTR)-1)return (const void*)proc;
    return (const void*)GetProcAddress(GetModuleHandleW(L"opengl32.dll"),name);
#elif defined(__APPLE__)
    return dlsym(RTLD_DEFAULT,name);
#else
    return (const void*)glXGetProcAddressARB((const GLubyte*)name);
#endif
}
