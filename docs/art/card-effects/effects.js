/* Renderer-independent tuning reference. Seconds, logical pixels, normalized gains. No DOM/OS calls. */
(function(root){'use strict';
const clamp=x=>Math.max(0,Math.min(1,x));
function hoverTarget({pointer=false,focusWithin=false,disabled=false}={}){return focusWithin||pointer&&!disabled?1:0;}
function stepHover(current,target,dt,reduced=false){return reduced?target:current+(target-current)*(1-Math.exp(-Math.max(0,dt)/.14));}
function sample({time=0,width=300,height=550,uber=false,hoverGain=0,reduced=false,particleBudget=26}={}){
 const g=clamp(hoverGain),pulse=reduced?1:.91+.09*Math.sin(time*Math.PI/2),particles=[];
 if(uber&&!reduced)for(let i=0;i<Math.max(0,Math.min(26,Math.floor(particleBudget)));i++){
  const intensity=i>=16?g:1;if(intensity<.02)continue;const seed=i*.61803398875%1,life=((time/(2.2+seed*1.1)+seed)%1+1)%1,side=i%2===0?-1:1;
  particles.push({id:i,x:(side<0?-1:1+width)+side*(3+Math.sin(life*Math.PI)*9+seed*3),y:18+(height-58)*(i*.371%1)-life*(60+seed*65),width:1.5+seed*1.5,height:3+seed*2,rotation_deg:45,alpha:Math.sin(life*Math.PI)*(.5+seed*.4)*intensity,color:i%5===0?'#F0DFC2':'#F46A7C',glow_color:'#E33B59',glow_blur:5});
 }
 return {hoverOuter:.8*g,hoverSections:.6*g,uberOuter:uber?.82*pulse:0,uberInner:uber?.38*pulse:0,corners:uber?.85*pulse:0,underlight:uber,particles};
}
const api={hoverTarget,stepHover,sample};root.CardFX=api;if(typeof module!=='undefined')module.exports=api;
})(typeof globalThis!=='undefined'?globalThis:this);
