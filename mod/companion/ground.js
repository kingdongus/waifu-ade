import {div,PathBuilder} from "gpui-kit";

// Material, shape and clustering differ by biome; no large scenery is required.
export const GROUND_PROFILES={
  forest:{pattern:'loam',marks:'grass',earth:'#463b29',mineral:'#60814b'},
  desert:{pattern:'sand',marks:'ripples',earth:'#836640',mineral:'#bea46d'},
  crystal_cavern:{pattern:'facets',marks:'veins',earth:'#302c49',mineral:'#a58bcb'},
  volcano:{pattern:'fracture',marks:'cracks',earth:'#241f24',mineral:'#9c6545'},
  cave:{pattern:'stone',marks:'cracks',earth:'#24323a',mineral:'#778484'},
  crypt:{pattern:'paving',marks:'chips',earth:'#303633',mineral:'#74816a'},
  poison_swamp:{pattern:'pools',marks:'grass',earth:'#252e22',mineral:'#6e7845'},
  ancient_ruins:{pattern:'paving',marks:'grass',earth:'#344034',mineral:'#879073'},
  cyberpunk_city:{pattern:'paving',marks:'circuit',earth:'#1e2b37',mineral:'#548492'},
  clockwork_garden:{pattern:'paving',marks:'circuit',earth:'#302f28',mineral:'#a08a50'},
  abyssal_seafloor:{pattern:'sand',marks:'ripples',earth:'#203441',mineral:'#62918e'},
  ashen_cathedral:{pattern:'paving',marks:'cracks',earth:'#333039',mineral:'#89818b'},
  dreamscape:{pattern:'pools',marks:'petals',earth:'#35354b',mineral:'#9a86af'},
  flesh_garden:{pattern:'loam',marks:'veins',earth:'#3d292e',mineral:'#a97477'},
};
function random(text){let seed=2166136261;for(const c of text)seed=Math.imul(seed^c.charCodeAt(0),16777619)>>>0;return ()=>{seed=(Math.imul(seed,1664525)+1013904223)>>>0;return seed/4294967296;};}
const snap=n=>Math.round(n/2)*2;
function blend(a,b,t){return '#'+[1,3,5].map(i=>Math.round(parseInt(a.slice(i,i+2),16)*(1-t)+parseInt(b.slice(i,i+2),16)*t).toString(16).padStart(2,'0')).join('');}
function intersects(a,b){return a.x<b.x+b.w&&a.x+a.w>b.x&&a.y<b.y+b.h&&a.y+a.h>b.y;}
export function groundBounds(points){const xs=points.map(p=>p[0]),ys=points.map(p=>p[1]);return {x:Math.min(...xs),y:Math.min(...ys),w:Math.max(...xs)-Math.min(...xs),h:Math.max(...ys)-Math.min(...ys)};}
export function groundDetailAllowed(points,terrain){
  const r=terrain.r,box=groundBounds(points);
  // Every polygon stays within the shoreline's minimum radius, not just its centre.
  if(points.some(([x,y])=>Math.hypot(x-r,y-r)>r*.915))return false;
  if(intersects(box,{x:r*.5-12,y:8,w:r+24,h:48}))return false;
  return !terrain.camps.some(c=>{
    // A sprite's labels can reach 56px sideways and 84px below its centre.
    // Exclude the whole possible label envelope, including beyond the clearing.
    const x=Math.max(box.x-56,Math.min(c.x,box.x+box.w+56));
    const y=Math.max(box.y-84,Math.min(c.y,box.y+box.h));
    return Math.hypot(x-c.x,y-c.y)<c.r+8
      ||intersects(box,{x:c.x-c.r*.825-8,y:c.y-c.r-28,w:c.r*1.65+16,h:54});
  });
}
function rect(x,y,w,h){return [[snap(x),snap(y)],[snap(x+w),snap(y)],[snap(x+w),snap(y+h)],[snap(x),snap(y+h)]];}
function stroke(points,width){
  const edges=points.map((p,i)=>{
    const a=points[Math.max(0,i-1)],b=points[Math.min(points.length-1,i+1)],dx=b[0]-a[0],dy=b[1]-a[1],d=Math.hypot(dx,dy)||1;
    return [-1,1].map(side=>[Math.round(p[0]-dy/d*width/2*side),Math.round(p[1]+dx/d*width/2*side)]);
  });
  return [[...edges.map(e=>e[0]),...edges.reverse().map(e=>e[1])]];
}
function patch(cx,cy,w,h,angle,rng,angular){
  const points=[];
  for(let i=0;i<12;i++){
    const a=i/12*Math.PI*2,k=.76+rng()*.24,x=Math.cos(a)*w*k,y=Math.sin(a)*h*k;
    const p=[snap(cx+Math.cos(angle)*x-Math.sin(angle)*y),snap(cy+Math.sin(angle)*x+Math.cos(angle)*y)];
    if(!angular&&points.length)points.push([p[0],points.at(-1)[1]]);
    points.push(p);
  }
  return points;
}
// Small bounded slices share the existing scenery planner's timer budget.
export function* groundPlanSteps(terrain,biome){
  const profile=GROUND_PROFILES[biome.id]||GROUND_PROFILES.forest,rng=random(`${terrain.project}:ground:${biome.id}`),r=terrain.r;
  const layers=[
    {kind:'soil',color:blend(biome.ground,profile.earth,.34),polygons:[]},
    {kind:'material',color:blend(biome.ground,profile.mineral,.15),polygons:[]},
    {kind:'shadow',color:blend(biome.ground,'#10151a',.22),polygons:[]},
    {kind:'grain',color:blend(biome.ground,profile.mineral,biome.id==='crystal_cavern'?.18:.24),polygons:[]},
  ];
  const features=[],target=Math.min(20,Math.max(10,Math.round(r/24)));
  const put=(layer,points)=>{if(groundDetailAllowed(points,terrain)){layers[layer].polygons.push(points);return true;}return false;};
  for(let attempt=0;attempt<240&&features.length<target;attempt++){
    if(attempt%12===0)yield;
    const a=rng()*Math.PI*2,d=Math.sqrt(rng())*r*.87,cx=snap(r+Math.cos(a)*d),cy=snap(r+Math.sin(a)*d);
    if(!groundDetailAllowed([[cx,cy]],terrain))continue;
    let w=26+rng()*55,h=profile.pattern==='sand'?8+rng()*14:16+rng()*26;
    const angle=profile.pattern==='sand'?.12:profile.pattern==='paving'?0:(rng()-.5)*1.1;
    if(features.some(f=>Math.hypot(cx-f.x,cy-f.y)<34))continue;
    // Fit smaller material patches into narrow terrain beside and below camps;
    // rejecting every full-sized patch would concentrate everything at the top.
    for(let fit=0;fit<4;fit++,w*=.7,h*=.7){
      const points=profile.pattern==='paving'?rect(cx-w*.65,cy-h,w*1.3,h*2):patch(cx,cy,w,h,angle,rng,profile.pattern==='facets'||profile.pattern==='fracture');
      if(put(features.length%2,points)){features.push({x:cx,y:cy,w,h,angle});break;}
    }
  }
  // Fine details grow around the material patches; a minority occur in open ground.
  for(let i=0;i<Math.min(120,Math.round(r/2));i++){
    if(i%12===0)yield;
    const f=features.length?features[Math.floor(rng()*features.length)]:null;
    const a=rng()*Math.PI*2,d=Math.sqrt(rng())*r*.87;
    const clustered=f&&i%5<3;
    const x=snap(clustered?f.x+(rng()-.5)*f.w*2.4:r+Math.cos(a)*d),y=snap(clustered?f.y+(rng()-.5)*f.h*2.8:r+Math.sin(a)*d);
    if(profile.marks==='grass'){
      put(3,[[x-3,y+2],[x-4,y-4],[x-1,y-1],[x,y-6],[x+2,y],[x+4,y-3],[x+3,y+2]]);
    }else if(profile.marks==='ripples'){
      const w=7+rng()*14;
      for(const poly of stroke([[x-w,y+2],[x-w*.3,y],[x+w*.35,y],[x+w,y-2]],2))put(i%3?3:2,poly);
    }else if(profile.marks==='veins'||profile.marks==='cracks'||profile.marks==='circuit'){
      if(i%4===0){
        const dx=14+rng()*24,dy=(rng()-.5)*30,elbow=profile.marks==='circuit';
        for(const poly of stroke([[x,y],[x+dx*.5,y+(elbow?0:dy*.3)],[x+dx*.5+3,y+dy],[x+dx,y+dy+4]],2))put(profile.marks==='cracks'?2:3,poly);
      }else put(3,profile.marks==='veins'?[[x,y-3],[x+4,y],[x,y+3],[x-2,y]]:rect(x,y,2+rng()*4,2));
    }else if(profile.marks==='petals')put(3,[[x,y-3],[x+3,y],[x,y+2],[x-4,y]]);
    else put(i%3?3:2,rect(x,y,3+rng()*5,2+rng()*2));
  }
  return {size:r*2,pattern:profile.pattern,marks:profile.marks,layers,features};
}
export function groundPlan(terrain,biome){const steps=groundPlanSteps(terrain,biome);for(;;){const s=steps.next();if(s.done)return s.value;}}
// Native immutable paths are cached independently of the serializable plan.
// Build them in timer slices, not every animation frame.
const paths=new WeakMap();
export function* prepareGroundSteps(plan){
  if(!plan||paths.has(plan))return;
  const built=[];
  for(const layer of plan.layers){
    const builder=PathBuilder.fill();
    for(let i=0;i<layer.polygons.length;i++){if(i%12===0)yield;builder.add_polygon(layer.polygons[i].map(([x,y])=>[`${x/plan.size*100}%`,`${y/plan.size*100}%`]));}
    built.push({path:builder.build(),color:layer.color});
  }
  paths.set(plan,built);
}
export function prepareGround(plan){const steps=prepareGroundSteps(plan);while(!steps.next().done){}}
export function groundArt(terrain,plan,s=1){
  const layer=div().id(`island-ground-${terrain.project}`).absolute().left(0).top(0).w(terrain.r*2*s).h(terrain.r*2*s);
  if(!plan)return layer;
  prepareGround(plan);
  for(const p of paths.get(plan))layer.child(window.paint_path(p.path,p.color).absolute().left(0).top(0).w(terrain.r*2*s).h(terrain.r*2*s));
  return layer;
}
