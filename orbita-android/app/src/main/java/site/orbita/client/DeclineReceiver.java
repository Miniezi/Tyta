package site.orbita.client;
import android.content.*;
public final class DeclineReceiver extends BroadcastReceiver {
 @Override public void onReceive(Context c,Intent intent){
  long id=intent.getLongExtra("invite",0);
  if(id>0){
   PushService.dismiss(c,id);OrbitaTelecom.end();
   PendingResult pending=goAsync();
   Api.IO.execute(()->{
    try{Api.current().request("voice/decline",Api.obj("invite",id));}
    catch(Exception ignored){}finally{pending.finish();}
   });
  }
 }
}
