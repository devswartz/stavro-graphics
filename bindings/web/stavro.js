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
    ...retainedSurface(canvas,guard,bytes),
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
  }catch{}
  return loadGraphics();
}

// A dedicated host canvas. Rust owns the eviction policy. Detach deleted textures from the read FBO.
function retainedSurface(canvas,guard,bytes){
  const textures=new Map();
  let g,framebuffer,width,height;
  const ready=()=>g&&!g.isContextLost()&&g.drawingBufferWidth===width&&
    g.drawingBufferHeight===height&&g.getError()===g.NO_ERROR;
  function close(){
    if(g){
      g.deleteFramebuffer(framebuffer);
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
      framebuffer=g.createFramebuffer();
      if(framebuffer&&ready())return 1;
      close();return 0;
    }),
    surface_remove:guard(key=>{
      if(!ready()||!textures.has(key))return 0;
      g.bindFramebuffer(g.READ_FRAMEBUFFER,framebuffer);
      g.framebufferTexture2D(g.READ_FRAMEBUFFER,g.COLOR_ATTACHMENT0,g.TEXTURE_2D,null,0);
      g.deleteTexture(textures.get(key));
      textures.delete(key);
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
      g.bindFramebuffer(g.READ_FRAMEBUFFER,framebuffer);
      g.framebufferTexture2D(g.READ_FRAMEBUFFER,g.COLOR_ATTACHMENT0,g.TEXTURE_2D,texture,0);
      return +(g.checkFramebufferStatus(g.READ_FRAMEBUFFER)===g.FRAMEBUFFER_COMPLETE&&ready());
    }),
    surface_draw:guard((key,sw,sh,x,y,w,h,clear)=>{
      if(!ready())return 0;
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
