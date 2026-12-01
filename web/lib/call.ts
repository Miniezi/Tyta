import {watchEvents,liveDelay,pollVoice,signal as socketSignal} from './events';
import {MicChain} from './audio';
import {defaults,type Preferences} from './preferences';
import {api} from './api';
export {api} from './api';
type Sink={audio:HTMLAudioElement;source:MediaStreamAudioSourceNode;gain:GainNode;dest:MediaStreamAudioDestinationNode;raw:MediaStream;meter:AnalyserNode;boosted:boolean};
type Peer={pc:RTCPeerConnection;session:string;making:boolean;ignore:boolean;pending:RTCIceCandidateInit[];volume:number;shareVolume:number;audio:Map<string,Sink>;streams:Map<string,MediaStream>;screen?:string;voice?:string;screenMic?:boolean;lastRestart:number;born:number;description?:RTCSessionDescriptionInit;descriptionSent:number;restarts:number;voiceSender?:RTCRtpSender;sample?:{time:number;sent:number;received:number;lost:number}};
export class VoiceCall{
 me:string;room:string;session='';mic?:MicChain;stream?:MediaStream;display?:MediaStream;capture?:MediaStream;mixNodes:AudioNode[]=[];peers=new Map<string,Peer>();closed=false;muted=false;deaf=false;cursor=0;timer:any;ice:RTCIceServer[]=[];output='';onchange:()=>void;onerror:(s:string)=>void;roster:any[]=[];remoteVideos=new Map<string,{name:string,stream:MediaStream,user:string}>();prefs:Preferences={...defaults};status='Подключение…';failures=0;relay=false;screenMic=false;events:{time:number,event:string}[]=[];
 volumes=new Map<string,{voice:number;screen:number}>();
 context?:AudioContext; listener=false; microphonePending=false;
 get audioContext(){return this.context||this.mic?.context}
 audioBlocked=false; private inputTask:Promise<void>=Promise.resolve(); private requestedInput='';
 private connection?:EventTarget;
 private online=()=>{if(this.closed)return;this.record('network_changed');void this.resumeAudio();this.restartPeers(true);this.onchange()};
 private visible=()=>{if(document.visibilityState==='visible'&&!this.closed){void this.resumeAudio();this.restartPeers()}};
 recover(){if(this.closed)return;void this.resumeAudio();this.restartPeers(true);this.record('manual_recovery');this.onchange()}

 private micRetryAt=0; private quietSince=0; private quietWarned=false;
 private deviceChanged=()=>{if(!this.closed&&!this.listener&&this.mic?.raw.getAudioTracks()[0]?.readyState==='ended')void this.restartMicrophone(false)};
 async restartMicrophone(manual=true){
  if(this.closed||!this.mic||this.microphonePending||(!manual&&Date.now()-this.micRetryAt<15000))return;
  this.micRetryAt=Date.now();this.microphonePending=true;this.onchange();
  // Share the queue with device selection; never reopen capture concurrently.
  const task=this.inputTask.then(async()=>{if(this.closed)return;await this.mic!.restart();if(this.closed)return;this.mic!.mute(this.muted);this.watchMic();this.quietSince=0;this.quietWarned=false;this.record('microphone_restarted');this.onerror('')});
  this.inputTask=task.catch(()=>{});
  try{await task}catch{this.record('microphone_restart_failed');this.onerror('Не удалось восстановить микрофон. Проверьте разрешение и выберите устройство в настройках звука.')}finally{this.microphonePending=false;if(!this.closed)this.onchange()}
 }
 private async replaceVoiceTrack(){const track=this.mic?.stream.getAudioTracks()[0];if(!track)return;for(const p of this.peers.values()){if(p.pc.signalingState==='closed')continue;if(p.voiceSender)await p.voiceSender.replaceTrack(track).catch(e=>{this.record('replace_track_failed');this.onerror('Не удалось передать новый микрофон. Переподключитесь к голосовому каналу.');throw e});else p.voiceSender=p.pc.addTrack(track,this.mic!.stream)}this.record('voice_track_replaced')}
 private watchMic(){if(this.mic)this.mic.ontrackchange=()=>this.replaceVoiceTrack();const track=this.mic?.raw.getAudioTracks()[0];if(!track)return;
  track.onended=()=>{if(!this.closed&&this.mic?.raw.getAudioTracks()[0]===track){this.record('microphone_ended');void this.restartMicrophone(false)}};
  track.onmute=()=>{if(!this.closed)this.record('microphone_interrupted')};
  track.onunmute=()=>{if(!this.closed){this.record('microphone_resumed');void this.resumeAudio()}};
  if(this.mic?.fallbackInput)this.onerror('Выбранный микрофон недоступен: включён микрофон устройства.');
 }
 private checkMicrophone(){
  if(!this.mic||this.listener||this.closed)return;
  const track=this.mic.raw.getAudioTracks()[0];
  if(track?.readyState==='ended'){void this.restartMicrophone(false);return}
  if(this.mic.context.state!=='running'){void this.mic.context.resume().catch(()=>{});return}
  if(this.muted||track?.muted){this.quietSince=0;return}
  const levels=this.mic.levels();
  if(levels.input<.00002){this.quietSince||=Date.now();if(!this.quietWarned&&Date.now()-this.quietSince>20000){this.quietWarned=true;this.record('microphone_near_silent');this.onerror('С микрофона почти нет сигнала. Если вы говорите, откройте настройки звука и нажмите «Перезапустить микрофон» или выберите другой вход.')}}else{this.quietSince=0;this.quietWarned=false}
 }
 private updateStatus(){if(this.closed)return;const states=[...this.peers.values()].map(p=>p.pc.connectionState);this.status=this.audioBlocked?'Нажмите «Включить звук»':!states.length?'Ожидаем собеседника':states.every(s=>s==='connected')?'Голос подключён':states.some(s=>s==='failed'||s==='disconnected')?(this.relay?'Восстанавливаем голос…':'Нет прямой связи — нужен TURN-сервер'):'Соединяем участников…';}
 private async playAudio(a:HTMLAudioElement){try{await a.play()}catch{this.audioBlocked=true;this.record('playback_blocked');this.updateStatus();this.onchange()}}
 private async sendDescription(uid:string,p:Peer){const d=p.pc.localDescription;if(!d)return;p.description={type:d.type,sdp:d.sdp};p.descriptionSent=Date.now();try{await this.send(uid,p,{description:p.description});p.description=undefined}catch{this.record('sdp_send_retry')}}
 private async addCandidate(p:Peer,c:RTCIceCandidateInit){try{await p.pc.addIceCandidate(c)}catch{this.record('ice_candidate_rejected')}}

 constructor(me:string,room:string,onchange:()=>void,onerror:(s:string)=>void){this.me=me;this.room=room;this.onchange=onchange;this.onerror=onerror}
 record(event:string){this.events.push({time:Date.now(),event});if(this.events.length>100)this.events.shift()}
 async join(input:string,noise:boolean,settings:Preferences={...defaults},listenOnly=false){
  try{
   this.prefs={...settings,input:input||'default',noise};this.requestedInput=this.prefs.input;this.output=this.prefs.output==='default'?'':this.prefs.output;
   this.context=new AudioContext({latencyHint:'interactive'});void this.context.resume().catch(()=>{this.audioBlocked=true});
   this.listener=listenOnly;this.muted=listenOnly||settings.ptt;
   if(!listenOnly)try{this.mic=await MicChain.open(this.prefs);this.mic.mute(this.muted);this.stream=this.mic.stream;this.watchMic()}catch(e:any){
    if(!['NotAllowedError','PermissionDeniedError','NotFoundError','DevicesNotFoundError','NotReadableError','TrackStartError','OverconstrainedError','SecurityError'].includes(e.name))throw e;
    this.listener=true;this.muted=true;this.record('joined_without_microphone');this.onerror('Микрофон недоступен. Вы вошли слушателем; включить микрофон можно кнопкой в звонке.');
   }
   if(this.closed){this.mic?.close();return}
   const data=await api('voice/join',{room:this.room,muted:this.muted});this.session=data.session;this.ice=data.iceServers;this.relay=data.relay;this.record('joined');
   if(this.closed){await api('voice/leave',{session:this.session});this.mic?.close();return}
   window.addEventListener('online',this.online);document.addEventListener('visibilitychange',this.visible);this.connection=(navigator as any).connection;this.connection?.addEventListener('change',this.online);navigator.mediaDevices?.addEventListener?.('devicechange',this.deviceChanged);this.updateStatus();this.onchange();this.stopEvents=watchEvents(['voice'],this.room,()=>void this.poll());void this.poll();
  }catch(e){this.close();throw e}
 }
 async enableMicrophone(){
  if(this.closed||this.microphonePending)return;
  this.microphonePending=true;this.onchange();let next:MicChain|undefined;
  try{
   if(this.mic){await this.mic.changeInput(this.prefs);next=this.mic}else{next=await MicChain.open(this.prefs)}
   if(this.closed){next.close();return}
   next.mute(true);const first=!this.mic;this.mic=next;this.stream=next.stream;this.requestedInput=this.prefs.input;this.watchMic();
   if(first)await this.replaceVoiceTrack();
   this.listener=false;this.muted=this.prefs.ptt;next.mute(this.muted);this.publishMute();this.onerror('');this.record('microphone_enabled');
  }catch(e:any){if(next&&this.mic!==next)next.close();this.onerror('Не удалось включить микрофон. Разрешите доступ в браузере и проверьте выбранное устройство. Вы можете продолжать слушать.');this.record('microphone_enable_failed')}
  finally{this.microphonePending=false;this.onchange()}
 }
 private publishMute(){if(this.session&&!this.closed)void api('voice/mute',{session:this.session,muted:this.muted}).catch(e=>this.onerror(e.message))}

 talk(pressed:boolean){if(!this.prefs.ptt||!this.mic||this.listener||this.closed||this.muted===!pressed)return;this.muted=!pressed;this.mic.mute(this.muted);this.publishMute();this.onchange()}
 configure(p:Preferences){const wasPtt=this.prefs.ptt;this.prefs=p;if(p.ptt&&!wasPtt)this.talk(false);for(const peer of this.peers.values())if(peer.voiceSender)void this.bitrate(peer.voiceSender);this.mic?.configure(p);if(this.mic&&p.input!==this.requestedInput){this.requestedInput=p.input;this.inputTask=this.inputTask.then(async()=>{if(this.closed)return;await this.mic!.changeInput({...this.prefs,input:p.input});if(this.closed)return;this.listener=false;this.mic!.configure(this.prefs);this.watchMic();this.record('input_changed');this.onchange()}).catch(()=>{this.requestedInput='';this.onerror('Не удалось переключить микрофон. Предыдущий остаётся активным.')})}this.setOutput(p.output==='default'?'':p.output)}
 async send(target:string,p:Peer,signal:any){if(!this.closed&&this.peers.get(target)===p){const body={session:this.session,target,targetSession:p.session,signal:{...signal,media:{voice:this.stream?.id,screen:this.display?.id||null,screenMic:this.screenMic}}};await (socketSignal(body)??api('voice/signal',body))}}
 applyGains(p:Peer){for(const[id,a]of p.audio){const volume=this.deaf||id===p.voice&&p.screenMic&&!!p.screen&&p.audio.has(p.screen)?0:(id===p.screen?p.shareVolume:p.volume);const boosted=volume>1;if(a.boosted!==boosted){a.boosted=boosted;a.audio.srcObject=boosted?a.dest.stream:a.raw;void this.playAudio(a.audio)}a.audio.volume=Math.min(1,volume);a.gain.gain.setTargetAtTime(volume,this.audioContext!.currentTime,.015)}}
 speakingLevel(uid:string){if(uid===this.me){const level=this.mic?.levels().output||0;return this.muted||level<10**(this.prefs.threshold/20)?0:Math.min(1,level*12)}const p=this.peers.get(uid);if(!p||this.roster.find(v=>v.user===uid)?.muted)return 0;let level=0;for(const[id,a]of p.audio){if(id===p.screen)continue;const f=new Float32Array(a.meter.fftSize);a.meter.getFloatTimeDomainData(f);level=Math.max(level,Math.sqrt(f.reduce((sum,x)=>sum+x*x,0)/f.length))}return Math.min(1,level*12)}

 disposeSink(p:Peer,id:string){const a=p.audio.get(id);if(a){a.audio.pause();a.audio.srcObject=null;a.audio.remove();a.source.disconnect();a.meter.disconnect();a.gain.disconnect();a.dest.disconnect();p.audio.delete(id)}p.streams.delete(id)}
 ensure(info:any){const old=this.peers.get(info.user);if(old?.session===info.session)return old;if(old)this.drop(info.user);const pc=new RTCPeerConnection({iceServers:this.ice});const p:Peer={pc,session:info.session,making:false,ignore:false,pending:[],volume:this.volumes.get(info.user)?.voice??1,shareVolume:this.volumes.get(info.user)?.screen??1,audio:new Map(),streams:new Map(),lastRestart:0,born:Date.now(),descriptionSent:0,restarts:0};this.peers.set(info.user,p);
 pc.onicecandidate=e=>{if(e.candidate)void this.send(info.user,p,{candidate:e.candidate.toJSON()}).catch(()=>this.record('ice_send_failed'))};
 pc.onnegotiationneeded=async()=>{try{p.making=true;await pc.setLocalDescription();await this.sendDescription(info.user,p)}catch{if(!this.closed)this.record('negotiation_retry')}finally{p.making=false}};
 pc.ontrack=e=>{const s=e.streams[0]||new MediaStream([e.track]);if(this.closed)return;p.streams.set(s.id,s);if(e.track.kind==='audio'&&!p.audio.has(s.id)){const ctx=this.audioContext!,source=ctx.createMediaStreamSource(new MediaStream([e.track])),gain=ctx.createGain(),dest=ctx.createMediaStreamDestination(),audio=new Audio(),meter=ctx.createAnalyser(),raw=new MediaStream([e.track]);meter.fftSize=1024;source.connect(meter);source.connect(gain);gain.connect(dest);audio.autoplay=true;audio.setAttribute('playsinline','');audio.style.display='none';document.body.appendChild(audio);audio.srcObject=raw;p.audio.set(s.id,{audio,source,gain,dest,raw,meter,boosted:false});this.applyGains(p);void this.applyOutput(audio);void this.playAudio(audio);e.track.onended=()=>this.disposeSink(p,s.id)}if(e.track.kind==='video'){p.screen=s.id;this.applyGains(p);const k=info.user+':'+s.id;this.remoteVideos.set(k,{name:info.name,stream:s,user:info.user});e.track.onended=()=>{this.remoteVideos.delete(k);this.onchange()};e.track.onmute=()=>{this.remoteVideos.delete(k);this.onchange()};e.track.onunmute=()=>{if(!this.closed){this.remoteVideos.set(k,{name:info.name,stream:s,user:info.user});this.onchange()}}}this.onchange()};
 pc.onconnectionstatechange=()=>{this.record('peer_'+pc.connectionState);if(pc.connectionState==='connected')p.restarts=0;if(pc.connectionState==='failed'||pc.connectionState==='disconnected')this.restartPeers();this.updateStatus();this.onchange()};
 if(this.stream)p.voiceSender=pc.addTrack(this.stream.getAudioTracks()[0],this.stream);else pc.addTransceiver('audio',{direction:'recvonly'});const transceiver=pc.getTransceivers().find(t=>t.receiver.track.kind==='audio');
 try{const codecs=RTCRtpSender.getCapabilities?.('audio')?.codecs;
  if(codecs?.some(c=>c.mimeType.toLowerCase()==='audio/opus'))transceiver?.setCodecPreferences?.([...codecs.filter(c=>c.mimeType.toLowerCase()==='audio/opus'),...codecs.filter(c=>c.mimeType.toLowerCase()!=='audio/opus')]);
 }catch{this.record('codec_preference_unsupported')}
 this.display?.getTracks().forEach(t=>pc.addTrack(t,this.display!));return p;
 }
 restartPeers(force=false){
  if(this.closed||navigator.onLine===false)return;
  for(const[uid,p]of this.peers){
   const now=Date.now(),stalled=['new','connecting'].includes(p.pc.connectionState)&&now-p.born>15000;
   if(!force&&!stalled&&!['failed','disconnected'].includes(p.pc.connectionState))continue;
   if(now-p.lastRestart<(force?3000:Math.min(10000*2**(p.restarts||0),60000)))continue;
   if(p.pc.signalingState==='closed')continue;
   p.lastRestart=now;p.restarts=(p.restarts||0)+1;
   try{
    if(p.pc.signalingState==='have-local-offer'&&p.pc.localDescription){void this.sendDescription(uid,p);this.record('offer_resent')}
    p.pc.restartIce();this.record('ice_restart');
   }catch{this.record('ice_restart_failed')}
  }
 }

 private stopEvents?:()=>void;private polling=false;private pollPending=false;
 private async bitrate(sender:RTCRtpSender){
  const params=sender.getParameters();if(!params.encodings?.length)return;
  const cap=this.prefs.voiceQuality==='auto'?96000:Number(this.prefs.voiceQuality)*1000;
  if(params.encodings[0].maxBitrate===cap)return;
  params.encodings[0].maxBitrate=cap;
  await sender.setParameters(params).catch(()=>this.record('bitrate_unsupported'));
 }
 private nextIceRefresh=Date.now()+45*60000;
 private async refreshIce(){
  if(!this.relay||Date.now()<this.nextIceRefresh)return;
  this.nextIceRefresh=Date.now()+30000;
  try{
   const fresh=await api('voice/ice',{session:this.session});if(this.closed)return;
   this.ice=fresh.iceServers;this.relay=fresh.relay;
   for(const p of this.peers.values()){
    p.pc.setConfiguration({...p.pc.getConfiguration(),iceServers:this.ice});
    p.pc.restartIce();
   }
   this.nextIceRefresh=Date.now()+45*60000;this.record('ice_credentials_refreshed');
  }catch{this.record('ice_refresh_retry')}
 }
 private nextMetrics=0;
 async poll(){if(this.closed)return;if(this.polling){this.pollPending=true;return}this.pollPending=false;this.polling=true;clearTimeout(this.timer);try{const d=await (pollVoice(this.session,this.cursor)??api('voice/poll?session='+this.session+'&after='+this.cursor));if(this.closed)return;void this.refreshIce();if(Date.now()>this.nextMetrics){for(const p of this.peers.values())if(p.voiceSender)void this.bitrate(p.voiceSender);this.nextMetrics=Date.now()+12000;const session=this.session;void this.diagnostics().then(d=>{if(!this.closed&&this.session===session)return api('voice/metrics',{session,peers:d.peers.map(p=>({state:p.connection,rtt:p.rttSeconds==null?null:p.rttSeconds*1000,loss:p.lossPercent}))})}).catch(()=>{})}this.roster=d.peers;this.failures=0;const current=new Set(d.peers.filter((x:any)=>x.user!==this.me).map((x:any)=>x.user));for(const k of this.peers.keys())if(!current.has(k))this.drop(k);for(const info of d.peers)if(info.user!==this.me)this.ensure(info);
 for(const s of d.signals){this.cursor=Math.max(this.cursor,s.id);const p=this.peers.get(s.sender);if(!p||p.session!==s.senderSession)continue;try{const signal=JSON.parse(s.body);if(signal.media){const previous=p.screen;p.screen=signal.media.screen||undefined;p.voice=signal.media.voice;p.screenMic=!!signal.media.screenMic;if(previous&&previous!==p.screen){this.remoteVideos.delete(s.sender+':'+previous);this.disposeSink(p,previous)}this.applyGains(p)}if(signal.description){const desc=signal.description;const collision=desc.type==='offer'&&(p.making||p.pc.signalingState!=='stable');p.ignore=this.me.localeCompare(s.sender)<0&&collision;if(p.ignore)continue;await p.pc.setRemoteDescription(desc);for(const c of p.pending.splice(0))await this.addCandidate(p,c);if(desc.type==='offer'){await p.pc.setLocalDescription();await this.sendDescription(s.sender,p)}}else if(signal.candidate&&!p.ignore){if(p.pc.remoteDescription)await this.addCandidate(p,signal.candidate);else if(p.pending.length<128)p.pending.push(signal.candidate)}}catch{this.record('signal_retry');this.restartPeers()}}
 for(const[uid,p]of this.peers){if(p.description&&Date.now()-p.descriptionSent>3000){p.descriptionSent=Date.now();try{await this.send(uid,p,{description:p.description});p.description=undefined}catch{this.record('sdp_send_retry')}}if(['failed','disconnected'].includes(p.pc.connectionState)||['new','connecting'].includes(p.pc.connectionState)&&Date.now()-p.born>15000)this.restartPeers()}
 this.checkMicrophone();this.audioBlocked=this.audioBlocked||this.processingSuspended();this.updateStatus();this.onchange();
 }catch(e:any){if(this.closed)return;if(e.status===410){try{await api('voice/resume',{session:this.session});this.record('lease_resumed');this.publishMute();this.restartPeers(true)}catch(error:any){if([401,403,409].includes(error.status)){this.onerror(error.message);this.close();return}}}else if([401,403,409].includes(e.status)){this.onerror(e.message);this.close();return}this.failures++;this.status=navigator.onLine?'Восстанавливаем связь…':'Нет сети';this.record('poll_retry');this.onchange()}this.polling=false;if(!this.closed)this.timer=setTimeout(()=>void this.poll(),this.pollPending?40:liveDelay(Math.min(1200+this.failures*800,5000)))}
 mute(){if(this.closed)return;if(!this.mic||this.listener){void this.enableMicrophone();return}if(this.prefs.ptt)return;this.muted=!this.muted;this.mic.mute(this.muted);this.publishMute();this.record(this.muted?'muted':'unmuted');this.onchange()}
 deafen(){this.deaf=!this.deaf;for(const p of this.peers.values())this.applyGains(p);if(!this.deaf)void this.resumeAudio();this.onchange()}
 volume(uid:string,value:number){const p=this.peers.get(uid);if(p){p.volume=Math.max(0,Math.min(3,value));this.volumes.set(uid,{voice:p.volume,screen:p.shareVolume});this.applyGains(p)}}
 streamVolume(uid:string,value:number){const p=this.peers.get(uid);if(p){p.shareVolume=Math.max(0,Math.min(3,value));this.volumes.set(uid,{voice:p.volume,screen:p.shareVolume});this.applyGains(p)}}
 async applyOutput(a:HTMLAudioElement){if('setSinkId'in a)try{await(a as any).setSinkId(this.output)}catch{try{await(a as any).setSinkId('');this.onerror('Выбранный динамик недоступен. Включён системный выход.')}catch{this.onerror('Браузер не разрешил переключить звук. Выберите динамик в настройках устройства.')}}}
 setOutput(id:string){this.output=id;for(const p of this.peers.values())for(const a of p.audio.values())void this.applyOutput(a.audio)}
 private processingSuspended(){return (!!this.mic&&this.prefs.micGain!==100&&this.mic.context.state!=='running')||([...this.peers.values()].some(p=>[...p.audio.values()].some(a=>a.boosted))&&this.audioContext?.state!=='running')}
 async resumeAudio(){this.audioBlocked=false;const jobs:Promise<unknown>[]=[];if(this.context)jobs.push(this.context.resume().catch(()=>{this.audioBlocked=true}));if(this.mic)jobs.push(this.mic.context.resume().catch(()=>{this.audioBlocked=true}));for(const p of this.peers.values())for(const a of p.audio.values())jobs.push(this.playAudio(a.audio));await Promise.all(jobs);if(this.processingSuspended())this.audioBlocked=true;this.updateStatus();this.onchange()}
 async share(options:{quality:string;fps:string;audio:string}={quality:'1080',fps:'30',audio:'system'},replace=false){if(this.display&&!replace){this.stopShare();return}if(!navigator.mediaDevices.getDisplayMedia)throw new Error('Этот браузер не поддерживает трансляцию экрана');const system=['system','mixed'].includes(options.audio),withMic=['mic','mixed'].includes(options.audio);const capture=await navigator.mediaDevices.getDisplayMedia({video:{height:{ideal:Number(options.quality)},frameRate:{ideal:Number(options.fps),max:Number(options.fps)}},audio:system});if(this.closed){capture.getTracks().forEach(t=>t.stop());return}if(this.display)this.stopShare();this.capture=capture;this.screenMic=withMic&&!!this.stream&&!this.listener;this.display=new MediaStream(capture.getVideoTracks());if(system&&!capture.getAudioTracks().length)this.onerror('Источник не предоставил системный звук. Для звука вкладки выберите её и включите передачу аудио.');const ctx=this.audioContext!,mixed=ctx.createMediaStreamDestination();if(system&&capture.getAudioTracks().length){const source=ctx.createMediaStreamSource(new MediaStream(capture.getAudioTracks()));source.connect(mixed);this.mixNodes.push(source)}if(this.screenMic&&this.stream){const source=ctx.createMediaStreamSource(this.stream);source.connect(mixed);this.mixNodes.push(source)}if(this.mixNodes.length){this.mixNodes.push(mixed);mixed.stream.getAudioTracks().forEach(t=>this.display!.addTrack(t))}for(const p of this.peers.values())this.display.getTracks().forEach(t=>p.pc.addTrack(t,this.display!));capture.getVideoTracks()[0].onended=()=>this.stopShare();this.record('share_started');this.onchange()}
 async updateShareVideo(quality:string,fps:string){const track=this.capture?.getVideoTracks()[0];if(!track||track.readyState==='ended')throw new Error('Трансляция уже остановлена');await track.applyConstraints({height:{ideal:Number(quality),max:Number(quality)},frameRate:{ideal:Number(fps),max:Number(fps)}});this.record('share_quality_changed');this.onchange();return track.getSettings()}
 stopShare(){this.capture?.getVideoTracks().forEach(t=>{t.onended=null});const s=this.display;this.display=undefined;this.screenMic=false;if(s){for(const p of this.peers.values())for(const sender of p.pc.getSenders())if(sender.track&&s.getTracks().includes(sender.track))p.pc.removeTrack(sender);s.getTracks().forEach(t=>t.stop())}this.capture?.getTracks().forEach(t=>t.stop());this.capture=undefined;for(const n of this.mixNodes)n.disconnect();this.mixNodes=[];for(const[uid,p]of this.peers)void this.send(uid,p,{}).catch(()=>{});this.onchange()}
 async diagnostics(){
  const peers:any[]=[];
  for(const p of this.peers.values()){
   let rtt:number|null=null,lost=0,received=0,sent=0,bytesSent=0,bytesReceived=0,remoteReceived:number|null=null,relayUsed=false,available=false;
   try{const stats=await p.pc.getStats();available=true;stats.forEach(s=>{
    if(s.type==='candidate-pair'&&s.state==='succeeded'&&s.nominated){rtt=s.currentRoundTripTime??null;relayUsed=stats.get(s.localCandidateId)?.candidateType==='relay'||stats.get(s.remoteCandidateId)?.candidateType==='relay'}
    if(s.type==='inbound-rtp'&&(s.kind||s.mediaType)==='audio'){lost+=s.packetsLost||0;received+=s.packetsReceived||0;bytesReceived+=s.bytesReceived||0}
    if(s.type==='outbound-rtp'&&(s.kind||s.mediaType)==='audio'){sent+=s.packetsSent||0;bytesSent+=s.bytesSent||0}
    if(s.type==='remote-inbound-rtp'&&(s.kind||s.mediaType)==='audio'&&Number.isFinite(s.packetsReceived))remoteReceived=(remoteReceived||0)+s.packetsReceived;
   })}catch{}
   const time=Date.now(),old=p.sample,valid=available&&old&&time-old.time>=500&&sent>=old.sent&&received>=old.received;
   const seconds=old?(time-old.time)/1000:0,incoming=valid?received-old!.received:null,outgoing=valid?sent-old!.sent:null;
   const lostDelta=valid?Math.max(0,lost-old!.lost):0;
   if(available)p.sample={time,sent,received,lost};
   peers.push({connection:p.pc.connectionState,ice:p.pc.iceConnectionState,signaling:p.pc.signalingState,rttSeconds:rtt,relayUsed,statsAvailable:available,
    packetsLost:lost,packetsReceived:received,packetsSent:sent,bytesSent,bytesReceived,remotePacketsReceived:remoteReceived,
    incomingPerSecond:incoming===null?null:Math.round(incoming/seconds),outgoingPerSecond:outgoing===null?null:Math.round(outgoing/seconds),
    lossPercent:incoming===null||incoming+lostDelta===0?null:Math.round(100*lostDelta/(incoming+lostDelta)),reconnectAttempts:p.restarts,
    playback:[...p.audio.values()].map(a=>({paused:a.audio.paused,volume:a.gain.gain.value}))});
  }
  const levels=this.mic?.levels(),track=this.mic?.raw.getAudioTracks()[0];
  return{version:8,audioPipeline:'native-webrtc-direct-v1',listener:this.listener,audioBlocked:this.audioBlocked,created:new Date().toISOString(),online:navigator.onLine,status:this.status,muted:this.muted,deaf:this.deaf,
   microphone:track?.readyState,microphoneEnabled:track?.enabled,micGain:this.prefs.micGain,noise:this.prefs.noise,threshold:this.prefs.threshold,nativeAudio:(()=>{const s=track?.getSettings?.();return s?{noiseSuppression:s.noiseSuppression,echoCancellation:s.echoCancellation,autoGainControl:s.autoGainControl,sampleRate:s.sampleRate,channelCount:s.channelCount}:undefined})(),microphoneMuted:track?.muted,context:this.audioContext?.state,captureContext:this.mic?.context.state,levels,
   capture:this.listener?'listener':!track||track.readyState!=='live'?'unavailable':this.muted?'muted':this.prefs.micGain!==100&&this.mic?.context.state!=='running'?'suspended':track.muted?'interrupted':levels&&levels.input>.003?'signal':'quiet',
   processing:this.listener?'listener':this.muted?'muted':levels&&levels.output>.001?'signal':levels&&levels.input>.003?'filtered':'quiet',
   gateAvailable:!!this.mic?.gate,relayConfigured:this.relay,peers,events:[...this.events]};
 }

 drop(uid:string){const p=this.peers.get(uid);if(!p)return;p.pc.onnegotiationneeded=null;p.pc.ontrack=null;p.pc.onicecandidate=null;p.pc.onconnectionstatechange=null;p.pc.close();for(const id of p.audio.keys())this.disposeSink(p,id);this.peers.delete(uid);for(const k of this.remoteVideos.keys())if(k.startsWith(uid+':'))this.remoteVideos.delete(k)}
 close(){if(this.closed)return;this.closed=true;this.stopEvents?.();clearTimeout(this.timer);window.removeEventListener('online',this.online);document.removeEventListener('visibilitychange',this.visible);this.connection?.removeEventListener('change',this.online);navigator.mediaDevices?.removeEventListener?.('devicechange',this.deviceChanged);if(this.session)void api('voice/leave',{session:this.session}).catch(()=>{});this.stopShare();for(const k of this.peers.keys())this.drop(k);this.mic?.close();void this.context?.close().catch(()=>{});this.record('closed');this.status='Звонок завершён';this.onchange()}
}
