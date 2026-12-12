package site.orbita.client;
import android.app.Application;
import android.content.Context;
import com.google.firebase.*;
import org.json.JSONObject;

public final class OrbitaApp extends Application {
 @Override public void onCreate(){
  super.onCreate();
  String saved=getSharedPreferences("push",0).getString("config","");
  if(!saved.isEmpty())try{configure(this,new JSONObject(saved));}catch(Exception ignored){}
 }
 static synchronized void configure(Context c,JSONObject cfg)throws Exception{
  if(!FirebaseApp.getApps(c).isEmpty())return;
  FirebaseOptions options=new FirebaseOptions.Builder()
   .setApplicationId(cfg.getString("appId")).setProjectId(cfg.getString("projectId"))
   .setApiKey(cfg.getString("apiKey")).setGcmSenderId(cfg.getString("senderId")).build();
  FirebaseApp.initializeApp(c,options);
  c.getSharedPreferences("push",0).edit().putString("config",cfg.toString()).apply();
 }
}
