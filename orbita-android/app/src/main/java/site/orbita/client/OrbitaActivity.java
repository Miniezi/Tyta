package site.orbita.client;

import android.app.*;
import android.content.*;
import android.net.Uri;
import android.os.*;
import android.widget.Toast;
import androidx.browser.customtabs.*;
import androidx.browser.trusted.*;
import com.google.androidbrowserhelper.trusted.SharedPreferencesTokenStore;
import com.google.androidbrowserhelper.trusted.TwaProviderPicker;
import org.json.JSONObject;
import java.io.ByteArrayOutputStream;
import java.net.URL;
import javax.net.ssl.HttpsURLConnection;
import java.nio.charset.StandardCharsets;

/** One validated browser session; no WebView, cookies or microphone access in the host. */
public final class OrbitaActivity extends Activity {
 static final Uri ORIGIN=Uri.parse("https://orbita-chat.duckdns.org");
 private Uri activeOrigin=ORIGIN;
 private CustomTabsSession session;
 private boolean bound,validated,navigated,launched,away;
 private int channelAttempts;
 private final Handler main=new Handler(Looper.getMainLooper());
 private final CustomTabsCallback callback=new CustomTabsCallback(){
  @Override public void onRelationshipValidationResult(int relation,Uri origin,boolean result,Bundle extras){
   if(relation==CustomTabsService.RELATION_USE_AS_ORIGIN&&activeOrigin.equals(origin)){validated=result;channel();}
  }
  @Override public void onNavigationEvent(int event,Bundle extras){
   if(event==NAVIGATION_STARTED){navigated=false;channelAttempts=0;CallPanel.disconnect();}
   if(event==NAVIGATION_FINISHED){navigated=true;channel();}
  }
  @Override public void onMessageChannelReady(Bundle extras){if(validated&&session!=null){CallPanel.connect(OrbitaActivity.this,session);session.postMessage("orbita-call-bridge-v1",null);main.postDelayed(()->{if(!CallPanel.ready&&channelAttempts<4)channel();},2000);}}
  @Override public void onPostMessage(String message,Bundle extras){if(validated)main.post(()->CallPanel.receive(message));}
 };
 private void channel(){if(validated&&navigated&&session!=null){channelAttempts++;session.requestPostMessageChannel(activeOrigin,activeOrigin,new Bundle());}}
 private final CustomTabsServiceConnection connection=new CustomTabsServiceConnection(){
  @Override public void onCustomTabsServiceConnected(ComponentName name,CustomTabsClient client){
   client.warmup(0);session=client.newSession(callback);if(session==null){fail();return;}
   session.validateRelationship(CustomTabsService.RELATION_USE_AS_ORIGIN,activeOrigin,null);
   new SharedPreferencesTokenStore(OrbitaActivity.this).store(Token.create(name.getPackageName(),getPackageManager()));
   Uri url=getIntent().getData();if(url==null||!"https".equals(url.getScheme())||!activeOrigin.getHost().equals(url.getHost())||url.getUserInfo()!=null||url.getPort()!=-1)url=Uri.parse(activeOrigin+"/");
   try{launched=true;new TrustedWebActivityIntentBuilder(url).build(session).launchTrustedWebActivity(OrbitaActivity.this);}catch(RuntimeException e){fail();}
  }
  @Override public void onServiceDisconnected(ComponentName name){session=null;CallPanel.disconnect();}
 };
 @Override public void onCreate(Bundle saved){super.onCreate(saved);
  Uri link=getIntent().getData();
  if(EmbeddedActivity.callback(link)&&getSharedPreferences("shell",MODE_PRIVATE).getBoolean("embedded",false)){
   startActivity(new Intent(this,EmbeddedActivity.class).setData(link)
    .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP|Intent.FLAG_ACTIVITY_SINGLE_TOP));
   finish();return;
  }
  discover();
 }
 private static Uri validOrigin(String input){
  try{
   Uri u=Uri.parse(input);String host=u.getHost();
   if(input.length()>260||!"https".equals(u.getScheme())||host==null||!host.matches("(?i)([a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?[.])+[a-z]([a-z0-9-]{0,61}[a-z0-9])?")||host.matches("(?i).*[.](local|localhost|internal|test|invalid)")||
     u.getUserInfo()!=null||u.getPort()!=-1||u.getEncodedQuery()!=null||u.getEncodedFragment()!=null||!(input.equals("https://"+host)||input.equals("https://"+host+"/")))return null;
   return Uri.parse("https://"+host);
  }catch(RuntimeException e){return null;}
 }
 private static JSONObject fetchOrigin(Uri origin){
  HttpsURLConnection connection=null;
  try{
   connection=(HttpsURLConnection)new URL(origin+"/api/android/origin").openConnection();
   connection.setInstanceFollowRedirects(false);connection.setConnectTimeout(2200);connection.setReadTimeout(2200);
   connection.setRequestProperty("Accept","application/json");
   if(connection.getResponseCode()!=200)return null;
   try(var input=connection.getInputStream();var body=new ByteArrayOutputStream()){
    byte[] buffer=new byte[512];int n;
    while((n=input.read(buffer))!=-1){if(body.size()+n>4096)return null;body.write(buffer,0,n);}
    JSONObject json=new JSONObject(new String(body.toByteArray(),StandardCharsets.UTF_8));
    return "orbita".equals(json.optString("service"))&&json.has("origin")?json:null;
   }
  }catch(Exception e){return null;}finally{if(connection!=null)connection.disconnect();}
 }
 private void discover(){
  var settings=getSharedPreferences("orbita_server",MODE_PRIVATE);
  Uri cache=validOrigin(settings.getString("origin",""));
  if(Uri.parse("https://orbita-chat.misamisani112.chatgpt.site").equals(cache)){settings.edit().remove("origin").remove("declined").apply();cache=null;}
  final Uri cachedOrigin=cache;
  new Thread(()->{
   JSONObject remote=fetchOrigin(ORIGIN);
   Uri advertised=remote==null?cachedOrigin:validOrigin(remote.optString("origin",""));
   Uri choice=advertised!=null&&!ORIGIN.equals(advertised)&&fetchOrigin(advertised)!=null?advertised:ORIGIN;
   main.post(()->{
    if(isFinishing()||isDestroyed())return;
    if(!ORIGIN.equals(choice)&&!choice.equals(cachedOrigin)&&!choice.toString().equals(settings.getString("declined",""))){
     new AlertDialog.Builder(this).setTitle("Новый адрес Орбиты").setMessage("Основной сервер предлагает открыть "+choice+". На новом адресе может понадобиться повторный вход.")
     .setPositiveButton("Открыть новый",(d,w)->{settings.edit().putString("origin",choice.toString()).remove("declined").apply();activeOrigin=choice;launch();})
     .setNegativeButton("Остаться на основном",(d,w)->{settings.edit().putString("declined",choice.toString()).apply();launch();})
     .setOnCancelListener(d->launch()).show();
    }else{
     if(remote!=null&&remote.isNull("origin"))settings.edit().remove("origin").remove("declined").apply();
     activeOrigin=choice.equals(cachedOrigin)?choice:ORIGIN;launch();
    }
   });
  },"orbita-origin").start();
 }
 private void launch(){
  // A Custom Tabs provider alone cannot guarantee a verified full-screen TWA.
  TwaProviderPicker.Action choice=TwaProviderPicker.pickProvider(getPackageManager());
  String browser=choice.provider;
  if(browser==null){fail();return;}
  if(choice.launchMode!=TwaProviderPicker.LaunchMode.TRUSTED_WEB_ACTIVITY){
   Toast.makeText(this,"Для режима без адресной строки установите или обновите Chrome.",Toast.LENGTH_LONG).show();
   browser=CustomTabsClient.getPackageName(this,null);
   if(browser==null){fail();return;}
  }
  bound=CustomTabsClient.bindCustomTabsService(this,browser,connection);
  if(!bound)fail();
 }
 private void fail(){Toast.makeText(this,"Не удалось открыть Орбиту. Установите актуальный Chrome.",Toast.LENGTH_LONG).show();finish();}
 @Override protected void onStop(){super.onStop();if(launched)away=true;}
 @Override protected void onResume(){super.onResume();if(away)finish();}
 @Override protected void onDestroy(){CallPanel.disconnect();if(bound)unbindService(connection);main.removeCallbacksAndMessages(null);super.onDestroy();}
}
