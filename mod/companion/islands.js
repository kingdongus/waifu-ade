import {div,image,PathBuilder} from "gpui-kit";
import {BIOMES} from './biome-assets.js';
import {groundPlanSteps,prepareGroundSteps,groundArt} from './ground.js';
export {BIOMES};
export function hashSeed(text){let seed=2166136261;for(const c of text)seed=Math.imul(seed^c.charCodeAt(0),16777619)>>>0;return seed;}
function random(seed){return ()=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/4294967296;};}
// Truncated normal: mean 1, sigma .1, bounded to ±2 sigma without edge pileups.
export function foliageScale(rng){
  for(let i=0;i<8;i++){
    const scale=1+.1*Math.sqrt(-2*Math.log(Math.max(1e-12,rng())))*Math.cos(2*Math.PI*rng());
    if(scale>=.8&&scale<=1.2)return scale;
  }
  return 1;
}
export function biomeFor(project,selected){return BIOMES.find(b=>b.id===selected)||BIOMES[hashSeed(project)%BIOMES.length];}
export function islandDepth(radius){return Math.min(115,48+radius*.15);}
const distance=(x,y,c)=>Math.hypot(x-c.x,y-c.y);
// Ground anchors are authored in source pixels; reflect both anchors and opaque bounds.
export function placeScenery(asset,footX,footY,scale,mirrored=false){
  const [bx,by,bw,bh]=asset.bounds,ax=mirrored?asset.width-1-asset.anchor[0]:asset.anchor[0];
  const x=Math.round(footX-ax*scale),y=Math.round(footY-asset.anchor[1]*scale);
  return {x,y,w:asset.width*scale,h:asset.height*scale,footX:x+ax*scale,footY:y+asset.anchor[1]*scale,
    bounds:{x:x+(mirrored?asset.width-bx-bw:bx)*scale,y:y+by*scale,w:bw*scale,h:bh*scale}};
}
function overlaps(a,b,padding=0){return a.x<b.x+b.w+padding&&a.x+a.w+padding>b.x&&a.y<b.y+b.h+padding&&a.y+a.h+padding>b.y;}
export function sceneryFitsTerrain(placed,terrain){
  const r=terrain.r,{x,y,w,h}=placed.bounds;
  // The attachment belongs on terrain; the canopy may overhang the shoreline.
  if(Math.hypot(placed.footX-r,placed.footY-r)>r*.92)return false;
  if(overlaps(placed.bounds,{x:r*.5,y:20,w:r,h:24},10))return false;
  return !terrain.camps.some(c=>distance(Math.max(x,Math.min(c.x,x+w)),Math.max(y,Math.min(c.y,y+h)),c)<c.r+12
    ||overlaps(placed.bounds,{x:c.x-c.r*.825,y:c.y-c.r-20,w:c.r*1.65,h:38},6));
}
// Habitats choose compatible art as well as distinct spatial growth patterns.
export const BIOME_HABITATS={
  forest:{pattern:'shade',focal:/tree|stump|log|boulder/,understory:/mushroom|toadstool|fern|moss|bush|grass|daisy/},
  volcano:{pattern:'vein',focal:/spire|boulder|column|lava_fall/,understory:/crystal|rubble|rock|ember|herb/},
  desert:{pattern:'sparse',focal:/hoodoo|arch|boulder|palm/,understory:/cactus|saguaro|prickly|agave|grass|tumble|rock/,density:.7},
  cave:{pattern:'shade',focal:/boulder|stone_tunnel|stalagmite/,understory:/fungi|moss|roots|rubble|crystal/},
  crypt:{pattern:'ruin',focal:/arch|willow|tree|sarcophagus/,understory:/mushroom|toadstool|thorn|tombstone|candle|masonry/},
  crystal_cavern:{pattern:'vein',focal:/spire|peak|geode|prisms/,understory:/shard|growth|spikes|rocks|fern|mushroom/},
  poison_swamp:{pattern:'thicket',focal:/tree|mangrove|stump|pool|platform/,understory:/fungi|mushroom|toadstool|reed|cattail|lotus/},
  ancient_ruins:{pattern:'ruin',focal:/column|arch|pillar|face|altar/,understory:/ivy|fern|moss|rubble|wildflower|heather/},
  cyberpunk_city:{pattern:'ruin',focal:/sakura|willow|planter_tree|topiary/,understory:/fern|grass|shrub|bramble|bamboo|bollard/},
  clockwork_garden:{pattern:'grove',focal:/cogwood_tree|maw|thicket/,understory:/spring|fern|bud|mushroom|spore|sprig/},
  abyssal_seafloor:{pattern:'reef',focal:/sea_tree|vent|prism_reef|fan_coral/,understory:/coral|anemone|shell|kelp|urchin|barnacle/},
  ashen_cathedral:{pattern:'ruin',focal:/arch|tree|shrine/,understory:/fern|bud|flower|fungus|spore|bramble/},
  dreamscape:{pattern:'grove',focal:/tree|canopy|arch|stair/,understory:/lotus|mushroom|grass|seed|sprig|flower/},
  flesh_garden:{pattern:'thicket',focal:/ribcage_tree|marrow_stump|cartilage/,understory:/fern|tendril|creeper|mushroom|pod|spore/},
};
export function habitatOffset(pattern,rng,angle){
  const a=rng()*Math.PI*2,n=(rng()+rng()+rng()-1.5);
  if(pattern==='vein'){const along=(rng()-.5)*150,cross=n*16;return {x:Math.cos(angle)*along-Math.sin(angle)*cross,y:Math.sin(angle)*along+Math.cos(angle)*cross};}
  if(pattern==='sparse'){const d=38+Math.sqrt(rng())*50;return {x:Math.cos(a)*d,y:Math.sin(a)*d*.65};}
  if(pattern==='shade')return {x:n*46,y:12+(rng()+rng()-1)*26};
  if(pattern==='ruin')return {x:Math.round(n*3)*20+(rng()-.5)*8,y:18+(rng()-.5)*38};
  const d=Math.sqrt(rng())*(pattern==='thicket'?44:65);return {x:Math.cos(a)*d,y:Math.sin(a)*d*(pattern==='reef'?.45:.65)+12};
}
export function islandBase(terrain){
  const r=terrain.r,rng=random(hashSeed(terrain.project)),depth=islandDepth(r),outline=[];
  const phase=rng()*Math.PI*2;
  for(let i=0;i<64;i++){
    const a=i/64*Math.PI*2,edge=r*(.955+.018*Math.sin(a*5+phase)+.014*Math.sin(a*9-phase));
    outline.push([r+Math.cos(a)*edge,r+Math.sin(a)*edge]);
  }
  const front=outline.slice(0,33);
  // A faceted bottom follows the shoreline, then tapers to hanging rock points.
  const bottom=[[r*.2,r*1.19+depth*.25],[r*.48,r*1.71+depth*.6],[r*.72,r*1.92+depth],
    [r*.98,r*1.88+depth*.84],[r*1.18,r*1.96+depth],[r*1.53,r*1.62+depth*.7],[r*1.82,r*1.2+depth*.3]];
  const rock=[...front,...bottom];
  return {outline,rock,bottom,depth,decorations:[],ground:null};
}
export function* islandPlanSteps(terrain,biome){
  const base=islandBase(terrain),r=terrain.r,rng=random(hashSeed(terrain.project));rng();
  const decorations=[],clusters=[],habitat=BIOME_HABITATS[biome.id]||BIOME_HABITATS.forest;
  const usableArea=Math.PI*(r*r-terrain.camps.reduce((sum,c)=>sum+c.r*c.r,0));
  const clusterGoal=Math.min(6,2+Math.floor(usableArea/220000));
  const count=Math.round(Math.min(48,Math.max(24,usableArea/10000))*(habitat.density||1));
  const targets={cluster:Math.round(count*.65),edge:Math.round(count*.2)};targets.isolated=count-targets.cluster-targets.edge;
  const totals={cluster:0,edge:0,isolated:0};
  const flora=biome.flora.filter(a=>a.attachment!=='ceiling');
  const focal=flora.filter(a=>habitat.focal.test(a.file));
  const small=flora.filter(a=>habitat.understory.test(a.file));
  const pick=pool=>pool[Math.floor(rng()*pool.length)];
  const position=()=>{const a=rng()*Math.PI*2,d=Math.sqrt(rng())*r*.88;return {x:r+Math.cos(a)*d,y:r+Math.sin(a)*d};};
  function place(asset,point,size,role,zone,cluster=-1){
    const wildlife=role==='wildlife',variation=wildlife?1:foliageScale(rng),mirrored=!wildlife&&rng()<.5;
    const placed=placeScenery(asset,point.x,point.y,size*variation/Math.max(asset.bounds[2],asset.bounds[3]),mirrored);
    if(!sceneryFitsTerrain(placed,terrain))return null;
    const box=placed.bounds;
    if(decorations.some(d=>{
      // Ground cover may overlap its own landmark, but never another habitat or wildlife.
      const related=cluster>=0&&cluster===d.cluster&&!wildlife&&!d.wildlife;
      if(related&&role==='ground'&&d.role==='feature')return false;
      const inset=related?Math.min(box.w,box.h)*.3:2;
      return overlaps({x:box.x+inset,y:box.y+inset,w:box.w-inset*2,h:box.h-inset*2},d.bounds);
    }))return null;
    const result={...placed,asset:mirrored?asset.file.replace(/\.png$/,'-mirror.png'):asset.file,wildlife,mirrored,variation,role,zone,cluster,
      attachment:asset.attachment||'ground',shadow:asset.shadow?{...asset.shadow,ellipse_width:asset.shadow.ellipse_width*placed.w/asset.width,ellipse_height:asset.shadow.ellipse_height*placed.h/asset.height}:null,
      layer:role==='ground'&&placed.footY>r*1.3?'foreground':'background'};
    decorations.push(result);if(!wildlife)totals[zone]++;return result;
  }
  // Stage one: fit a few actual landmarks across usable terrain, not a perimeter ring.
  for(let attempt=0;attempt<100&&clusters.length<clusterGoal;attempt++){
    if(attempt%12===0)yield;
    const point=position(),asset=pick(focal.length?focal:flora);
    if(clusters.some(c=>Math.hypot(point.x-c.x,point.y-c.y)<Math.min(160,r*.48)))continue;
    const landmark=place(asset,point,Math.min(126,Math.max(86,r*.28)),'feature','cluster',clusters.length);
    if(landmark)clusters.push({x:landmark.footX,y:landmark.footY,angle:rng()*Math.PI,asset:asset.file});
  }
  // Reserve a little wildlife space before planting the understory.
  for(let attempt=0;attempt<80&&decorations.filter(d=>d.wildlife).length<2;attempt++){if(attempt%12===0)yield;place(pick(biome.fauna),position(),36,'wildlife','isolated');}
  // Stage two: populate habitats first; edge and isolated pieces remain a minority.
  for(let attempt=0;attempt<240;attempt++){
    if(attempt%12===0)yield;
    const bucket=attempt%20,zone=bucket<13?'cluster':bucket<17?'edge':'isolated';
    if(totals[zone]>=targets[zone]||(zone==='cluster'&&!clusters.length))continue;
    const cluster=zone==='cluster'?Math.floor(rng()*clusters.length):-1,c=clusters[cluster];
    let point;
    if(c){const offset=habitatOffset(habitat.pattern,rng,c.angle);point={x:c.x+offset.x,y:c.y+offset.y};}
    else if(zone==='edge'){const a=rng()*Math.PI*2,d=r*(.81+rng()*.07);point={x:r+Math.cos(a)*d,y:r+Math.sin(a)*d};}
    else point=position();
    let pool=small.length?small:flora;
    if(c&&/stump|log|boulder/.test(c.asset)&&['shade','thicket'].includes(habitat.pattern)){
      const fungi=pool.filter(a=>/fungi|mushroom|toadstool|moss|fern/.test(a.file));if(fungi.length)pool=fungi;
    }
    const role=zone==='isolated'&&totals.isolated===0?'feature':rng()<.35?'accent':'ground';
    const asset=pick(role==='feature'&&focal.length?focal:pool);
    place(asset,point,role==='feature'?82:role==='accent'?48:28,role,zone,cluster);
  }
  decorations.sort((a,b)=>a.footY-b.footY);
  const ground=yield* groundPlanSteps(terrain,biome);
  yield* prepareGroundSteps(ground);
  return {...base,decorations,clusters,habitat:habitat.pattern,targets,ground};
}
export function islandPlan(terrain,biome){
  const steps=islandPlanSteps(terrain,biome);for(;;){const step=steps.next();if(step.done)return step.value;}
}
function pathElement(path,color,width,height){return window.paint_path(path,color).absolute().left(0).top(0).w(width).h(height);}
function polygon(points,color,width,height){return pathElement(PathBuilder.fill().add_polygon(points).build(),color,width,height);}
const terrainPaths=new WeakMap();
function islandPaths(terrain,plan){
  let paths=terrainPaths.get(plan);if(paths)return paths;
  const build=points=>PathBuilder.fill().add_polygon(points).build(),r=terrain.r;
  const facets=plan.bottom.slice(0,-1).map((point,i)=>build([plan.outline[Math.round((1-i/(plan.bottom.length-1))*32)],point,plan.bottom[i+1],[r,r*1.38]]));
  paths={rock:build(plan.rock),facets,rim:build(plan.outline.map(([x,y])=>[x,y+9])),face:build(plan.outline)};
  terrainPaths.set(plan,paths);return paths;
}
export function sceneryContact(d){
  if(d.attachment==='ceiling'||d.shadow?.enabled===false)return null;
  const feature=d.role==='feature',tree=/tree|willow|palm|mangrove/.test(d.asset);
  const w=Math.round(d.shadow?Math.max(5,Math.min(feature?48:28,d.shadow.ellipse_width)):Math.max(5,Math.min(feature?32:20,d.bounds.w*(tree?.3:.6))));
  const h=d.shadow?Math.max(2,Math.min(8,Math.round(d.shadow.ellipse_height))):feature?4:d.role==='ground'?2:3;
  const x=d.footX,y=d.footY;
  const patchWidth=Math.round(Math.min(64,w*1.7));
  return {x:Math.round(x-w/2),y:Math.round(y-h/2),w,h,
    patch:feature?{x:Math.round(x-patchWidth/2),y:Math.round(y-4),w:patchWidth,h:8}:null};
}
function sceneryGround(d,biome){
  const contact=sceneryContact(d),ground=div().absolute().left(0).top(0);
  if(!contact)return ground;
  if(contact.patch){
    const p=contact.patch,pattern=BIOME_HABITATS[biome.id]?.pattern;
    ground.child(div().absolute().left(p.x).top(p.y).w(p.w).h(p.h).rounded_full().bg(blend(biome.ground,biome.rock,.3)));
    // A few low ground marks connect the landmark to the surrounding material.
    const rocky=['vein','ruin','sparse'].includes(pattern),rng=random(hashSeed(`${d.asset}:${d.footX}:${d.footY}`));
    for(let i=0;i<3;i++)ground.child(div().absolute().left(Math.round(p.x+rng()*p.w)).top(Math.round(p.y+3+rng()*5))
      .w(rocky?3:2).h(rocky?2:3).bg(blend(biome.ground,biome.rim,.55)));
  }
  const alpha=Math.round((d.shadow?.opacity??.44)*255).toString(16).padStart(2,'0');
  ground.child(div().absolute().left(contact.x).top(contact.y).w(contact.w).h(contact.h).rounded_full().bg(`#05090d${alpha}`));
  return ground;
}
export function islandArt(terrain,biome,plan){
  const r=terrain.r,size=r*2,paths=islandPaths(terrain,plan),art=div().id(`island-art-${terrain.project}`).absolute().left(0).top(0).w(size).h(size+plan.depth);
  for(let i=3;i>=1;i--)art.child(div().absolute().left(-i*12).top(-i*8).w(size+i*24).h(size+i*16).rounded_full().bg(biome.accent).opacity(.012));
  art.child(pathElement(paths.rock,biome.deep,size,size+plan.depth));
  // Broad rock facets give the island a visible underside instead of a drop shadow.
  for(let i=0;i<plan.bottom.length-1;i++){
    art.child(pathElement(paths.facets[i],i%2?biome.rock:biome.deep,size,size+plan.depth));
  }
  art.child(pathElement(paths.rim,biome.rim,size,size+plan.depth));
  art.child(pathElement(paths.face,biome.ground,size,size+plan.depth));
  art.child(groundArt(terrain,plan.ground));
  // All contact marks belong to the terrain, including those under foreground
  // plants. Paint them before any sprites so they cannot darken nearby foliage.
  for(const d of plan.decorations)art.child(sceneryGround(d,biome));
  for(const [i,d] of plan.decorations.entries())if(d.layer==='background')art.child(image(`mods/companion/${d.asset}`).id(`island-scenery-${terrain.project}-${i}`).absolute().left(d.x).top(d.y).w(d.w).h(d.h));
  return art;
}
export function islandForeground(terrain,plan){
  const layer=div().id(`island-foreground-${terrain.project}`).absolute().left(0).top(0).w(terrain.r*2).h(terrain.r*2);
  for(const [i,d] of plan.decorations.entries())if(d.layer==='foreground')layer.child(image(`mods/companion/${d.asset}`).id(`island-scenery-${terrain.project}-${i}`).absolute().left(d.x).top(d.y).w(d.w).h(d.h));
  return layer;
}
function blend(a,b,t){
  const rgb=c=>[1,3,5].map(i=>parseInt(c.slice(i,i+2),16));const aa=rgb(a),bb=rgb(b);
  return '#'+aa.map((v,i)=>Math.round(v+(bb[i]-v)*t).toString(16).padStart(2,'0')).join('');
}
export function clearingArt(clearing,biome){
  const r=clearing.r;
  const ground=div().id(`clearing-ground-${clearing.path}`).absolute().left(0).top(0).w(r*2).h(r*2).rounded_full()
    .bg(blend(biome.ground,biome.rim,.2)).border(2).border_color(blend(biome.ground,biome.rim,.45));
  return ground;
}
// World-space cells keep distant scenery stable when the map grows or resizes.
export function intersticePlan(width,height){
  const fragments=[],motes=[];
  for(let row=0;row<Math.ceil(height/480);row++)for(let col=0;col<Math.ceil(width/480);col++){
    const rng=random(hashSeed(`interstice:${col}:${row}`)),x=col*480,y=row*480;
    if(rng()<.65){
      const w=100+rng()*170,h=45+rng()*70,px=x+40+rng()*180,py=y+80+rng()*240;
      const crown=[[0,h*.16],[w*.12,h*.09],[w*.23,0],[w*.38,h*.08],[w*.52,h*.04],[w*.69,h*.12],[w*.85,h*.06],[w,h*.2]];
      fragments.push({x:px,y:py,w,h,crown,points:[...crown,[w*.82,h*.48],[w*.69,h*.58],[w*.56,h],[w*.43,h*.67],[w*.2,h*.53]],near:rng()>.55});
    }
    for(let i=0;i<7;i++)motes.push({x:Math.round(x+rng()*480),y:Math.round(y+rng()*480),size:i===0?2:1,opacity:.12+rng()*.23,warm:i===0});
  }
  return {fragments,motes};
}
export function abyss(width,height){
  const bg=div().id('island-abyss').absolute().left(0).top(0).w(width).h(height).overflow_hidden()
    .bg('#080e19');
  for(let i=0;i<16;i++)bg.child(div().absolute().left(0).top(height*i/16).w(width).h(Math.ceil(height/16)+1).bg(blend('#080e19','#171525',i/15)));
  // Wide, layered banks of haze have irregular edges rather than circular glows.
  for(let band=0;band<3;band++){
    const rng=random(7031+band),y=100+band*420;
    for(let layer=0;layer<3;layer++){
      const top=[],bottom=[],spread=110+layer*40;
      for(let i=0;i<=8;i++){
        const x=width*i/8,centre=y+Math.sin(i*.92+band*2)*95+Math.sin(i*1.2)*18;
        top.push([x,centre-spread+rng()*14]);bottom.unshift([x,centre+spread+rng()*14]);
      }
      bg.child(polygon([...top,...bottom],band===1?'#40304c0d':'#203b500d',width,height));
    }
  }
  const plan=intersticePlan(width,height);
  for(const [i,f] of plan.fragments.entries()){
    bg.child(polygon(f.points,f.near?'#101a29':'#121d2d',f.w,f.h).id(`interstice-fragment-${i}`).left(f.x).top(f.y));
    bg.child(polygon([...f.crown,[f.w*.8,f.h*.25],[f.w*.25,f.h*.24]],f.near?'#20304166':'#1c293c66',f.w,f.h).left(f.x).top(f.y));
  }
  for(const p of plan.motes)bg.child(div().absolute().left(p.x).top(p.y).w(p.size).h(p.size).bg(p.warm?'#bfa981':'#8aabc2').opacity(p.opacity));
  return bg;
}
