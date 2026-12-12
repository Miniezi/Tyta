import {toast} from 'sonner';
declare const __ORBITA_BUILD__:string;

export function watchBuild(busy:()=>boolean){
 let closed=false,checking=false;
 async function check(){
  if(closed||checking||document.hidden||!navigator.onLine||busy())return;
  checking=true;
   // Refresh an existing notification worker only, without subscribing or reloading.
   if("serviceWorker" in navigator)void navigator.serviceWorker.getRegistration('/').then(r=>r?.update()).catch(()=>{});
  try{
   const r=await fetch('/version.json',{cache:'no-store',signal:AbortSignal.timeout(6000)});
   if(!r.ok)return;
   const {build}=await r.json();
   if(closed||busy()||typeof build!=='string'||build===__ORBITA_BUILD__)return;
   toast('Доступна новая версия Орбиты',{id:'orbita-update',duration:30000,
    action:{label:'Обновить',onClick:async()=>{
     if(busy())return;
     try{
      const page=await fetch('/',{cache:'no-store',signal:AbortSignal.timeout(6000)});
      if(!page.ok||!(await page.text()).includes('content="'+build+'"'))throw Error();
      if(!closed&&!busy())location.reload();
     }catch{toast.error('Сервер недоступен. Повторите позже.')}
    }}});
  }catch{/* Leave the current app and session intact while offline. */}
  finally{checking=false}
 }
 const timer=setInterval(check,300000);
 document.addEventListener('visibilitychange',check);
 window.addEventListener('online',check);
 void check();
 return ()=>{closed=true;clearInterval(timer);document.removeEventListener('visibilitychange',check);window.removeEventListener('online',check);toast.dismiss('orbita-update')};
}
