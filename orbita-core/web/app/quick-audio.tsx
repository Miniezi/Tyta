'use client';
import {useEffect,useState} from 'react';
import {Mic,Volume2,ChevronDown,Check} from 'lucide-react';
import {DropdownMenu,DropdownMenuTrigger,DropdownMenuContent,DropdownMenuItem} from '@/components/ui/dropdown-menu';
import type {Preferences} from '@/lib/preferences';
import type {VoiceCall} from '@/lib/call';
export default function QuickAudio({prefs,setInput,setOutput,active}:{prefs:Preferences;setInput:(v:string)=>void;setOutput:(v:string)=>void;active:VoiceCall}){
 const [devices,setDevices]=useState<MediaDeviceInfo[]>([]),[error,setError]=useState(''),[sink,setSink]=useState(false);
 async function refresh(){try{setDevices(await navigator.mediaDevices.enumerateDevices());setError('')}catch{setError('Не удалось получить список устройств')}}
 useEffect(()=>{setSink('setSinkId' in HTMLMediaElement.prototype);void refresh();navigator.mediaDevices?.addEventListener?.('devicechange',refresh);return()=>navigator.mediaDevices?.removeEventListener?.('devicechange',refresh)},[]);
 return <div className="quick-audio">{(['audioinput','audiooutput'] as const).map(kind=>{
  const input=kind==='audioinput',selected=input?prefs.input:prefs.output,Icon=input?Mic:Volume2,label=input?'Микрофон':'Динамик';
  const options=devices.filter(d=>d.kind===kind&&d.deviceId&&d.deviceId!=='default');
  const name=devices.find(d=>d.kind===kind&&d.deviceId===selected)?.label||'По умолчанию';
  return <DropdownMenu key={kind} onOpenChange={open=>{if(open)void refresh()}}><DropdownMenuTrigger asChild><button className="audio-device-button" title={label+': '+name} aria-label={'Выбрать '+label.toLowerCase()}><Icon size={16}/><span>{label}</span><ChevronDown size={13}/></button></DropdownMenuTrigger><DropdownMenuContent align="end" className="audio-device-menu"><div className="audio-device-heading">{label}<small>{name}</small></div>{!input&&!sink?<p className="audio-device-note">Этот браузер использует системный выход. Переключите динамик или наушники в настройках устройства.</p>:<>{[{deviceId:'default',label:'По умолчанию'},...options].map((d,i)=><DropdownMenuItem key={d.deviceId} onSelect={()=>{if(input)setInput(d.deviceId);else{setOutput(d.deviceId);active.setOutput(d.deviceId==='default'?'':d.deviceId)}}}><span className="audio-device-check">{selected===d.deviceId&&<Check size={16}/>}</span><span>{d.label||label+' '+i}</span></DropdownMenuItem>)}</>}{error&&<p className="audio-device-note">{error}</p>}{input&&<DropdownMenuItem disabled={active.microphonePending||!active.mic} onSelect={()=>void active.restartMicrophone()}>Перезапустить микрофон</DropdownMenuItem>}</DropdownMenuContent></DropdownMenu>
 })}</div>
}
