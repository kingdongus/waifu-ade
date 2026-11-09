// Camera offsets are viewport pixels, before Herdr's independent UI zoom.
// World: screen = position * zoom - offset. No global/shared writes per frame.
export const MIN_ZOOM=.18,MAX_ZOOM=2;
export const worldPoint=(point,camera)=>({x:point.x*camera.zoom-camera.x,y:point.y*camera.zoom-camera.y});
export const screenPoint=(point,camera)=>({x:(point.x+camera.x)/camera.zoom,y:(point.y+camera.y)/camera.zoom});
export function zoomCamera(camera,zoom,anchor){
  const next=Math.max(MIN_ZOOM,Math.min(MAX_ZOOM,zoom)),world=screenPoint(anchor,camera);
  return {x:world.x*next-anchor.x,y:world.y*next-anchor.y,zoom:next};
}
export function fitCamera(layout,viewport){
  const zoom=Math.max(MIN_ZOOM,Math.min(1,(viewport.width-72)/Math.max(1,layout.width),(viewport.height-72)/Math.max(1,layout.height)));
  return {zoom,x:(layout.width*zoom-viewport.width)/2,y:(layout.height*zoom-viewport.height)/2};
}
export function constrainCamera(camera,layout,viewport){
  const margin=Math.max(240,Math.min(viewport.width,viewport.height)*.65),z=camera.zoom;
  return {...camera,x:Math.max(-viewport.width-margin,Math.min(layout.width*z+margin,camera.x)),
    y:Math.max(-viewport.height-margin,Math.min(layout.height*z+margin,camera.y))};
}
export function depthTransform(camera,factor,reduced=false){
  const depth=reduced?0:factor;
  return {x:depth?-camera.x*depth:0,y:depth?-camera.y*depth:0,scale:1+(camera.zoom-1)*depth};
}
export function islandVisible(terrain,camera,viewport){
  const p=worldPoint(terrain,camera),r=(terrain.r+140)*camera.zoom;
  return p.x+r>0&&p.y+r>0&&p.x-r<viewport.width&&p.y-r<viewport.height;
}
