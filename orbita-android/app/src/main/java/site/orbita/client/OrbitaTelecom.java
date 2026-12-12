package site.orbita.client;

import android.content.*;
import android.net.Uri;
import android.os.*;
import android.telecom.*;
import org.json.JSONObject;

/** Self-managed calls coexist with the system dialer; no access to the call log. */
public final class OrbitaTelecom extends ConnectionService {
 private static Connection ringing;
 static void incoming(Context c,JSONObject item){
  try{
   TelecomManager tm=c.getSystemService(TelecomManager.class);
   PhoneAccountHandle handle=new PhoneAccountHandle(new ComponentName(c,OrbitaTelecom.class),"orbita");
   tm.registerPhoneAccount(PhoneAccount.builder(handle,"Орбита").setCapabilities(PhoneAccount.CAPABILITY_SELF_MANAGED).build());
   Bundle args=new Bundle();args.putString("event",item.toString());
   args.putParcelable(TelecomManager.EXTRA_INCOMING_CALL_ADDRESS,Uri.fromParts("sip","orbita@orbita-chat.duckdns.org",null));
   tm.addNewIncomingCall(handle,args);
  }catch(RuntimeException e){PushService.notifyItem(c,item);}
 }
 static void answered(){if(ringing!=null)ringing.setActive();}
 static void end(){
  Connection c=ringing;ringing=null;
  if(c!=null){c.setDisconnected(new DisconnectCause(DisconnectCause.LOCAL));c.destroy();}
 }
 @Override public Connection onCreateIncomingConnection(PhoneAccountHandle manager,ConnectionRequest request){
  try{
   JSONObject item=new JSONObject(request.getExtras().getString("event"));
   if(ringing!=null||VoiceService.active!=null)return Connection.createFailedConnection(new DisconnectCause(DisconnectCause.BUSY));
   Connection c=new Connection(){
    @Override public void onShowIncomingCallUi(){PushService.notifyItem(OrbitaTelecom.this,item);}
    @Override public void onAnswer(){try{startActivity(PushService.incomingIntent(OrbitaTelecom.this,item).putExtra("answer",true));}
     catch(RuntimeException e){PushService.notifyItem(OrbitaTelecom.this,item);}}
    @Override public void onReject(){PushService.decline(OrbitaTelecom.this,item.optLong("id"));}
    @Override public void onDisconnect(){if(VoiceService.active!=null)VoiceService.active.action("end");end();}
    @Override public void onAbort(){end();}
   };
   c.setConnectionProperties(Connection.PROPERTY_SELF_MANAGED);
   c.setAudioModeIsVoip(true);c.setAddress(request.getAddress(),TelecomManager.PRESENTATION_ALLOWED);
   c.setCallerDisplayName("Орбита",TelecomManager.PRESENTATION_ALLOWED);
   ringing=c;c.setRinging();
   new Handler(Looper.getMainLooper()).postDelayed(()->{
    if(ringing==c&&c.getState()==Connection.STATE_RINGING){
     PushService.dismiss(this,item.optLong("id"));end();
    }
   },Math.max(1,item.optLong("created")+30000-System.currentTimeMillis()));
   return c;
  }catch(Exception e){return Connection.createFailedConnection(new DisconnectCause(DisconnectCause.ERROR));}
 }
 @Override public void onCreateIncomingConnectionFailed(PhoneAccountHandle manager,ConnectionRequest request){
  try{PushService.notifyItem(this,new JSONObject(request.getExtras().getString("event")));}catch(Exception ignored){}
 }
}
