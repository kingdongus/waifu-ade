// Small deterministic pixel sprites; render paths only load these images.
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { encodePng } from "../src/png.ts";
const out = join(import.meta.dirname,"../mod/companion/icons");
mkdirSync(out,{recursive:true});
const coin = ["..dddddddd..",".dyyyyyyyyd.","dyylllyyyyyd","dyyllyyyyyd",".dyyyyyyyyd.","..dddddddd.."];
const skull = ["..bbbbbb..",".bbbbbbbb.","bbddbbddbb","bbddbbddbb",".bbbddbbb.","..bbbbbb..","..b.b.b..."];
const question = [".###.","#...#","....#","...#.","..#..",".....","..#.."];
for (const kind of ["impact","effort"]) for (const level of [1,2,3,4,5,"unknown"]) {
  const width=64,height=80,data=Buffer.alloc(width*height*4), unknown=level==="unknown";
  const colors: Record<string,string> = unknown ? {d:"555561",y:"858590",l:"aaaab5",b:"858590","#":"aaaab5"} : {d:kind==="impact"?"946123":"5b343d",y:"f0bc54",l:"ffe9a1",b:"f0dcd5","#":"aaaab5"};
  const paint=(rows:string[],x:number,y:number,scale=1)=>rows.forEach((row,ry)=>[...row].forEach((c,rx)=>{
    if(c==='.')return;const color=colors[c];
    for(let sy=0;sy<2*scale;sy++)for(let sx=0;sx<2*scale;sx++){
      const px=(x+rx*scale)*2+sx,py=(y+ry*scale)*2+sy;
      if(px<0||px>=width||py<0||py>=height)continue;
      const i=(py*width+px)*4;data[i]=parseInt(color.slice(0,2),16);data[i+1]=parseInt(color.slice(2,4),16);data[i+2]=parseInt(color.slice(4,6),16);data[i+3]=255;
    }
  }));
  const shape=kind==="impact"?coin:skull,count=unknown?1:Number(level);
  for(let i=0;i<count;i++)paint(shape,unknown?2:10,32-i*8);
  if(unknown)paint(question,20,21,2);
  writeFileSync(join(out,`quest-${kind}-${level}.png`),encodePng({width,height,data}));
}
