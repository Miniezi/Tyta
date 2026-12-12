package site.orbita.client;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.media.*;
import android.net.*;
import android.os.*;
import android.widget.Toast;
import java.util.UUID;

/** Started exclusively from a visible activity after user consent. */
public final class VoiceService extends Service implements RtcCall.Listener {
 static VoiceService active;
 static Runnable refresh,webRefresh;
 static final int ID=9101;
 private final Handler main=new Handler(Looper.getMainLooper());
 private final String ticket=UUID.randomUUID().toString();
 private AudioManager audio;
 private ConnectivityManager network;
 private int previousMode;
 private boolean oldSpeaker;
 private AudioFocusRequest focus;
 RtcCall call;
 String status="Подключаемся…";
 private final ConnectivityManager.NetworkCallback changes=new ConnectivityManager.NetworkCallback(){
  @Override public void onAvailable(Network n){main.post(()->{if(active==VoiceService.this)call.reconnect();});}
 };
 @Override public IBinder onBind(Intent intent){return null;}
 @Override public int onStartCommand(Intent intent,int flags,int id){
  if(intent==null){stopSelf();return START_NOT_STICKY;}
  if(call!=null){
   if(ticket.equals(intent.getStringExtra("ticket")))action(intent.getAction());
   return START_NOT_STICKY;
  }
  String room=intent.getStringExtra("room");
  if(room==null||checkSelfPermission(Manifest.permission.RECORD_AUDIO)!=PackageManager.PERMISSION_GRANTED){
   stopSelf();return START_NOT_STICKY;
  }
  call=new RtcCall(this,room,Api.current(),this);
  getSystemService(NotificationManager.class).createNotificationChannel(new NotificationChannel("voice_native","Активный разговор",NotificationManager.IMPORTANCE_LOW));
  try{startForeground(ID,notification());}catch(RuntimeException e){stopSelf();return START_NOT_STICKY;}
  active=this;if(webRefresh!=null)webRefresh.run();
  audio=getSystemService(AudioManager.class);previousMode=audio.getMode();oldSpeaker=audio.isSpeakerphoneOn();
  audio.setMode(AudioManager.MODE_IN_COMMUNICATION);
  focus=new AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT)
   .setAudioAttributes(new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION).build())
   .setOnAudioFocusChangeListener(change->{if(change<0&&active==this){call.setMuted(true);call.silence(true);update();}}).build();
  if(audio.requestAudioFocus(focus)!=AudioManager.AUDIOFOCUS_REQUEST_GRANTED){ended("Аудиоустройство занято");return START_NOT_STICKY;}
  network=getSystemService(ConnectivityManager.class);network.registerDefaultNetworkCallback(changes);
  call.start(intent.getLongExtra("invite",0));
  update();
  return START_NOT_STICKY;
 }
 private PendingIntent button(String action){
  return PendingIntent.getService(this,0,new Intent(this,VoiceService.class).setAction(action)
   .setData(Uri.parse("orbita-voice://control/"+ticket)).putExtra("ticket",ticket),PendingIntent.FLAG_IMMUTABLE);
 }
 private Notification notification(){
  PendingIntent show=PendingIntent.getActivity(this,0,new Intent(this,VoiceActivity.class),PendingIntent.FLAG_IMMUTABLE);
  return new Notification.Builder(this,"voice_native").setSmallIcon(R.drawable.ic_notification)
   .setContentTitle("Орбита · "+status).setContentText(call.muted?"Микрофон выключен":"Микрофон включён")
   .setContentIntent(show).setOngoing(true).setOnlyAlertOnce(true).setCategory(Notification.CATEGORY_CALL)
   .addAction(new Notification.Action.Builder(null,call.muted?"Вкл. микро":"Мут",button("mic")).build())
   .addAction(new Notification.Action.Builder(null,call.deaf?"Вкл. звук":"Без звука",button("sound")).build())
   .addAction(new Notification.Action.Builder(null,"Завершить",button("end")).build()).build();
 }
 void action(String a){
  if("end".equals(a)){stopSelf();return;}
  if("mic".equals(a))call.setMuted(!call.muted);
  if("sound".equals(a))call.silence(!call.deaf);
  update();
 }
 void update(){
  if(active!=this)return;
  try{getSystemService(NotificationManager.class).notify(ID,notification());}catch(SecurityException ignored){}
  if(refresh!=null)refresh.run();
 }
 @Override public void state(String label){main.post(()->{
  if(active!=this||label.equals(status))return;
  status=label;update();
 });}
 @Override public void ended(String reason){main.post(()->{
  if(active==this){Toast.makeText(this,reason,Toast.LENGTH_LONG).show();stopSelf();}
 });}
 @Override public void onDestroy(){
  if(call!=null)call.close();
  if(network!=null)try{network.unregisterNetworkCallback(changes);}catch(IllegalArgumentException ignored){}
  if(audio!=null){
   audio.abandonAudioFocusRequest(focus);
   if(Build.VERSION.SDK_INT>=31)audio.clearCommunicationDevice();
   else {audio.stopBluetoothSco();audio.setBluetoothScoOn(false);audio.setSpeakerphoneOn(oldSpeaker);}
   audio.setMode(previousMode);
  }
  if(active==this){active=null;if(webRefresh!=null)webRefresh.run();OrbitaTelecom.end();if(refresh!=null)refresh.run();}
  stopForeground(STOP_FOREGROUND_REMOVE);super.onDestroy();
 }
}
