import {div,PathBuilder} from "gpui-kit";
import {depthTransform,worldPoint} from './camera.js';

// Three backgrounds to begin with: a stationary abyss, huge distant structures,
// and a sparse middle distance. Reserve the proposed .45 layer for later art.
export const DEPTHS=[{id:'far',factor:.08,cell:1800},{id:'middle',factor:.20,cell:820}];
function random(text){let seed=2166136261;for(const c of text)seed=Math.imul(seed^c.charCodeAt(0),16777619)>>>0;return ()=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/4294967296;};}
const rect=(x,y,w,h)=>[[x,y],[x+w,y],[x+w,y+h],[x,y+h]];
// Geometry in percentages is immutable native data: pan AND zoom reuse it.
function shapes(kind){
  if(kind==='dust')return [rect(0,0,100,100)];
  if(kind==='arch')return [
    [[4,100],[6,51],[15,27],[32,9],[48,2],[51,12],[33,20],[23,36],[18,58],[18,100]],
    [[57,3],[73,13],[89,32],[96,55],[97,100],[84,100],[84,60],[76,39],[63,23],[58,22]],
    [[51,5],[56,6],[55,14],[52,18]],rect(1,92,21,8),rect(81,92,19,8),
  ];
  if(kind==='monument')return [
    [[28,100],[31,22],[42,7],[45,34],[44,100]],[[50,100],[51,0],[62,9],[69,100]],
    [[12,100],[19,66],[77,65],[91,100]],[[30,26],[32,16],[65,15],[66,25]],
  ];
  const island=[[0,24],[10,18],[25,20],[41,13],[56,18],[72,15],[91,21],[100,29],[85,52],[69,58],[56,93],[42,70],[20,57]];
  return kind==='ruin'?[island,rect(25,0,6,22),rect(48,3,5,17),rect(22,0,33,4),rect(72,7,7,14)]:[island];
}
export function intersticeCell(layer,col,row){
  const rng=random(`interstice-v2:${layer.id}:${col}:${row}`),features=[],origin={x:col*layer.cell,y:row*layer.cell};
  if(layer.id==='far'){
    // One unmistakably enormous broken arch in the starting region; beyond it,
    // sparse deterministic monuments with long stretches of empty space.
    if(col===0&&row===0||rng()<.46){
      const home=col===0&&row===0;
      features.push({id:`far:${col}:${row}`,x:origin.x+(home?420:rng()*700),y:origin.y+(home?-100:rng()*650),
        w:home?1060:800+rng()*500,h:home?780:650+rng()*450,kind:home?'arch':rng()<.65?'arch':'monument',color:'#182131',drift:false,phase:0});
    }
  }else {
    if(rng()<.72){
      const w=90+rng()*150;
      features.push({id:`middle:${col}:${row}`,x:origin.x+80+rng()*440,y:origin.y+80+rng()*450,w,h:w*.48,
        kind:rng()<.35?'ruin':'island',color:'#213044',drift:rng()<.22,phase:rng()*Math.PI*2});
    }
    if(rng()<.3||col===0&&row===0)features.push({id:`dust:${col}:${row}`,x:origin.x+120+rng()*580,y:origin.y+120+rng()*580,
      w:2,h:2,kind:'dust',color:'#70829a',drift:true,phase:rng()*Math.PI*2});
  }
  return features;
}
export function ambientOffset(feature,seconds,reduced=false){
  if(!feature.drift||reduced)return {x:0,y:0};
  return {x:Math.round(Math.sin(seconds/43+feature.phase)*9),y:Math.round(Math.cos(seconds/57+feature.phase)*5)};
}
export function intersticeFrame(camera,viewport,seconds=0,reduced=false){
  const layers=[];
  for(const layer of DEPTHS){
    const t=depthTransform(camera,layer.factor,reduced),features=[];
    // Include neighbouring cells: large silhouettes can cross a cell boundary.
    const left=Math.floor(-t.x/t.scale/layer.cell)-1,right=Math.floor((viewport.width-t.x)/t.scale/layer.cell);
    const top=Math.floor(-t.y/t.scale/layer.cell)-1,bottom=Math.floor((viewport.height-t.y)/t.scale/layer.cell)+1;
    for(let row=top;row<=bottom;row++)for(let col=left;col<=right;col++)for(const f of intersticeCell(layer,col,row)){
      const drift=ambientOffset(f,seconds,reduced),p={...f,x:(f.x+drift.x)*t.scale+t.x,y:(f.y+drift.y)*t.scale+t.y,w:f.w*t.scale,h:f.h*t.scale};
      if(p.x+p.w>=0&&p.y+p.h>=0&&p.x<=viewport.width&&p.y<=viewport.height)features.push(p);
    }
    layers.push({...layer,features});
  }
  return layers;
}
function quietOpacity(feature,projects,camera){
  let quiet=1;
  for(const terrain of projects){
    const p=worldPoint(terrain,camera),r=terrain.r*camera.zoom;
    const dx=p.x-Math.max(feature.x,Math.min(p.x,feature.x+feature.w));
    const dy=p.y-Math.max(feature.y,Math.min(p.y,feature.y+feature.h));
    quiet=Math.min(quiet,.35+.65*Math.max(0,Math.min(1,(Math.hypot(dx,dy)-r)/100)));
  }
  return quiet;
}
const geometry=new Map();
function path(kind){
  if(!geometry.has(kind)){
    const builder=PathBuilder.fill();
    for(const points of shapes(kind))builder.add_polygon(points.map(([x,y])=>[`${x}%`,`${y}%`]));
    geometry.set(kind,builder.build());
  }
  return geometry.get(kind);
}
export function intersticeArt(frame,viewport,projects,camera){
  const art=div().id('interstice-depths').absolute().left(0).top(0).w(viewport.width).h(viewport.height).overflow_hidden();
  for(const layer of frame)for(const f of layer.features){
    // Native paint_path uses fill alpha; element opacity does not affect it.
    const alpha=Math.round((layer.id==='far'?.55:.65)*quietOpacity(f,projects,camera)*255).toString(16).padStart(2,'0');
    art.child(window.paint_path(path(f.kind),f.color+alpha)
      .id(`interstice-${f.id}`).absolute().left(Math.round(f.x)).top(Math.round(f.y)).w(f.w).h(f.h));
  }
  return art;
}
export function abyss(width,height){
  const bg=div().id('island-abyss').absolute().left(0).top(0).w(width).h(height).overflow_hidden().bg('#080e19');
  const blend=(a,b,t)=>'#'+[1,3,5].map(i=>Math.round(parseInt(a.slice(i,i+2),16)*(1-t)+parseInt(b.slice(i,i+2),16)*t).toString(16).padStart(2,'0')).join('');
  for(let i=0;i<16;i++)bg.child(div().absolute().left(0).top(height*i/16).w(width).h(Math.ceil(height/16)+1).bg(blend('#080e19','#171525',i/15)));
  // Stationary stars are viewport anchored; no finite texture can expose an edge.
  const rng=random('interstice-fixed-stars');
  for(let i=0;i<32;i++)bg.child(div().absolute().left(Math.round(rng()*width)).top(Math.round(rng()*height)).w(i%13===0?2:1).h(1)
    .bg(i%13===0?'#9c8b73':'#73829c').opacity(.12+rng()*.2));
  return bg;
}
