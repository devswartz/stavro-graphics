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
