type Kind='messages'|'state'|'voice'|'activity'|'resync';
let live=false,transport:WebSocket|undefined,serial=0;
const waiting=new Map<number,(v:any)=>void>();
export function signal(body:object){return rpc('voice/signal',body)}
export function pollVoice(session:string,after:number){return rpc('voice/poll',{session,after})}
function rpc(action:'voice/signal'|'voice/poll',body:object):Promise<any>|undefined{
 const ws=transport;if(!live||ws?.readyState!==WebSocket.OPEN)return;
 if(waiting.size>=32||ws.bufferedAmount>131072)return Promise.reject(new Error('Очередь сигнализации занята'));
 const seq=++serial;
 return new Promise((resolve,reject)=>{
  const timer=setTimeout(()=>{waiting.delete(seq);reject(new Error('Нет подтверждения сигнализации'))},7000);
  waiting.set(seq,v=>{clearTimeout(timer);waiting.delete(seq);v.ok?resolve(v.data):reject(Object.assign(new Error(v.error),{status:v.status}))});
  try{ws.send(JSON.stringify({action,seq,body}))}catch(e){clearTimeout(timer);waiting.delete(seq);reject(e)}
 });
}
function disconnect(){live=false;transport=undefined;for(const finish of waiting.values())finish({error:'Соединение закрыто'})}

export function startEvents(){
 let closed=false,delay=1000,socket:WebSocket|undefined,timer:ReturnType<typeof setTimeout>;
 function connect(){
  if(closed)return;
  const url=new URL('/api/events',location.href);url.protocol=url.protocol==='https:'?'wss:':'ws:';
  const ws=new WebSocket(url);socket=ws;
  ws.onopen=()=>{if(closed)return;live=true;transport=ws;delay=1000;window.dispatchEvent(new CustomEvent('orbita-update',{detail:{event:'resync'}}))};
  ws.onmessage=e=>{if(!closed){try{const data=JSON.parse(e.data);if(data.seq)waiting.get(data.seq)?.(data);else window.dispatchEvent(new CustomEvent('orbita-update',{detail:data}))}catch{}}};
  ws.onclose=()=>{if(closed)return;disconnect();timer=setTimeout(connect,delay+Math.random()*500);delay=Math.min(30000,delay*2)};
 }
 connect();return()=>{closed=true;disconnect();clearTimeout(timer);socket?.close()};
}
export function liveDelay(fallback:number){return live?Math.max(12000,fallback):fallback}
export function watchEvents(kinds:Kind[],room:string,fn:()=>void){
 let timer:ReturnType<typeof setTimeout>|undefined;
 function onEvent(e:Event){const d=(e as CustomEvent).detail;
  if((d.event==='resync'||kinds.includes(d.event)&&(!room||!d.room||room===d.room))&&!timer)
   timer=setTimeout(()=>{timer=undefined;fn()},120);
 }
 window.addEventListener('orbita-update',onEvent);
 return()=>{window.removeEventListener('orbita-update',onEvent);clearTimeout(timer)};
}
