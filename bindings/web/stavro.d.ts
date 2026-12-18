export interface Graphics {
  sg_text(id:number,op:number,a:number,b:number,c:number,d:number):number;
  memory: WebAssembly.Memory;
  sg_abi(): number;
  sg_version(): number;
  sg_commit(): number;
  sg_create(abi: number): number;
  sg_destroy(id: number): number;
  sg_input(id: number, bytes: number): number;
  sg_font(id: number): number;
  sg_advance(id: number, font: number, scalar: number, size: number): number;
  sg_node(ctx:number,op:number,id:number,arg:number,x:number,y:number,w:number,h:number,scale:number):number;
  sg_view(id:number,op:number,ms:number,x:number,y:number,k:number,duration:number,curve:number):number;
  sg_animate(id:number,channel:number,op:number,ms:number,value:number,duration:number,curve:number):number;
  sg_render(id: number, width: number, height: number, format: number): number;
  sg_output(id: number): number;
  sg_length(id: number): number;
}
export function loadGraphics(url?: URL): Promise<Graphics>;

export type SurfaceFormat = "rgba" | "pdf" | "png";
export interface Brush { readonly rgba: number }
export interface TextStyle { readonly font:number; readonly size:number; readonly brush:Brush }
export class Painter {
  constructor(sdk:Graphics, context:number, width:number, height:number);
  rect(x:number,y:number,w:number,h:number,brush:Brush):void;
  moveTo(x:number,y:number):void;
  lineTo(x:number,y:number):void;
  cubicTo(ax:number,ay:number,bx:number,by:number,x:number,y:number):void;
  closePath():void;
  fill(brush:Brush,rule?:"winding"|"evenOdd"):void;
  roundedRect(x:number,y:number,w:number,h:number,radius:number):void;
  arc(cx:number,cy:number,rx:number,ry:number,start:number,sweep:number):void;
  ellipse(cx:number,cy:number,rx:number,ry:number):void;
  stroke(width:number,brush:Brush):void;
  text(x:number,baseline:number,style:TextStyle,value:string):void;
  finish(format:SurfaceFormat):Uint8Array;
  cancel():void;
}
export function registerFont(sdk:Graphics,id:number,bytes:Uint8Array):number;

export interface Graphics {
  sg_renderer(id:number,mode:number):number;
  sg_acceleration(id:number):number;
  sg_adapter(id:number):number;
}
export function loadAccelerated():Promise<Graphics>;
export function loadAccelerated(canvas:HTMLCanvasElement):Promise<Graphics>;
export interface Graphics {
  sg_surface_target(id:number,mode:number,width:number,height:number):number;
  sg_surface_store(id:number):number;
  sg_surface_draw(id:number,x:number,y:number,width:number,height:number):number;
  sg_surface_capture(id:number):number;
  sg_surface_stat(id:number,key:number):number;
}
export interface Graphics {
  sg_surface_budget(id:number,bytes:number):number;
  sg_surface_put(id:number,key:number):number;
  sg_surface_forget(id:number,key:number):number;
  sg_surface_blit(id:number,key:number,x:number,y:number,width:number,height:number,clear:number):number;
}

export type BrowserPath = "webgpu" | "webgl2" | "cpu";
export interface Presentation {
  readonly sdk: Graphics;
  readonly canvas: HTMLCanvasElement | null;
  readonly backend: BrowserPath | "none";
  readonly adapter: string;
  onloss: (()=>void) | null;
  dispose(): void;
}
export function loadPresentation(canvases:Record<BrowserPath,HTMLCanvasElement>,preference?:"auto"|BrowserPath):Promise<Presentation>;

export interface Graphics {
  sg_surface_update(id:number,key:number,highlight:number):number;
}
