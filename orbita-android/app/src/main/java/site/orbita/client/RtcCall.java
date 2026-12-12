package site.orbita.client;

import android.content.Context;
import android.os.SystemClock;
import org.json.*;
import org.webrtc.*;
import java.util.*;
import java.util.concurrent.*;
import static site.orbita.client.Api.obj;

/** One audio-only room. All peer mutations and signaling run on a serial worker. */
final class RtcCall {
 interface Listener {void state(String text);void ended(String reason);}
 final Api api;
 final String room;
 final Listener listener;
 final ScheduledThreadPoolExecutor worker=new ScheduledThreadPoolExecutor(1);
 final Map<String,Peer> peers=new HashMap<>();
 final Context app;
 String me,sid;
 long cursor,lastPoll,nextIce;
 PeerConnectionFactory factory;
 AudioSource source;
 volatile AudioTrack mic;
 PeerConnection.RTCConfiguration config;
 volatile boolean closed,muted=true,deaf;
 static boolean initialized;
 RtcCall(Context c,String r,Api a,Listener l){app=c.getApplicationContext();room=r;api=a;listener=l;}
 private static synchronized void init(Context c){
  if(!initialized){
   PeerConnectionFactory.initialize(PeerConnectionFactory.InitializationOptions.builder(c).createInitializationOptions());
   initialized=true;
  }
 }
 void enqueue(Runnable r){
  if(!closed)try{worker.execute(()->{if(!closed)r.run();});}catch(RejectedExecutionException ignored){}
 }
 void start(long invite){
  worker.setExecuteExistingDelayedTasksAfterShutdownPolicy(false);
  enqueue(()->{
   try{
    JSONObject user=api.get("state").getJSONObject("me");me=user.getString("id");
    init(app);
    factory=PeerConnectionFactory.builder().createPeerConnectionFactory();
    MediaConstraints effects=new MediaConstraints();
    for(String name:new String[]{"googEchoCancellation","googAutoGainControl","googNoiseSuppression"})
     effects.optional.add(new MediaConstraints.KeyValuePair(name,"true"));
    source=factory.createAudioSource(effects);
    mic=factory.createAudioTrack("orbita-mic",source);
    mic.setEnabled(false);
    JSONObject data=api.request("voice/join",obj("room",room,"muted",true,"invite",invite));
    sid=data.getString("session");
    ice(data);
    lastPoll=SystemClock.elapsedRealtime();
    if(!closed&&!user.optBoolean("admin")&&!user.optBoolean("voiceBlocked"))setMuted(false);
    if(!closed)poll();
   }catch(Exception|LinkageError e){listener.ended("Не удалось войти в звонок");close();}
  });
 }
 void ice(JSONObject data)throws Exception{
  List<PeerConnection.IceServer> servers=new ArrayList<>();
  JSONArray a=data.getJSONArray("iceServers");
  for(int i=0;i<a.length();i++){
   JSONObject entry=a.getJSONObject(i);
   List<String> urls=new ArrayList<>();
   JSONArray list=entry.optJSONArray("urls");
   if(list==null)urls.add(entry.getString("urls"));
   else for(int j=0;j<list.length();j++)urls.add(list.getString(j));
   servers.add(PeerConnection.IceServer.builder(urls).setUsername(entry.optString("username")).setPassword(entry.optString("credential")).createIceServer());
  }
  config=new PeerConnection.RTCConfiguration(servers);
  config.sdpSemantics=PeerConnection.SdpSemantics.UNIFIED_PLAN;
  config.enableImplicitRollback=true;
  if(data.optBoolean("relay"))config.iceTransportsType=PeerConnection.IceTransportsType.RELAY;
  for(Peer p:peers.values())p.pc.setConfiguration(config);
  nextIce=SystemClock.elapsedRealtime()+2700000;
 }
 private void poll(){
  if(closed)return;
  int interval=1200;
  try{
   JSONObject data=api.get("voice/poll?session="+android.net.Uri.encode(sid)+"&after="+cursor);
   if(closed)return;
   lastPoll=SystemClock.elapsedRealtime();
   JSONArray people=data.getJSONArray("peers");
   Set<String> live=new HashSet<>();
   for(int i=0;i<people.length();i++){
    JSONObject u=people.getJSONObject(i);String id=u.getString("user"),session=u.getString("session");
    if(id.equals(me))continue;
    live.add(id);
    Peer old=peers.get(id);
    if(old!=null&&!old.session.equals(session)){peers.remove(id);old.release();}
    if(!peers.containsKey(id)){
     Peer peer=new Peer(id,session);peers.put(id,peer);
     // A browser peer offers immediately. For two native peers elect one offerer.
     if(!closed&&me.compareTo(id)<0)worker.schedule(()->{if(peer.live()&&peer.pc.getRemoteDescription()==null)peer.offer();},1800,TimeUnit.MILLISECONDS);
    }
   }
   for(String id:new ArrayList<>(peers.keySet()))if(!live.contains(id))peers.remove(id).release();
   JSONArray signals=data.getJSONArray("signals");
   for(int i=0;i<signals.length();i++){
    JSONObject x=signals.getJSONObject(i);cursor=Math.max(cursor,x.getLong("id"));
    Peer p=peers.get(x.getString("sender"));
    if(p!=null&&p.session.equals(x.getString("senderSession")))try{p.receive(new JSONObject(x.getString("body")));}catch(JSONException ignored){}
   }
   boolean connected=false;
   for(Peer p:peers.values()){
    PeerConnection.IceConnectionState state=p.pc.iceConnectionState();
    if(state==PeerConnection.IceConnectionState.CONNECTED||state==PeerConnection.IceConnectionState.COMPLETED)connected=true;
    else if(lastPoll-p.lastOffer>15000)p.restart();
   }
   listener.state(peers.isEmpty()?"Ожидаем собеседника":connected?"На связи":"Соединяемся…");
   if(lastPoll>nextIce)ice(api.request("voice/ice",obj("session",sid)));
  }catch(Exception e){
   int code=e instanceof Api.Status?((Api.Status)e).code:0;
   if(code==401||code==403||code==409||SystemClock.elapsedRealtime()-lastPoll>90000){
    listener.ended("Связь с комнатой потеряна");close();return;
   }
   if(code==410)try{api.request("voice/resume",obj("session",sid));}catch(Exception ignored){}
   listener.state("Восстановление связи…");interval=2500;
  }
  if(!closed)worker.schedule(this::poll,interval,TimeUnit.MILLISECONDS);
 }
 void reconnect(){enqueue(()->{for(Peer p:peers.values())p.restart();});}
 synchronized void setMuted(boolean value){
  if(closed||mic==null||sid==null)return;
  muted=value;mic.setEnabled(!value);
  enqueue(()->{try{api.request("voice/mute",obj("session",sid,"muted",value));}catch(Exception ignored){}});
 }
 void silence(boolean value){deaf=value;enqueue(()->{for(Peer p:peers.values())p.audio();});}
 synchronized void close(){
  if(closed)return;
  closed=true;if(mic!=null)mic.setEnabled(false);
  worker.execute(()->{
   for(Peer p:peers.values())p.release();
   peers.clear();
   if(mic!=null)mic.dispose();
   if(source!=null)source.dispose();
   if(factory!=null)factory.dispose();
   if(sid!=null)try{api.request("voice/leave",obj("session",sid));}catch(Exception ignored){}
  });
  worker.shutdown();
 }
 private abstract static class Sdp implements SdpObserver {
  public void onCreateSuccess(SessionDescription d){}
  public void onSetSuccess(){}
  public void onCreateFailure(String reason){}
  public void onSetFailure(String reason){}
 }
 final class Peer implements PeerConnection.Observer{
  final String id,session;
  final PeerConnection pc;
  final List<IceCandidate> waiting=new ArrayList<>();
  boolean remote;
  long lastOffer=SystemClock.elapsedRealtime();
  Peer(String id,String session){
   this.id=id;this.session=session;
   pc=Objects.requireNonNull(factory.createPeerConnection(config,this));
   pc.addTrack(mic,Collections.singletonList("voice"));
  }
  boolean live(){return !closed&&peers.get(id)==this;}
  void release(){pc.dispose();}
  void emit(JSONObject signal){
   if(!live())return;
   try{api.request("voice/signal",obj("session",sid,"target",id,"targetSession",session,"signal",signal));}
   catch(Exception ignored){lastOffer=0;}
  }
  void restart(){if(live()){pc.restartIce();offer();}}
  void offer(){if(live()&&pc.signalingState()==PeerConnection.SignalingState.STABLE){lastOffer=SystemClock.elapsedRealtime();pc.createOffer(local(),new MediaConstraints());}}
  Sdp local(){return new Sdp(){
   public void onCreateSuccess(SessionDescription d){enqueue(()->{
    if(!live())return;
    pc.setLocalDescription(new Sdp(){
     public void onSetSuccess(){enqueue(()->emit(obj("description",obj("type",d.type.canonicalForm(),"sdp",d.description))));}
    },d);
   });}
  };}
  void receive(JSONObject msg)throws JSONException{
   JSONObject d=msg.optJSONObject("description"),c=msg.optJSONObject("candidate");
   if(d!=null){
    String type=d.getString("type");boolean offer="offer".equals(type);
    if(!offer&&!"answer".equals(type))return;
    if(offer&&pc.signalingState()!=PeerConnection.SignalingState.STABLE&&me.compareTo(id)<0)return;
    remote=false;
    pc.setRemoteDescription(new Sdp(){
     public void onSetSuccess(){enqueue(()->{
      if(!live())return;
      remote=true;
      for(IceCandidate candidate:waiting)pc.addIceCandidate(candidate);
      waiting.clear();audio();
      if(offer)pc.createAnswer(local(),new MediaConstraints());
     });}
    },new SessionDescription(SessionDescription.Type.fromCanonicalForm(type),d.getString("sdp")));
   }else if(c!=null){
    IceCandidate candidate=new IceCandidate(c.optString("sdpMid","0"),c.optInt("sdpMLineIndex"),c.getString("candidate"));
    if(remote)pc.addIceCandidate(candidate);else if(waiting.size()<128)waiting.add(candidate);
   }
  }
  void audio(){
   if(!live())return;
   for(RtpReceiver receiver:pc.getReceivers()){
    MediaStreamTrack t=receiver.track();if(t instanceof AudioTrack)t.setEnabled(!deaf);
   }
  }
  public void onIceCandidate(IceCandidate c){enqueue(()->emit(obj("candidate",obj("candidate",c.sdp,"sdpMid",c.sdpMid,"sdpMLineIndex",c.sdpMLineIndex))));}
  public void onAddTrack(RtpReceiver r,MediaStream[] streams){enqueue(this::audio);}
  public void onSignalingChange(PeerConnection.SignalingState s){}
  public void onIceConnectionChange(PeerConnection.IceConnectionState s){}
  public void onIceConnectionReceivingChange(boolean b){}
  public void onIceGatheringChange(PeerConnection.IceGatheringState s){}
  public void onIceCandidatesRemoved(IceCandidate[] c){}
  public void onAddStream(MediaStream s){}
  public void onRemoveStream(MediaStream s){}
  public void onDataChannel(DataChannel c){}
  public void onRenegotiationNeeded(){}
 }
}
