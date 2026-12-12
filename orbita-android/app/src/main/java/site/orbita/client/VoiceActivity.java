package site.orbita.client;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.media.*;
import android.os.*;
import android.widget.*;
import java.util.*;

public final class VoiceActivity extends Activity {
 private long invite;
 private String room;
 private LinearLayout layout;
 private boolean wasActive;
 private final Runnable render=this::show;
 @Override protected void onCreate(Bundle state){
  super.onCreate(state);
  room=getIntent().getStringExtra("room");invite=getIntent().getLongExtra("invite",0);
  if(invite>0&&Build.VERSION.SDK_INT>=27){setShowWhenLocked(true);setTurnScreenOn(true);}
  ScrollView scroll=new ScrollView(this);
  scroll.setBackgroundColor(Color.rgb(19,25,31));
  layout=new LinearLayout(this);layout.setOrientation(LinearLayout.VERTICAL);
  int gap=Math.round(22*getResources().getDisplayMetrics().density);
  scroll.setOnApplyWindowInsetsListener((v,i)->{
   v.setPadding(gap+i.getSystemWindowInsetLeft(),gap+i.getSystemWindowInsetTop(),
    gap+i.getSystemWindowInsetRight(),gap+i.getSystemWindowInsetBottom());return i;
  });scroll.addView(layout);setContentView(scroll);
 }
 @Override protected void onNewIntent(Intent intent){
  super.onNewIntent(intent);
  if(VoiceService.active!=null)return;
  setIntent(intent);room=intent.getStringExtra("room");invite=intent.getLongExtra("invite",0);
  show();
 }
 @Override protected void onResume(){
  super.onResume();
  Intent i=getIntent();
  if(invite>0&&room!=null&&i.getBooleanExtra("answer",false)&&VoiceService.active==null){
   i.removeExtra("answer");
   join();
  }
 }
 @Override protected void onStart(){super.onStart();VoiceService.refresh=render;show();}
 @Override protected void onStop(){if(VoiceService.refresh==render)VoiceService.refresh=null;super.onStop();}
 private void label(String title,int size){
  TextView v=new TextView(this);v.setText(title);v.setTextSize(size);v.setTextColor(Color.WHITE);
  v.setPadding(0,20,0,30);layout.addView(v);
 }
 private void button(String text,Runnable run){
  Button b=new Button(this);b.setAllCaps(false);b.setTextSize(16);
  b.setBackgroundTintList(android.content.res.ColorStateList.valueOf(
    text.equals("Ответить")||text.equals("Подключиться")?0xff16755e:
    text.equals("Завершить")||text.equals("Отклонить")?0xffa43349:0xff293744));
  b.setTextColor(Color.WHITE);b.setText(text);b.setOnClickListener(v->run.run());layout.addView(b);
 }
 private void show(){
  layout.removeAllViews();
  VoiceService s=VoiceService.active;
  label("Орбита · Голос",25);
  if(s==null){
   if(room==null||wasActive){finish();return;}
   label(invite>0?"Входящий звонок":"Разговор в фоне",22);
   label("После подключения приложение будет использовать микрофон, в том числе при заблокированном экране. Завершить разговор можно из уведомления.",16);
   button(invite>0?"Ответить":"Подключиться",this::join);
   button(invite>0?"Отклонить":"Отмена",()->{if(invite>0)PushService.decline(this,invite);finish();});
  }else{
   wasActive=true;
   label(s.status,21);
   button(s.call.muted?"Включить микрофон":"Выключить микрофон",()->s.action("mic"));
   button(s.call.deaf?"Включить звук":"Выключить звук",()->s.action("sound"));
   button("Устройство вывода",this::route);
   button("Свернуть разговор",this::finish);
   button("Завершить",()->s.action("end"));
  }
 }
 private void join(){
  if(checkSelfPermission(Manifest.permission.RECORD_AUDIO)!=PackageManager.PERMISSION_GRANTED){
   requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO},1);return;
  }
  if(invite>0){if(Build.VERSION.SDK_INT>=27)setShowWhenLocked(false);PushService.dismiss(this,invite);OrbitaTelecom.answered();}
  try{startForegroundService(new Intent(this,VoiceService.class).putExtra("room",room).putExtra("invite",invite));}
  catch(RuntimeException e){Toast.makeText(this,"Не удалось запустить звонок",Toast.LENGTH_LONG).show();}
 }
 @Override public void onRequestPermissionsResult(int code,String[] p,int[] grants){
  super.onRequestPermissionsResult(code,p,grants);
  if(grants.length>0&&grants[0]==PackageManager.PERMISSION_GRANTED){if(code==1)join();else route();}
  else Toast.makeText(this,"Доступ не предоставлен",Toast.LENGTH_SHORT).show();
 }
 private void route(){
  AudioManager a=getSystemService(AudioManager.class);
  if(Build.VERSION.SDK_INT>=31){
   if(checkSelfPermission(Manifest.permission.BLUETOOTH_CONNECT)!=PackageManager.PERMISSION_GRANTED){
    requestPermissions(new String[]{Manifest.permission.BLUETOOTH_CONNECT},2);return;
   }
   List<AudioDeviceInfo> devices=a.getAvailableCommunicationDevices();
   String[] names=new String[devices.size()+1];names[0]="Автоматически";
   for(int i=0;i<devices.size();i++){
    AudioDeviceInfo d=devices.get(i);
    names[i+1]=d.getType()==AudioDeviceInfo.TYPE_BUILTIN_SPEAKER?"Динамик":d.getType()==AudioDeviceInfo.TYPE_BUILTIN_EARPIECE?"Телефон":d.getProductName().toString();
   }
   new AlertDialog.Builder(this).setItems(names,(dialog,index)->{
    if(index==0)a.clearCommunicationDevice();
    else if(!a.setCommunicationDevice(devices.get(index-1)))Toast.makeText(this,"Устройство недоступно",Toast.LENGTH_SHORT).show();
   }).show();
  }else new AlertDialog.Builder(this).setItems(new String[]{"Телефон / наушники","Динамик","Bluetooth"},(dialog,i)->{
   if(i==2)a.startBluetoothSco();else a.stopBluetoothSco();
   a.setBluetoothScoOn(i==2);a.setSpeakerphoneOn(i==1);
  }).show();
 }
}
