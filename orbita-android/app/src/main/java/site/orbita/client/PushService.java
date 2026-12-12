package site.orbita.client;

import android.app.*;
import android.content.*;
import android.media.*;
import android.net.Uri;
import android.os.*;
import android.widget.Toast;
import com.google.firebase.messaging.*;
import com.google.android.gms.tasks.Tasks;
import org.json.*;
import java.util.concurrent.TimeUnit;
import static site.orbita.client.Api.obj;

/** FCM contains only a wake-up hint. Never trust a message payload as a URL or call. */
public final class PushService extends FirebaseMessagingService {
 static SharedPreferences prefs(Context c){return c.getSharedPreferences("push",0);}
 static void setup(Activity a,boolean enabled){
  Api api=Api.current();
  Api.IO.execute(()->{
   String result;
   try{
    if(enabled){
     JSONObject config=api.get("push/config").optJSONObject("android");
     if(config==null)throw new IllegalStateException();
     OrbitaApp.configure(a.getApplicationContext(),config);
     FirebaseMessaging f=FirebaseMessaging.getInstance();
     String token=Tasks.await(f.getToken(),20,TimeUnit.SECONDS);
     register(a,api,token);
     f.setAutoInitEnabled(true);
     api.request("preferences",obj("patch",true,"desktop",true));
     api.request("push/test",obj("endpoint","fcm:"+token));
     result="Подписка создана. Проверьте тестовое уведомление.";
    }else{
     String ep=prefs(a).getString("endpoint","");
     if(!ep.isEmpty())api.request("push/unsubscribe",obj("endpoint",ep));
     clear(a);
     FirebaseMessaging.getInstance().setAutoInitEnabled(false);
     FirebaseMessaging.getInstance().deleteToken();
     result="Уведомления отключены";
    }
   }catch(Exception e){result="Проверьте вход, настройку Firebase и версию сервера";}
   String message=result;
   a.runOnUiThread(()->{Toast.makeText(a,message,Toast.LENGTH_LONG).show();a.recreate();});
  });
 }
 static synchronized void register(Context c,Api api,String token)throws Exception{
  String ep="fcm:"+token,old=prefs(c).getString("endpoint","");
  if(!old.isEmpty()&&!old.equals(ep))api.request("push/unsubscribe",obj("endpoint",old));
  String secret=api.request("push/subscribe",obj("endpoint",ep)).getString("token");
  prefs(c).edit().putString("endpoint",ep).putString("secret",secret).apply();
 }
 static void clear(Context c){prefs(c).edit().remove("secret").remove("endpoint").apply();}
 @Override public void onNewToken(String token){
  if(prefs(this).contains("secret"))try{register(this,Api.current(),token);}catch(Exception ignored){}
 }
 @Override public void onMessageReceived(RemoteMessage message){
  if(!"1".equals(message.getData().get("orbita")))return;
  String secret=prefs(this).getString("secret","");
  if(secret.isEmpty()||!getSystemService(NotificationManager.class).areNotificationsEnabled())return;
  Api api=new Api(null,secret);
  try{
   JSONObject inbox=api.get("push/inbox");JSONArray items=inbox.getJSONArray("items");
   if(inbox.optLong("test")>0)notifyItem(this,obj("title","Орбита","body","Тестовое уведомление","id",0));
   for(int i=items.length()-1;i>=0;i--){
    JSONObject item=items.getJSONObject(i);
    if("call".equals(item.optString("kind"))&&item.optLong("created")+30000>System.currentTimeMillis())
     OrbitaTelecom.incoming(this,item);
    else if(!"call".equals(item.optString("kind")))notifyItem(this,item);
   }
   api.request("push/ack",obj("cursor",inbox.getLong("cursor"),"test",inbox.optLong("test")));
  }catch(Api.Status e){if(e.code==401&&secret.equals(prefs(this).getString("secret","")))clear(this);}
  catch(Exception ignored){}
 }
 static Intent incomingIntent(Context c,JSONObject item){
  return new Intent(c,VoiceActivity.class).putExtra("room",item.optString("room"))
   .putExtra("invite",item.optLong("id")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
 }
 static void notifyItem(Context c,JSONObject item){
  NotificationManager nm=c.getSystemService(NotificationManager.class);
  boolean ring="call".equals(item.optString("kind"));
  long id=item.optLong("id");
  String channel=ring?"orbita_ringing":"orbita_messages";
  NotificationChannel ch=new NotificationChannel(channel,ring?"Входящие звонки":"Сообщения",ring?NotificationManager.IMPORTANCE_HIGH:NotificationManager.IMPORTANCE_DEFAULT);
  if(ring){
   ch.enableVibration(true);
   ch.setSound(RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE),new AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE).build());
  }
  nm.createNotificationChannel(ch);
  int flags=PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT;
  Intent open=ring?incomingIntent(c,item):new Intent(c,EmbeddedActivity.class)
    .setData(Uri.parse(Api.BASE+"/").buildUpon().appendQueryParameter("room",item.optString("room","")).build())
    .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP|Intent.FLAG_ACTIVITY_SINGLE_TOP);
  PendingIntent content=PendingIntent.getActivity(c,(int)id,open,flags);
  Notification.Builder n=new Notification.Builder(c,channel).setSmallIcon(R.drawable.ic_notification)
   .setContentTitle(item.optString("title")).setContentText(item.optString("body"))
   .setVisibility(Notification.VISIBILITY_PRIVATE).setOnlyAlertOnce(true).setContentIntent(content).setAutoCancel(true);
  if(!ring){
   n.setStyle(new Notification.BigTextStyle().bigText(item.optString("body")));
   n.setPublicVersion(new Notification.Builder(c,channel).setSmallIcon(R.drawable.ic_notification)
     .setContentTitle("Орбита").setContentText("Новое уведомление").build());
  }
  if(ring){
   PendingIntent answer=PendingIntent.getActivity(c,(int)id,incomingIntent(c,item)
     .setAction("site.orbita.client.ANSWER").putExtra("answer",true),flags);
   PendingIntent reject=PendingIntent.getBroadcast(c,(int)id,new Intent(c,DeclineReceiver.class).putExtra("invite",id),flags);
   n.setCategory(Notification.CATEGORY_CALL).setTimeoutAfter(Math.max(1000,item.optLong("created")+30000-System.currentTimeMillis()));
   if(Build.VERSION.SDK_INT>=31){
    Person caller=new Person.Builder().setName("Орбита").setImportant(true).build();
    n.setStyle(Notification.CallStyle.forIncomingCall(caller,reject,answer));
   }else n.addAction(new Notification.Action.Builder(null,"Ответить",answer).build())
    .addAction(new Notification.Action.Builder(null,"Отклонить",reject).build());
  }
  try{nm.notify("orbita-event",(int)id,n.build());}catch(SecurityException ignored){}
 }
 static void dismiss(Context c,long id){c.getSystemService(NotificationManager.class).cancel("orbita-event",(int)id);}
 static void decline(Context c,long id){
  dismiss(c,id);OrbitaTelecom.end();
  sendDecline(id);
 }
 static void sendDecline(long id){
  Api.IO.execute(()->{try{Api.current().request("voice/decline",obj("invite",id));}catch(Exception ignored){}});
 }
}
