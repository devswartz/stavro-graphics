"""Linux CI rendering test with a real GLX context, including software GL."""
import ctypes as c,struct,sys
sdk=c.CDLL(sys.argv[1])
sdk.sg_input.restype=c.c_void_p
sdk.sg_adapter.restype=c.c_char_p
sdk.sg_output.restype=c.c_void_p
ctx=sdk.sg_create(1)
for mode in [2,0,2,0]:
    selected=sdk.sg_renderer(ctx,mode)
    print('GLX requested',mode,'selected',selected,'adapter',sdk.sg_adapter(ctx),flush=True)
    if mode==2 and selected not in (1,2):raise RuntimeError('Missing GLX device')
    if mode==0 and selected!=0:raise RuntimeError('CPU selection')
    ops=struct.pack('<24I',30,1,2,2,0,0,0,0,*([0x4455ffff]*4),0,0,0,0,33,1,0,0,8,8,255,0)
    c.memmove(sdk.sg_input(ctx,len(ops)),ops,len(ops))
    if sdk.sg_render(ctx,8,8,0) or sdk.sg_acceleration(ctx)!=selected:raise RuntimeError('inactive compositor')
    if c.string_at(sdk.sg_output(ctx),256)!=bytes([68,85,255,255])*64:raise RuntimeError('GLX output')
if sdk.sg_destroy(ctx):raise RuntimeError('teardown')
