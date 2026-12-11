import {useEffect,useRef,useState} from 'react';
import {Mic,Square} from 'lucide-react';

export function VoiceNote({onReady,onError}:{onReady:(f:File)=>void,onError:(s:string)=>void}){
 const active=useRef<MediaRecorder|null>(null),generation=useRef(0),timer=useRef<ReturnType<typeof setTimeout>|undefined>(undefined);
 const [recording,setRecording]=useState(false),[opening,setOpening]=useState(false);
 useEffect(()=>()=>{generation.current++;clearTimeout(timer.current);const r=active.current;
  if(r){r.onstop=null;if(r.state!=='inactive')r.stop();r.stream.getTracks().forEach(t=>t.stop())}},[]);
 if(typeof MediaRecorder==='undefined'||!navigator.mediaDevices?.getUserMedia)return null;
 const type=['audio/webm;codecs=opus','audio/ogg;codecs=opus','audio/mp4'].find(t=>MediaRecorder.isTypeSupported(t));
 if(!type)return null;
 async function toggle(){
  const current=active.current;if(current?.state==='recording'){current.stop();return}
  setOpening(true);const ticket=generation.current;let stream:MediaStream|undefined;
  try{
   stream=await navigator.mediaDevices.getUserMedia({audio:true});
   if(ticket!==generation.current){stream.getTracks().forEach(t=>t.stop());return}
   const r=new MediaRecorder(stream,{mimeType:type,audioBitsPerSecond:48000});const chunks:Blob[]=[];
   active.current=r;r.ondataavailable=e=>{if(e.data.size)chunks.push(e.data)};
   r.onstop=()=>{r.stream.getTracks().forEach(t=>t.stop());clearTimeout(timer.current);active.current=null;if(ticket!==generation.current)return;
    setRecording(false);if(chunks.length)onReady(new File(chunks,'Голосовое сообщение.'+(type!.includes('webm')?'webm':type!.includes('mp4')?'m4a':'ogg'),{type}))};
   r.start(1000);setRecording(true);timer.current=setTimeout(()=>{if(r.state==='recording')r.stop()},120000);
  }catch{stream?.getTracks().forEach(t=>t.stop());if(ticket===generation.current)onError('Не удалось записать голосовое сообщение')}
  finally{if(ticket===generation.current)setOpening(false)}
 }
 return <button type="button" className="icon-btn" aria-label={recording?'Завершить запись':'Записать голосовое сообщение'} aria-pressed={recording} disabled={opening} onClick={()=>void toggle()}>{recording?<Square/>:<Mic/>}</button>
}
