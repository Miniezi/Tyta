import type {Preferences} from './preferences';
/** Native WebRTC capture. The normal 100% path never depends on a Web Audio render loop. */
export class MicChain {
 context:AudioContext; raw:MediaStream; stream:MediaStream;
 source:MediaStreamAudioSourceNode; inputMeter:AnalyserNode; outputMeter:AnalyserNode;
 gain:GainNode; destination:MediaStreamAudioDestinationNode;
 muted=false; closed=false; fallbackInput=false; settings:Preferences; gate?:AudioWorkletNode;
 ontrackchange?:()=>Promise<void>; private nativeNoise:boolean;
 private bus:GainNode; private processor?:Awaited<ReturnType<typeof import('./rnnoise').openDenoiser>>;
 private initialized:Promise<unknown>=Promise.resolve();
 private requested='';private generation=0;private nativeConfig='';processing='WebRTC';
 private constructor(context:AudioContext,raw:MediaStream,p:Preferences){
  this.context=context;this.raw=raw;this.settings=p;this.nativeNoise=p.noise;
  this.stream=new MediaStream(raw.getAudioTracks());
  this.source=context.createMediaStreamSource(raw);this.inputMeter=context.createAnalyser();this.outputMeter=context.createAnalyser();
  this.inputMeter.fftSize=this.outputMeter.fftSize=1024;
  this.gain=context.createGain();this.destination=context.createMediaStreamDestination();
  this.source.connect(this.inputMeter);this.bus=context.createGain();this.source.connect(this.bus);this.bus.connect(this.gain);this.gain.connect(this.outputMeter);this.gain.connect(this.destination);
  this.configure(p);
 }
 static async capture(p:Preferences){
  const audio={channelCount:{ideal:1},sampleRate:{ideal:48000},echoCancellation:p.aec,noiseSuppression:p.noise,autoGainControl:p.agc};
  try{return {raw:await navigator.mediaDevices.getUserMedia({audio:{...audio,deviceId:p.input==='default'?undefined:{exact:p.input}},video:false}),fallback:false}}
  catch(e:any){if(p.input==='default'||!['NotFoundError','OverconstrainedError'].includes(e.name))throw e;return {raw:await navigator.mediaDevices.getUserMedia({audio,video:false}),fallback:true}}
 }
 static async open(p:Preferences){
  let context:AudioContext;try{context=new AudioContext({latencyHint:'interactive',sampleRate:48000})}catch{context=new AudioContext({latencyHint:'interactive'})}void context.resume().catch(()=>{});let raw:MediaStream|undefined;
  try{const capture=await this.capture(p);raw=capture.raw;const m=new MicChain(context,raw,p);m.fallbackInput=capture.fallback;await m.initialized;return m}
  catch(e){raw?.getTracks().forEach(t=>t.stop());void context.close().catch(()=>{});throw e}
 }
 private route(){
  const next=!this.processor&&this.settings.micGain===100?this.raw.getAudioTracks()[0]:this.destination.stream.getAudioTracks()[0];
  next.enabled=!this.muted;
  if(this.stream.getAudioTracks()[0]!==next){this.stream.getTracks().forEach(t=>this.stream.removeTrack(t));this.stream.addTrack(next);return true}return false;
 }
 async changeInput(p:Preferences){
  const capture=await MicChain.capture(p);if(this.closed){capture.raw.getTracks().forEach(t=>t.stop());return}
  const old=this.raw,oldSource=this.source;
  this.nativeConfig='';this.raw=capture.raw;this.source=this.context.createMediaStreamSource(this.raw);this.source.connect(this.inputMeter);this.source.connect(this.bus);
  this.fallbackInput=capture.fallback;this.nativeNoise=p.noise;this.settings=p;this.raw.getAudioTracks().forEach(t=>t.enabled=!this.muted);
  this.route();
  try{await this.ontrackchange?.()}finally{oldSource.disconnect();old.getTracks().forEach(t=>{t.onended=null;t.stop()})}
  this.configure(p);
 }
 configure(p:Preferences){
  this.settings={...p};this.gain.gain.setTargetAtTime(this.muted?0:p.micGain/100,this.context.currentTime,.01);
  if(this.route())void this.ontrackchange?.().catch(()=>{});
  const mode=p.noise?p.filter:'off';
  if(mode!==this.requested){
   this.requested=mode;const generation=++this.generation;
   if(this.processor){this.bus.disconnect();this.processor.disconnect();this.processor.destroy();this.processor=undefined;this.bus.connect(this.gain)}
   if(mode==='neural')this.initialized=import('./rnnoise').then(m=>m.openDenoiser(this.context)).then(node=>{
    if(this.closed||generation!==this.generation){node.destroy();return}
    this.bus.disconnect();this.bus.connect(node);node.connect(this.gain);this.processor=node;
    this.processing='RNNoise';this.nativeConfig='';this.configure(this.settings)
   }).catch(()=>{if(!this.closed&&generation===this.generation)this.processing='WebRTC · резервный режим'});
   this.processing=mode==='off'?'Выкл.':'WebRTC';
  }
  const c={noiseSuppression:p.noise&&!this.processor,echoCancellation:p.aec,autoGainControl:p.agc};
  const config=JSON.stringify(c);if(this.nativeConfig!==config){this.nativeConfig=config;
   void this.raw.getAudioTracks()[0]?.applyConstraints(c).catch(()=>{this.nativeConfig='';this.processing+=' · ограничения устройства'})}
  if(this.route())void this.ontrackchange?.().catch(()=>{});
 }
 async restart(){void this.context.resume().catch(()=>{});await this.changeInput(this.settings)}
 mute(value:boolean){this.muted=value;this.raw.getAudioTracks().forEach(t=>t.enabled=!value);this.destination.stream.getAudioTracks().forEach(t=>t.enabled=!value);this.gain.gain.cancelScheduledValues(this.context.currentTime);this.gain.gain.setValueAtTime(value?0:this.settings.micGain/100,this.context.currentTime)}
 levels(){const measure=(a:AnalyserNode)=>{const f=new Float32Array(a.fftSize);a.getFloatTimeDomainData(f);return Math.sqrt(f.reduce((s,x)=>s+x*x,0)/f.length)};const input=measure(this.inputMeter);return {input,output:this.muted?0:!this.processor&&this.settings.micGain===100?input:measure(this.outputMeter)}}
 close(){if(this.closed)return;this.closed=true;this.ontrackchange=undefined;this.raw.getTracks().forEach(t=>{t.onended=null;t.stop()});this.destination.stream.getTracks().forEach(t=>t.stop());this.source.disconnect();this.bus.disconnect();this.processor?.disconnect();this.processor?.destroy();this.gain.disconnect();void this.context.close().catch(()=>{})}
}
export type SoundKind='message'|'mention'|'friend'|'join'|'leave'|'mute'|'deaf'|'share';
const notes:Record<SoundKind,number[]>={message:[660,880],mention:[740,990,1175],friend:[523,659,784],join:[440,660],leave:[660,440],mute:[350],deaf:[260,330],share:[587,880]};
export class SoundPlayer{
 context?:AudioContext;last=0;
 unlock(){try{this.context??=new AudioContext();void this.context.resume()}catch{}}
 play(kind:SoundKind,p:Preferences,force=false){if(!force&&(!p.sounds||p.dnd||!p[kind]))return;const c=this.context;if(!c||c.state!=='running')return;if(!force&&Date.now()-this.last<250)return;this.last=Date.now();notes[kind].forEach((f,i)=>{const o=c.createOscillator(),g=c.createGain(),t=c.currentTime+i*.1;o.type='sine';o.frequency.value=f;g.gain.setValueAtTime(0,t);g.gain.linearRampToValueAtTime(p.volume/100*.15,t+.012);g.gain.exponentialRampToValueAtTime(.0001,t+.14);o.connect(g);g.connect(c.destination);o.start(t);o.stop(t+.15);o.onended=()=>{o.disconnect();g.disconnect()}})}
 close(){void this.context?.close()}
}
