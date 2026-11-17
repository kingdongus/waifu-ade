// Import authored flora pixels unchanged; retain the previous ecosystem catalogue for safe fallbacks.
import { readFileSync, writeFileSync, mkdirSync, copyFileSync, existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { createHash } from 'node:crypto';
import { decodePng, encodePng } from '../src/png.ts';
const root=resolve(process.argv[2] || '~/Downloads/assets/v2/handoffs');
const old=JSON.parse(readFileSync('app/assets/ecosystem/catalogue.json','utf8'));
const catalogue:any={version:1,biomes:{}};
let count=0, masks=0;
// Reviewed, small apertures/gills/cores in normalized image coordinates. These are
// explicit per-subject regions, never a global "bright pixel = emission" rule.
const cores:Record<string,number[][]>={
 luminous_fungi:[[.3,.32,.13,.025],[.73,.51,.12,.025],[.23,.64,.08,.025]],
 mossy_fallen_log:[[.59,.39,.055,.025]], ember_bloom:[[.50,.26,.075,.045]],
 dune_flower:[[.51,.15,.05,.045],[.22,.41,.04,.04],[.76,.50,.04,.04]],
 azure_cave_fungi_mature:[[.43,.32,.11,.035],[.73,.50,.09,.025],[.20,.66,.08,.025]],
 spectral_lantern_flowers:[[.57,.29,.055,.06],[.23,.57,.05,.05],[.76,.63,.04,.04]],
 glowbells:[[.26,.34,.05,.025],[.77,.50,.05,.025],[.49,.66,.05,.025]],
 glowing_mushrooms:[[.49,.35,.12,.025],[.79,.53,.07,.025],[.29,.69,.07,.025]],
 sealed_bog_pod:[[.52,.24,.025,.07]], neon_mushrooms:[[.39,.29,.11,.025],[.76,.52,.09,.025],[.25,.64,.05,.025]],
 brass_lantern_plant:[[.66,.34,.055,.055],[.25,.55,.035,.04],[.68,.64,.035,.04]],
 lantern_sprigs:[[.43,.34,.07,.06]], anemone_bloom:[[.46,.39,.07,.05]],
 bioluminescent_shoots:[[.46,.08,.045,.04],[.10,.33,.035,.025],[.72,.55,.04,.035]],
 ash_buds:[[.50,.25,.03,.07],[.25,.41,.025,.04],[.74,.46,.025,.04]],
 gothic_lily:[[.51,.31,.04,.05]], dream_bell_flower:[[.63,.39,.05,.05]],
 heart_lanterns:[[.57,.26,.04,.05],[.21,.48,.035,.04],[.65,.65,.035,.04]],
 blood_pods:[[.49,.39,.025,.09]],
};
for(const biome of Object.keys(old.biomes)){
 const prior=old.biomes[biome];
 const p:any={assets:{},families:[],replacements:{},sources:[]};catalogue.biomes[biome]=p;
 const folders=biome==='desert'?['desert_flora_readability','desert_remaining_flora_readability']:[`${biome}_flora_readability`];
 for(const folder of folders){
  const dir=join(root,folder), manifest=JSON.parse(readFileSync(join(dir,'asset_manifest.json'),'utf8'));
  for(const file of ['README.md','asset_manifest.json','scope.json','docs/vision.md','docs/developer_guidance.md','docs/validation.json','art/jobs.json']){
   if(!existsSync(join(dir,file)))continue;
   const dest=join('docs/art/flora-readability',folder,file);mkdirSync(join(dest,'..'),{recursive:true});copyFileSync(join(dir,file),dest);
  }
  for(const a of manifest.assets){
   const original=a.replaces_or_variants_of || a.id, base=prior.assets[original];
   if(!base||prior.landmarks.includes(original))throw Error(`Invalid replacement ${biome}/${a.id}`);
   const bytes=readFileSync(join(dir,a.path)),png=decodePng(bytes);
   if(createHash('sha256').update(bytes).digest('hex')!==a.sha256||png.width!==a.size_px[0]||png.height!==a.size_px[1])throw Error('Hash/size '+a.id);
   const palette=new Set(a.palette.map((c:string)=>c.toUpperCase()));let edges=[false,false,false,false];let contact=0;
   for(let y=0;y<png.height;y++)for(let x=0;x<png.width;x++){
    const i=(y*png.width+x)*4,alpha=png.data[i+3];if(alpha!==0&&alpha!==255)throw Error('Alpha '+a.id);
    if(!alpha)continue;
    const color='#'+Array.from(png.data.slice(i,i+3)).map(c=>c.toString(16).padStart(2,'0')).join('').toUpperCase();
    if(!palette.has(color))throw Error('Palette '+a.id);
    if(x===0)edges[0]=true;if(x===png.width-1)edges[1]=true;if(y===0)edges[2]=true;if(y===png.height-1)edges[3]=true;
    if(y>=png.height-3)contact=Math.max(contact,Math.abs(x-a.anchor_px[0]));
   }
   if(edges.some(e=>!e)||a.anchor_px[1]!==png.height-1)throw Error('Crop/anchor '+a.id);
   const file=`flora_readability/${biome}/${a.id}.png`,dest=join('mod/companion',file);mkdirSync(join(dest,'..'),{recursive:true});copyFileSync(join(dir,a.path),dest);
   // Cover both the proposed root reservation and the actual bottom contact run;
   // never reduce the original reservation. Existing full-support checks decide fit.
   const radii=a.footprint.radii_px;
   p.assets[a.id]={asset:{...base.asset,file,width:png.width,height:png.height,anchor:a.anchor_px,bounds:[0,0,png.width,png.height]},role:base.role,
    supports:[[0,0,Math.max(radii[0],contact,...base.supports.map((s:number[])=>Math.abs(s[0])+s[2])),Math.max(radii[1],...base.supports.map((s:number[])=>Math.abs(s[1])+s[3]))]]};
   (p.replacements[base.asset.file]??=[]).push(a.id);count++;
  }
 }
 for(const f of prior.families){
  if(!f.frames.some((a:any)=>p.replacements[a.file]))continue;
  const frames=f.frames.map((a:any)=>p.replacements[a.file]?p.assets[p.replacements[a.file][0]].asset:a);
  const anchor=[0,1].map(i=>Math.max(...frames.map((a:any)=>a.anchor[i])));
  p.families.push({id:f.id.replace('ecosystem:','readability:'),frames,anchor,size:[0,1].map(i=>anchor[i]+Math.max(...frames.map((a:any)=>[a.width,a.height][i]-a.anchor[i])))});
 }
 for(const source of prior.sources){
  const replacements=p.replacements[source.albedo];if(!replacements)continue;
  for(const id of replacements){
   if(!cores[id])throw Error('Unreviewed emission '+id);
   const asset=p.assets[id].asset,base=decodePng(readFileSync(join('mod/companion',asset.file)));
   const data=new Uint8Array(base.width*base.height*4);let occupied=0;
   for(let y=0;y<base.height;y++)for(let x=0;x<base.width;x++){
    const i=(y*base.width+x)*4;if(!base.data[i+3])continue;
    if(cores[id].some(([cx,cy,rx,ry])=>((x/base.width-cx)/rx)**2+((y/base.height-cy)/ry)**2<=1)){
     data.set([255,255,255,255],i);occupied++;
    }
   }
   if(!occupied)throw Error('Empty emission '+id);
   const path=`emission/readability_${id}.png`,dest=join('app/assets/ecosystem',biome,path);mkdirSync(join(dest,'..'),{recursive:true});writeFileSync(dest,encodePng({...base,data}));
   p.sources.push({...source,albedo:asset.file,emission_mask:path,size:[asset.width,asset.height],anchor:asset.anchor,
    light_origin_px:source.light_origin_px.map((n:number,i:number)=>n-source.anchor[i]+asset.anchor[i])});masks++;
  }
 }
}
mkdirSync('app/assets/flora_readability',{recursive:true});
writeFileSync('app/assets/flora_readability/catalogue.json',JSON.stringify(catalogue,null,2)+'\n');
console.log(`Verified ${count} sprites across 14 biomes; remapped ${masks} emission cores.`);
