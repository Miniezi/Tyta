package site.orbita.client;
import android.content.*;
public final class DeclineReceiver extends BroadcastReceiver {
 @Override public void onReceive(Context c,Intent intent){
  long id=intent.getLongExtra("invite",0);
  if(id>0)PushService.decline(c,id);
 }
}
