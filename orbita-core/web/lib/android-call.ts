import type {VoiceCall} from './call';
let port:MessagePort|undefined;
export function publishAndroidCall(call:VoiceCall|null,ack=''){
 try{port?.postMessage(JSON.stringify({type:'call-state',active:!!call?.session&&!call.closed,session:call?.session||'',muted:!!call?.muted,deaf:!!call?.deaf,ack}))}catch{port=undefined}
}
export function connectAndroidCall(getCall:()=>VoiceCall|null){
 let queue=Promise.resolve();const seen=new Set<string>();
 const connect=(event:MessageEvent)=>{
  if(event.data!=='orbita-call-bridge-v1'||!event.ports?.[0])return;
  // Framework WebView.postWebMessage has no source window. Ordinary web frames
  // (including sandboxed frames with opaque origins) cannot supply a null source.
  const nativePort=event.isTrusted && event.source===null &&
   (event.origin===''||event.origin==='null') &&
   location.origin==='https://orbita-chat.duckdns.org' &&
   navigator.userAgent.includes('OrbitaEmbedded/2');
  if(event.origin!==location.origin&&!nativePort)return;
  port?.close();port=event.ports[0];seen.clear();
  port.onmessage=(event:MessageEvent)=>{queue=queue.then(async()=>{
   let data:any;try{data=JSON.parse(event.data)}catch{return}
   const call=getCall();if(data.type!=='call-command'||typeof data.id!=='string'||data.id.length>80||!call||call.closed||data.session!==call.session)return;
   if(seen.has(data.id)){publishAndroidCall(call,data.id);return}
   seen.add(data.id);if(seen.size>100)seen.delete(seen.values().next().value!);
   try{
    if(data.action==='leave')call.close();
    else if(['mic','sound','both'].includes(data.action)){
     if(['mic','both'].includes(data.action)&&typeof data.muted==='boolean'&&call.muted!==data.muted){if(!data.muted&&(call.listener||!call.mic))await call.enableMicrophone();else call.mute()}
     if(['sound','both'].includes(data.action)&&typeof data.deaf==='boolean'&&call.deaf!==data.deaf)call.deafen();
    }
   }finally{publishAndroidCall(call,data.id)}
  }).catch(()=>publishAndroidCall(getCall()))};port.start();publishAndroidCall(getCall());
 };
 window.addEventListener('message',connect);
 return()=>{window.removeEventListener('message',connect);publishAndroidCall(null);port?.close();port=undefined};
}
