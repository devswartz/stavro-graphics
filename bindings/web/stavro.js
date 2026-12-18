export async function loadGraphics(url = new URL("./stavro.wasm", import.meta.url)) {
  const response = await fetch(url);
  if (!response.ok) throw new Error("SDK download failed");
  const { instance } = await WebAssembly.instantiate(await response.arrayBuffer(), {});
  const api = instance.exports;
  if (api.sg_abi() !== 1) throw new Error("Invalid SDK ABI");
  return api;
}

function check(code) {
  if (code) throw new Error("Stavro drawing error "+code);
}
function uint(n){
  if(!Number.isInteger(n)||n<0||n>0xffffffff)throw new RangeError("Expected uint32");
  return n;
}
function upload(sdk,id,bytes){
  if(!bytes.length || bytes.length>33554432)throw new RangeError("Invalid upload length");
  const p=sdk.sg_input(uint(id),bytes.length);
  if(!p)throw new Error("Invalid upload");
  new Uint8Array(sdk.memory.buffer,p,bytes.length).set(bytes);
}
export function registerFont(sdk,id,bytes){
  upload(sdk,id,bytes);
  const font=sdk.sg_font(id);
  if(!font)throw new Error("Invalid font");
  return font;
}
export class Painter {
  #sdk; #id;
  constructor(sdk,id,width,height){
    this.#sdk=sdk;
    check(sdk.sg_begin(uint(id),uint(width),uint(height)));
    this.#id=id;
  }
  rect(x,y,w,h,b){check(this.#sdk.sg_rect(this.#id,x,y,w,h,uint(b.rgba)))}
  moveTo(x,y){check(this.#sdk.sg_move_to(this.#id,x,y))}
  lineTo(x,y){check(this.#sdk.sg_line_to(this.#id,x,y))}
  cubicTo(a,b,c,d,x,y){check(this.#sdk.sg_cubic_to(this.#id,a,b,c,d,x,y))}
  closePath(){check(this.#sdk.sg_close_path(this.#id))}
  fill(b,rule="winding"){
    if(rule!=="winding" && rule!=="evenOdd")throw new RangeError("Invalid fill rule");
    check(this.#sdk.sg_fill(this.#id,uint(b.rgba),rule==="evenOdd"?1:0))
  }
  roundedRect(x,y,w,h,radius){check(this.#sdk.sg_rounded_rect(this.#id,x,y,w,h,radius))}
  arc(cx,cy,rx,ry,start,sweep){check(this.#sdk.sg_arc(this.#id,cx,cy,rx,ry,start,sweep))}
  ellipse(cx,cy,rx,ry){this.arc(cx,cy,rx,ry,0,360)}
  stroke(width,b){check(this.#sdk.sg_stroke(this.#id,width,uint(b.rgba)))}
  text(x,y,style,value){
    upload(this.#sdk,this.#id,new TextEncoder().encode(value));
    check(this.#sdk.sg_label(this.#id,x,y,uint(style.font),style.size,uint(style.brush.rgba)));
  }
  finish(format){
    const mode=["rgba","pdf","png"].indexOf(format);
    const sdk=this.#sdk,id=this.#id;
    this.#id=0;
    check(sdk.sg_finish(id,mode));
    const p=sdk.sg_output(id),size=sdk.sg_length(id);
    return new Uint8Array(sdk.memory.buffer,p,size).slice();
  }
  cancel(){
    if(this.#id)check(this.#sdk.sg_cancel(this.#id));
    this.#id=0;
  }
}

// Optional WebGL2 compositor. Plain loadGraphics retains an import-free module.
export async function loadAccelerated(canvas){
  return instantiateCompositor(canvas,retainedSurface);
}
async function instantiateCompositor(canvas,factory){
  let api,gl,program,frame,src,dst,buffer,width,height,kind=0,name="",refs=0;
  const bytes=(p,n)=>new Uint8Array(api.memory.buffer,p,n);
  function init(){
    gl=document.createElement("canvas").getContext("webgl2",{antialias:false});
    if(!gl)return false;
    const ext=gl.getExtension("WEBGL_debug_renderer_info");
    name=String(gl.getParameter(ext?ext.UNMASKED_RENDERER_WEBGL:gl.RENDERER));
    kind=/nvidia|geforce|radeon|amd |intel|apple m|apple gpu|adreno|mali/i.test(name)&&
      !/software|llvmpipe|softpipe|swiftshader|basic render|virtual|svga|warp|virgl/i.test(name)?1:2;
    program=gl.createProgram();
    function shader(type,source){
      const s=gl.createShader(type);
      gl.shaderSource(s,source);
      gl.compileShader(s);
      if(!gl.getShaderParameter(s,gl.COMPILE_STATUS))throw Error("shader");
      gl.attachShader(program,s);
      gl.deleteShader(s);
    }
    // Row zero is stored at GL y=0 for both textures and readback.
    shader(gl.VERTEX_SHADER,`#version 300 es
    layout(location=0) in vec2 pos;
    layout(location=1) in vec2 tex;
    layout(location=2) in vec2 shade;
    uniform vec2 size,sourceSize;
    out vec2 uv,la;
    void main(){ gl_Position=vec4(2.0*pos/size-1.0,0.,1.); uv=tex/sourceSize; la=shade/255.; }`);
    shader(gl.FRAGMENT_SHADER,`#version 300 es
    precision highp float;
    uniform sampler2D page;
    in vec2 uv,la;
    out vec4 color;
    void main(){color=texture(page,uv)*vec4(vec3(la.x),1.)*la.y;}`);
    gl.linkProgram(program);
    if(!gl.getProgramParameter(program,gl.LINK_STATUS))throw Error("program");
    gl.useProgram(program);
    buffer=gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER,buffer);
    for(let i=0;i<3;i++){
      gl.enableVertexAttribArray(i);
      gl.vertexAttribPointer(i,2,gl.FLOAT,false,24,i*8);
    }
    frame=gl.createFramebuffer();src=gl.createTexture();dst=gl.createTexture();
    gl.bindFramebuffer(gl.FRAMEBUFFER,frame);
    gl.enable(gl.SCISSOR_TEST);gl.enable(gl.BLEND);gl.disable(gl.DITHER);
    gl.blendFunc(gl.ONE,gl.ONE_MINUS_SRC_ALPHA);
    return !gl.getError();
  }
  function upload(texture,w,h,p){
    gl.bindTexture(gl.TEXTURE_2D,texture);
    gl.texParameteri(gl.TEXTURE_2D,gl.TEXTURE_MIN_FILTER,gl.LINEAR);
    for(const axis of [gl.TEXTURE_WRAP_S,gl.TEXTURE_WRAP_T])gl.texParameteri(gl.TEXTURE_2D,axis,gl.CLAMP_TO_EDGE);
    gl.texImage2D(gl.TEXTURE_2D,0,gl.RGBA,w,h,0,gl.RGBA,gl.UNSIGNED_BYTE,bytes(p,w*h*4));
  }
  const guard=f=>(...args)=>{try{return f(...args)}catch{return 0}};
  const compositor={
    ...factory(canvas,guard,bytes),
    open:guard(p=>{
      if(!refs && (!gl||gl.isContextLost()||!program) && !init()){program=null;return 0}
      if(gl.isContextLost())return 0;
      bytes(p,160).set(new TextEncoder().encode(name.replace(/[^ -~]/g,"?")).slice(0,159));
      refs++;return kind;
    }),
    close(){
      if(--refs===0){
        gl.deleteFramebuffer(frame);gl.deleteTexture(src);gl.deleteTexture(dst);
        gl.deleteProgram(program);gl.deleteBuffer(buffer);
        program=null;gl.getExtension("WEBGL_lose_context")?.loseContext();gl=null;
      }
    },
    begin:guard((w,h,p,c)=>{
      width=w;height=h;
      upload(dst,w,h,p);
      gl.framebufferTexture2D(gl.FRAMEBUFFER,gl.COLOR_ATTACHMENT0,gl.TEXTURE_2D,dst,0);
      gl.viewport(0,0,w,h);
      const [l,t,r,b]=Array.from(new Float32Array(api.memory.buffer,c,4),v=>Math.ceil(v-.5));
      gl.scissor(l,t,r-l,b-t);
      gl.uniform2f(gl.getUniformLocation(program,"size"),w,h);
      return +(gl.checkFramebufferStatus(gl.FRAMEBUFFER)===gl.FRAMEBUFFER_COMPLETE&&!gl.getError());
    }),
    triangles:guard((w,h,p,v,n)=>{
      upload(src,w,h,p);
      gl.uniform2f(gl.getUniformLocation(program,"sourceSize"),w,h);
      gl.bufferData(gl.ARRAY_BUFFER,new Float32Array(api.memory.buffer,v,n*6),gl.STREAM_DRAW);
      gl.drawArrays(gl.TRIANGLES,0,n);
      return +(!gl.isContextLost()&&!gl.getError());
    }),
    finish:guard(p=>{
      gl.readPixels(0,0,width,height,gl.RGBA,gl.UNSIGNED_BYTE,bytes(p,width*height*4));
      return +(!gl.isContextLost()&&!gl.getError());
    })
  };
  try{
    const response=await fetch(new URL("./compositor.wasm",import.meta.url));
    const {instance}=await WebAssembly.instantiate(await response.arrayBuffer(),{compositor});
    api=instance.exports;
    if(api.sg_abi()===1)return api;
  }catch(error){if(factory!==retainedSurface)throw error}
  if(factory!==retainedSurface)throw Error("Invalid SDK ABI");
  return loadGraphics();
}

// A dedicated host canvas. Rust owns the eviction policy. Detach deleted textures from the read FBO.
function retainedSurface(canvas,guard,bytes,quad=false){
  const textures=new Map();
  let g,framebuffer,width,height,program,rect;
  const ready=()=>g&&!g.isContextLost()&&g.drawingBufferWidth===width&&
    g.drawingBufferHeight===height&&g.getError()===g.NO_ERROR;
  function close(){
    if(g){
      if(program)g.deleteProgram(program);
      program=rect=null;
      if(framebuffer)g.deleteFramebuffer(framebuffer);
      for(const texture of textures.values())g.deleteTexture(texture);
      textures.clear();
      framebuffer=g=null;
    }
  }
  return {
    surface_open:guard((w,h)=>{
      if(g||!canvas||canvas.width!==w||canvas.height!==h)return 0;
      g=canvas.getContext("webgl2",{antialias:false,preserveDrawingBuffer:true});
      if(!g)return 0;
      width=w;height=h;
      if(quad){
        // Sample a source texture into the canvas. Never bind a read FBO on
        // the fallback path, even when the browser has just changed devices.
        program=g.createProgram();
        const compile=(type,source)=>{
          const shader=g.createShader(type);
          g.shaderSource(shader,source);
          g.compileShader(shader);
          g.attachShader(program,shader);
          g.deleteShader(shader);
        };
        compile(g.VERTEX_SHADER,`#version 300 es
          uniform vec4 rect;
          out vec2 uv;
          void main(){
            uv=vec2(float(gl_VertexID & 1),float(gl_VertexID >> 1));
            vec2 p=rect.xy+uv*rect.zw;
            gl_Position=vec4(p.x*2.0-1.0,1.0-p.y*2.0,0.0,1.0);
          }`);
        compile(g.FRAGMENT_SHADER,`#version 300 es
          precision highp float;
          in vec2 uv;
          uniform sampler2D page;
          out vec4 color;
          void main(){color=texture(page,uv);}`);
        g.linkProgram(program);
        if(!g.getProgramParameter(program,g.LINK_STATUS))return 0;
        g.useProgram(program);
        rect=g.getUniformLocation(program,"rect");
        g.viewport(0,0,w,h);
        g.disable(g.DITHER);
        return +ready();
      }
      framebuffer=g.createFramebuffer();
      if(framebuffer&&ready())return 1;
      close();return 0;
    }),
    surface_remove:guard(key=>{
      if(!ready()||!textures.has(key))return 0;
      if(!quad){
        g.bindFramebuffer(g.READ_FRAMEBUFFER,framebuffer);
        g.framebufferTexture2D(g.READ_FRAMEBUFFER,g.COLOR_ATTACHMENT0,g.TEXTURE_2D,null,0);
      }
      g.deleteTexture(textures.get(key));
      textures.delete(key);
      return +ready();
    }),
    surface_patch:guard((key,x,y,w,h,p)=>{
      if(!ready()||!textures.has(key))return 0;
      g.bindTexture(g.TEXTURE_2D,textures.get(key));
      g.texSubImage2D(g.TEXTURE_2D,0,x,y,w,h,g.RGBA,g.UNSIGNED_BYTE,bytes(p,w*h*4));
      return +ready();
    }),
    surface_store:guard((key,w,h,p)=>{
      if(!ready()||textures.has(key))return 0;
      const texture=g.createTexture();
      if(!texture)return 0;
      textures.set(key,texture);
      if(!ready())return 0;
      g.bindTexture(g.TEXTURE_2D,texture);
      g.texParameteri(g.TEXTURE_2D,g.TEXTURE_MIN_FILTER,g.LINEAR);
      g.texImage2D(g.TEXTURE_2D,0,g.RGBA8,w,h,0,g.RGBA,g.UNSIGNED_BYTE,bytes(p,w*h*4));
      if(quad){
        g.texParameteri(g.TEXTURE_2D,g.TEXTURE_WRAP_S,g.CLAMP_TO_EDGE);
        g.texParameteri(g.TEXTURE_2D,g.TEXTURE_WRAP_T,g.CLAMP_TO_EDGE);
        return +ready();
      }
      g.bindFramebuffer(g.READ_FRAMEBUFFER,framebuffer);
      g.framebufferTexture2D(g.READ_FRAMEBUFFER,g.COLOR_ATTACHMENT0,g.TEXTURE_2D,texture,0);
      return +(g.checkFramebufferStatus(g.READ_FRAMEBUFFER)===g.FRAMEBUFFER_COMPLETE&&ready());
    }),
    surface_draw:guard((key,sw,sh,x,y,w,h,clear)=>{
      if(!ready())return 0;
      if(quad){
        g.bindFramebuffer(g.FRAMEBUFFER,null);
        if(clear){g.clearColor(1,1,1,1);g.clear(g.COLOR_BUFFER_BIT)}
        g.bindTexture(g.TEXTURE_2D,textures.get(key));
        g.uniform4f(rect,x/width,y/height,w/width,h/height);
        g.drawArrays(g.TRIANGLE_STRIP,0,4);
        g.flush();
        return +ready();
      }
      g.bindFramebuffer(g.DRAW_FRAMEBUFFER,null);
      if(clear){g.clearColor(1,1,1,1);g.clear(g.COLOR_BUFFER_BIT)}
      g.bindFramebuffer(g.READ_FRAMEBUFFER,framebuffer);
      g.framebufferTexture2D(g.READ_FRAMEBUFFER,g.COLOR_ATTACHMENT0,g.TEXTURE_2D,textures.get(key),0);
      g.blitFramebuffer(0,0,sw,sh,x,height-y,x+w,height-y-h,g.COLOR_BUFFER_BIT,g.LINEAR);
      g.flush();
      return +ready();
    }),
    surface_capture:guard(p=>{
      if(!ready())return 0;
      g.bindFramebuffer(g.READ_FRAMEBUFFER,null);
      const row=width*4,out=bytes(p,row*height),tmp=new Uint8Array(out.length);
      g.readPixels(0,0,width,height,g.RGBA,g.UNSIGNED_BYTE,tmp);
      for(let i=0;i<height;i++)out.set(tmp.subarray(i*row,(i+1)*row),(height-i-1)*row);
      return +ready();
    }),
    surface_close:guard(close)
  };
}

// Browser presentation uses the existing Wasm cache and draw validation.
// Each context type needs a dedicated canvas. The host mounts the active one.
export async function loadPresentation(canvases,preference="auto"){
  const order=["webgpu","webgl2","cpu"];
  if(!["auto",...order].includes(preference)||new Set(order.map(k=>canvases[k])).size!==3||
      !order.every(k=>canvases[k] instanceof HTMLCanvasElement))throw new TypeError("Three distinct host canvases required");
  let start=preference==="auto"?0:order.indexOf(preference);
  let current=null,gpu=null,disposed=false,close=()=>{};
  const state={
    get canvas(){return current?canvases[current]:null},
    get backend(){return current||"none"},
    get adapter(){return current==="webgpu"?gpu.name:current==="webgl2"?"WebGL2":current==="cpu"?"Canvas 2D":"none"},
    onloss:null,
    dispose(){
      disposed=true;
      close();
      gpu?.destroy();
      canvases.webgl2.removeEventListener("webglcontextlost",glLost);
    }
  };
  function fail(index){
    if(disposed||index<start)return;
    start=index+1;
    if(current===order[index])queueMicrotask(()=>{
      if(!disposed&&current===order[index])state.onloss?.();
    });
  }
  function glLost(){fail(1)}
  if(start===0){
    try{gpu=await prepareWebGPU(canvases.webgpu,()=>fail(0))}
    catch{start=1}
  }
  canvases.webgl2.addEventListener("webglcontextlost",glLost);
  function factory(_,guard,bytes){
    const drivers=[gpu?.driver(guard,bytes),retainedSurface(canvases.webgl2,guard,bytes,true),rasterSurface(canvases.cpu,guard,bytes)];
    let active=-1;
    close=()=>{
      if(active>=0)drivers[active].surface_close();
      active=-1;current=null;
    };
    const imports={
      surface_open:guard((w,h)=>{
        if(disposed||active>=0)return 0;
        for(let i=start;i<drivers.length;i++){
          const canvas=canvases[order[i]];
          canvas.width=w;canvas.height=h;
          if(drivers[i]?.surface_open(w,h)){
            active=i;current=order[i];return 1;
          }
          drivers[i]?.surface_close();
        }
        return 0;
      }),
      surface_close:close
    };
    for(const op of ["surface_patch","surface_store","surface_draw","surface_remove","surface_capture"]){
      imports[op]=guard((...args)=>{
        if(active<start||disposed)return 0;
        const ok=drivers[active][op](...args);
        if(!ok&&op!=="surface_capture")fail(active);
        return ok;
      });
    }
    return imports;
  }
  try{
    state.sdk=await instantiateCompositor(null,factory);
    if(!state.sdk.sg_surface_target)throw Error("Missing browser compositor");
    return state;
  }catch(error){state.dispose();throw error}
}

// Synchronous diagnostics are explicit and only valid in the drawing task.
function snapshot(canvas,bytes,p){
  const dst=document.createElement("canvas");
  dst.width=canvas.width;dst.height=canvas.height;
  const ctx=dst.getContext("2d",{willReadFrequently:true});
  ctx.drawImage(canvas,0,0);
  const rgba=ctx.getImageData(0,0,dst.width,dst.height).data;
  bytes(p,rgba.length).set(rgba);
  return 1;
}
function rasterSurface(canvas,guard,bytes){
  let ctx,w,h;
  const layers=new Map();
  const ready=()=>ctx&&canvas.width===w&&canvas.height===h&&!ctx.isContextLost?.();
  return {
    surface_open:guard((width,height)=>{
      w=width;h=height;
      ctx=canvas.getContext("2d",{alpha:false,willReadFrequently:true});
      return +!!ready();
    }),
    surface_patch:guard((key,x,y,w,h,p)=>{
      if(!ready()||!layers.has(key))return 0;
      const patch=new ImageData(new Uint8ClampedArray(bytes(p,w*h*4)),w,h);
      layers.get(key).getContext("2d").putImageData(patch,x,y);
      return 1;
    }),
    surface_store:guard((key,sw,sh,p)=>{
      if(!ready())return 0;
      const layer=document.createElement("canvas");
      layer.width=sw;layer.height=sh;
      const image=new ImageData(new Uint8ClampedArray(bytes(p,sw*sh*4)),sw,sh);
      layer.getContext("2d",{willReadFrequently:true}).putImageData(image,0,0);
      layers.set(key,layer);
      return 1;
    }),
    surface_remove:guard(key=>+layers.delete(key)),
    surface_draw:guard((key,sw,sh,x,y,dw,dh,clear)=>{
      if(!ready())return 0;
      if(clear){ctx.fillStyle="white";ctx.fillRect(0,0,w,h)}
      ctx.drawImage(layers.get(key),x,y,dw,dh);
      return 1;
    }),
    surface_capture:guard(p=>ready()?snapshot(canvas,bytes,p):0),
    surface_close(){layers.clear();ctx=null}
  };
}

async function prepareWebGPU(canvas,fail){
  const adapter=await navigator.gpu?.requestAdapter();
  const context=adapter&&canvas.getContext("webgpu");
  if(!context)throw Error("WebGPU unavailable");
  const device=await adapter.requestDevice();
  let lost=false;
  function invalidate(){lost=true;fail()}
  device.lost.then(invalidate);
  device.addEventListener("uncapturederror",invalidate);
  try{
    const format=navigator.gpu.getPreferredCanvasFormat();
    const module=device.createShaderModule({code:`
      @group(0) @binding(0) var page:texture_2d<f32>;
      @group(0) @binding(1) var linearSampler:sampler;
      @group(0) @binding(2) var<uniform> rect:vec4f;
      struct Vertex { @builtin(position) position:vec4f, @location(0) uv:vec2f }
      @vertex fn vertex(@builtin(vertex_index) i:u32) -> Vertex {
        let uv=vec2f(f32(i&1u),f32(i>>1u));
        let p=rect.xy+uv*rect.zw;
        return Vertex(vec4f(p.x*2-1,1-p.y*2,0,1),uv);
      }
      @fragment fn fragment(v:Vertex)->@location(0) vec4f {
        return textureSample(page,linearSampler,v.uv);
      }`});
    const pipeline=await device.createRenderPipelineAsync({
      layout:"auto",vertex:{module,entryPoint:"vertex"},
      fragment:{module,entryPoint:"fragment",targets:[{format}]},
      primitive:{topology:"triangle-strip"}
    });
    const sampler=device.createSampler({minFilter:"linear",magFilter:"linear"});
    const rect=device.createBuffer({size:16,usage:GPUBufferUsage.UNIFORM|GPUBufferUsage.COPY_DST});
    const limit=device.limits.maxTextureDimension2D;
    const info=adapter.info;
    return {
      name:info?.description||[info?.vendor,info?.architecture].filter(Boolean).join(" ")||"WebGPU adapter",
      destroy(){device.destroy()},
      driver(guard,bytes){
        let width,height,open=false;
        const layers=new Map();
        const ready=()=>open&&!lost&&canvas.width===width&&canvas.height===height;
        return {
          surface_open:guard((w,h)=>{
            if(lost||Math.max(w,h)>limit)return 0;
            context.configure({device,format,alphaMode:"opaque"});
            width=w;height=h;open=true;
            return 1;
          }),
          surface_patch:guard((key,x,y,w,h,p)=>{
            if(!ready()||!layers.has(key))return 0;
            device.queue.writeTexture({texture:layers.get(key).texture,origin:[x,y]},bytes(p,w*h*4),{bytesPerRow:w*4},[w,h]);
            return 1;
          }),
          surface_store:guard((key,w,h,p)=>{
            if(!ready()||Math.max(w,h)>limit)return 0;
            const texture=device.createTexture({size:[w,h],format:"rgba8unorm",
              usage:GPUTextureUsage.TEXTURE_BINDING|GPUTextureUsage.COPY_DST});
            try{
              device.queue.writeTexture({texture},bytes(p,w*h*4),{bytesPerRow:w*4},[w,h]);
              const group=device.createBindGroup({layout:pipeline.getBindGroupLayout(0),entries:[
                {binding:0,resource:texture.createView()},{binding:1,resource:sampler},
                {binding:2,resource:{buffer:rect}}]});
              layers.set(key,{texture,group});
              return 1;
            }catch(error){texture.destroy();throw error}
          }),
          surface_remove:guard(key=>{
            if(!ready())return 0;
            layers.get(key).texture.destroy();
            return +layers.delete(key);
          }),
          surface_draw:guard((key,sw,sh,x,y,w,h,clear)=>{
            if(!ready())return 0;
            device.queue.writeBuffer(rect,0,new Float32Array([x/width,y/height,w/width,h/height]));
            const encoder=device.createCommandEncoder();
            const pass=encoder.beginRenderPass({colorAttachments:[{
              view:context.getCurrentTexture().createView(),loadOp:clear?"clear":"load",
              clearValue:[1,1,1,1],storeOp:"store"}]});
            pass.setPipeline(pipeline);
            pass.setBindGroup(0,layers.get(key).group);
            pass.draw(4);
            pass.end();
            device.queue.submit([encoder.finish()]);
            return 1;
          }),
          surface_capture:guard(p=>ready()?snapshot(canvas,bytes,p):0),
          surface_close:guard(()=>{
            for(const layer of layers.values())layer.texture.destroy();
            layers.clear();
            if(open)context.unconfigure();
            open=false;
          })
        };
      }
    };
  }catch(error){device.destroy();throw error}
}
