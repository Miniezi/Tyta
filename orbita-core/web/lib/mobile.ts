import {useEffect,useRef,useState} from 'react';

// Chrome resizes the layout viewport with interactive-widget. Older browsers
// may resize only the visual viewport. Never resize the app for pinch zoom.
export function useMobileViewport(){
 const [offline,setOffline]=useState(!navigator.onLine);
 useEffect(()=>{
  const root=document.documentElement,v=window.visualViewport;
  let frame=0;
  function resize(){
   cancelAnimationFrame(frame);
   frame=requestAnimationFrame(()=>{
    if(v&&v.scale===1)root.style.setProperty('--app-height',Math.round(v.height)+'px');
    else root.style.removeProperty('--app-height');
   });
  }
  const network=()=>setOffline(!navigator.onLine);
  resize();
  v?.addEventListener('resize',resize);
  window.addEventListener('resize',resize);
  window.addEventListener('online',network);
  window.addEventListener('offline',network);
  return ()=>{
   cancelAnimationFrame(frame);
   v?.removeEventListener('resize',resize);
   window.removeEventListener('resize',resize);
   window.removeEventListener('online',network);
   window.removeEventListener('offline',network);
   root.style.removeProperty('--app-height');
  };
 },[]);
 return offline;
}

// A single same-document history entry protects the topmost app layer.
// At the root Back is always left to Android / the browser.
export function useAppBack(close:(()=>void)|null){
 const current=useRef(close);current.current=close;
 const owned=useRef(false);
 const [revision,refresh]=useState(0);
 useEffect(()=>{
  const pop=()=>{
   if(owned.current&&!history.state?.orbitaLayer&&current.current){
    owned.current=false;
    current.current();
    refresh(n=>n+1);
   }
  };
  window.addEventListener('popstate',pop);
  return ()=>window.removeEventListener('popstate',pop);
 },[]);
 const enabled=!!close;
 useEffect(()=>{
  if(!matchMedia('(max-width: 767px), (display-mode: standalone), (pointer: coarse)').matches)return;
  if(enabled&&!history.state?.orbitaLayer){history.pushState({...history.state,orbitaLayer:true},'');owned.current=true}
  else if(!enabled&&history.state?.orbitaLayer){
   if(owned.current){owned.current=false;history.back()}
   else {const {orbitaLayer,...rest}=history.state;history.replaceState(rest,'')}
  }
 },[enabled,revision]);
}
