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
