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

export type SurfaceFormat = "rgba" | "pdf" | "png" | "regional" | "regional2x";
export interface Brush { readonly rgba: number }
export interface TextStyle { readonly font:number; readonly size:number; readonly brush:Brush }
export enum LineCap { Butt, Round, Square }
export enum LineJoin { Miter, Round, Bevel }
export enum Easing { Linear, Smooth, EaseOut }
export interface Vertex { x:number; y:number; u:number; v:number; light:number; opacity:number }
export class Scene {
  constructor(sdk:Graphics,context:number);
  appendRun(font:number,size:number,color:number,value:string):void;
  wrap(width:number):number;
  hitText(line:number,x:number,side:boolean):number;
  glyphX(index:number):number;
  glyphY(index:number):number;
  sample(track:number,ms:number):number;
  resetTrack(track:number,ms:number,value:number):number;
  moveBy(track:number,ms:number,value:number,duration:number,curve:Easing):number;
  redirect(track:number,ms:number,value:number,duration:number,curve:Easing):number;
  reverse(track:number,ms:number,duration:number,curve:Easing):number;
  stop(track:number,ms:number):number;
  activeMoves(track:number,ms:number):number;
  takeCompletions(track:number,ms:number):number;
  viewX(ms:number):number;
  viewY(ms:number):number;
  viewScale(ms:number):number;
  setViewport(ms:number,x:number,y:number,factor:number,duration:number,curve:Easing):number;
  zoomAt(ms:number,x:number,y:number,factor:number,duration:number,curve:Easing):number;
  panBy(ms:number,x:number,y:number,duration:number,curve:Easing):number;
  viewportMoves(ms:number):number;
  stopViewport(ms:number):number;
  documentX(ms:number,x:number):number;
  documentY(ms:number,y:number):number;
  destinationScale(ms:number):number;
  resetViews():number;
  defineView(node:number,parent:number,x:number,y:number,width:number,height:number,scale:number):number;
  hitView(x:number,y:number):number;
  press(pointer:number,x:number,y:number):number;
  captured(pointer:number):number;
  releasePointer(pointer:number):number;
  cancelPointer(pointer:number):number;
  focus(node:number):number;
  focused():number;
  capture():number;
  localX(node:number,x:number,y:number):number;
  localY(node:number,x:number,y:number):number;
  worldX(node:number):number;
  worldY(node:number):number;
  worldScale(node:number):number;
  clipLeft(node:number):number;
  clipTop(node:number):number;
  clipRight(node:number):number;
  clipBottom(node:number):number;
  invalidate(node:number):number;
  dirty(node:number):number;
  acknowledge(node:number):number;
  invalidateRect(node:number,x:number,y:number,width:number,height:number):number;
  hideView(node:number,hidden:boolean):number;
  removeView(node:number):number;
  fullDamage():number;
  effectOutset(node:number,points:number):number;
  damageArea():number;
  damageCount():number;
  damageLeft(index:number):number;
  damageTop(index:number):number;
  damageRight(index:number):number;
  damageBottom(index:number):number;
  damageRect(x:number,y:number,width:number,height:number):number;
  pendingDamage():number;
  resetLayout():void;
  glyphCount():number;
  caret(boundary:number,preceding:boolean):number;
  cellStart(cell:number):number;
  cellEnd(cell:number):number;
  cellLeft64(cell:number):number;
  cellAdvance64(cell:number):number;
  cellLine(cell:number):number;
  cellRTL(cell:number):number;
  cellFont(cell:number):number;
  cellCluster(cell:number):number;
  budgetLayer(bytes:number):void;
  putLayer(key:number):void;
  updateLayer(key:number,highlight:boolean):void;
  forgetLayer(key:number):void;
  advance64(font:number,scalar:number,size64:number):number;
  glyphLine(index:number):number;
  glyphCluster(index:number):number;
  blitLayer(key:number,x:number,y:number,width:number,height:number,clear:boolean):void;
}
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
  pushTransform(x:number,y:number,scale:number,degrees:number):void;
  popTransform():void;
  clipRect(x:number,y:number,w:number,h:number):void;
  savePath(key:number):void;
  usePath(key:number):void;
  linearFill(x:number,y:number,x2:number,y2:number,start:number,end:number):void;
  pen(width:number,color:number,cap:LineCap,join:LineJoin,dash:number,gap:number):void;
  beginLayer(slot:number,w:number,h:number,transparent:boolean):void;
  endLayer():void;
  imageRgba(slot:number,w:number,h:number,pixels:Uint8Array):void;
  releaseLayer(slot:number):void;
  drawLayer(slot:number,x:number,y:number,w:number,h:number,alpha:number,radius:number):void;
  cropLayer(slot:number,left:number,top:number,sw:number,sh:number,x:number,y:number,w:number,h:number,alpha:number,radius:number):void;
  shadow(spread:number,x:number,y:number,w:number,h:number,alpha:number,radius:number):void;
  triangle(slot:number,a:Vertex,b:Vertex,c:Vertex):void;
  ink(x:number,y:number,x2:number,y2:number,diameter:number,color:number):void;
  inkTo(x:number,y:number,diameter:number):void;
  drawLayout(x:number,baseline:number,leading:number):void;
  setClip(x:number,y:number,w:number,h:number):void;
  bitmap(x:number,y:number,w:number,h:number,columns:number,rows:number,pixels:Uint8Array):void;
  drawGlyph(index:number,x:number,baseline:number):void;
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
