package site.orbita.client;

import android.Manifest;
import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;
import java.util.Collections;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import android.annotation.SuppressLint;
import androidx.activity.ComponentActivity;
import androidx.activity.OnBackPressedCallback;
import android.content.Intent;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.net.Uri;
import android.os.Bundle;
import android.view.View;
import android.webkit.*;
import android.widget.*;
import java.util.Arrays;

/** Private app surface. No JavascriptInterface, external pages or local file access. */
public final class EmbeddedActivity extends ComponentActivity {
 private static final String HOST="orbita-chat.duckdns.org";
 private static final Uri ORIGIN=Uri.parse("https://"+HOST);
 private static final int MIC=32, FILE=33;
 private WebView web;
 private Button retry;
 private ImageView splash;
 private PermissionRequest pending;
 private ValueCallback<Uri[]> chooser;
 private WebMessagePort port;
 private int generation;
 private boolean signedIn,resumed;
 private String script;
 private void requestNotifications(){
  if(!signedIn||!resumed||pending!=null||android.os.Build.VERSION.SDK_INT<33)return;
  var prefs=getSharedPreferences("shell",MODE_PRIVATE);
  if(prefs.getBoolean("askedNotifications",false)||
   checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS)==PackageManager.PERMISSION_GRANTED)return;
  prefs.edit().putBoolean("askedNotifications",true).apply();
  requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS},34);
 }
 private final Runnable syncVoice=()->{
  if(web!=null&&home())web.evaluateJavascript("window.orbitaNativeActive="+(VoiceService.active!=null),null);
 };
 @Override protected void onResume(){
  super.onResume();resumed=true;requestNotifications();
  VoiceService.webRefresh=syncVoice;syncVoice.run();
 }
 @Override protected void onPause(){if(VoiceService.webRefresh==syncVoice)VoiceService.webRefresh=null;resumed=false;super.onPause();}


 static boolean trusted(Uri uri){
  return uri!=null && "https".equals(uri.getScheme()) && HOST.equals(uri.getEncodedAuthority());
 }
 static boolean callback(Uri uri){
  return trusted(uri)&&"/api/auth/google/callback".equals(uri.getEncodedPath());
 }
 private boolean home(){return web.getUrl()!=null&&trusted(Uri.parse(web.getUrl()));}

 @SuppressLint("SetJavaScriptEnabled")
 @Override protected void onCreate(Bundle state){
  super.onCreate(state);
  int dark=Color.rgb(19,25,31);
  FrameLayout root=new FrameLayout(this);
  root.setBackgroundColor(dark);
  root.setOnApplyWindowInsetsListener((v,i)->{
   v.setPadding(i.getSystemWindowInsetLeft(),i.getSystemWindowInsetTop(),
    i.getSystemWindowInsetRight(),i.getSystemWindowInsetBottom());
   return i;
  });
  web=new WebView(this);
  web.setBackgroundColor(dark);
  root.addView(web);
  splash=new ImageView(this);
  splash.setImageResource(R.drawable.ic_orbita);
  splash.setScaleType(ImageView.ScaleType.CENTER);
  splash.setBackgroundColor(dark);
  root.addView(splash);
  retry=new Button(this);
  retry.setText("Нет соединения · Повторить");
  retry.setVisibility(View.GONE);
  retry.setOnClickListener(v->{retry.setVisibility(View.GONE);web.loadUrl(ORIGIN+"/");});
  root.addView(retry,new FrameLayout.LayoutParams(-2,-2,android.view.Gravity.CENTER));
  setContentView(root);
  WebSettings s=web.getSettings();
  s.setJavaScriptEnabled(true);
  s.setDomStorageEnabled(true);
  s.setAllowFileAccess(false);
  s.setAllowContentAccess(false);
  s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
  s.setSafeBrowsingEnabled(true);
  s.setUserAgentString(s.getUserAgentString()+" OrbitaEmbedded/2.1 OrbitaAndroid/2.2");
  CookieManager.getInstance().setAcceptThirdPartyCookies(web,false);
  try(InputStream asset=getAssets().open("shell.js");
      java.util.Scanner reader=new java.util.Scanner(asset,StandardCharsets.UTF_8.name())){
   script=reader.useDelimiter("\\A").next();
  }catch(java.io.IOException e){throw new IllegalStateException(e);}
  if(WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)){
   WebViewCompat.addWebMessageListener(web,"OrbitaShell",Collections.singleton(ORIGIN.toString()),
    (view,msg,source,mainFrame,reply)->{
     if(!mainFrame||!trusted(source)||!home()||msg.getType()!=androidx.webkit.WebMessageCompat.TYPE_STRING)return;
     String data=msg.getData();
     if("signed-in".equals(data)){
      signedIn=true;requestNotifications();Updates.check(this,false);
     }else if("signed-out".equals(data)){
      signedIn=false;
     }else if("logout".equals(data)){
      PushService.clear(this);
      if(VoiceService.active!=null)VoiceService.active.action("end");
     }else if(signedIn&&resumed&&data!=null&&data.matches("voice:[a-zA-Z0-9_-]{1,80}")){
      startActivity(new Intent(this,VoiceActivity.class).putExtra("room",data.substring(6)));
     }
    });
  }
  web.setWebViewClient(new WebViewClient(){
   @Override public boolean shouldOverrideUrlLoading(WebView w,WebResourceRequest r){
    Uri u=r.getUrl();
    if(trusted(u))return false;
    if(r.isForMainFrame()&&r.hasGesture()&&home()&&"orbita-settings://launch".equals(u.toString())){
     startActivity(new Intent(EmbeddedActivity.this,LaunchSettingsActivity.class));return true;
    }
    if(r.isForMainFrame() && "https".equals(u.getScheme()) &&
       (r.hasGesture() || "accounts.google.com".equals(u.getEncodedAuthority()))){
     try{startActivity(new Intent(Intent.ACTION_VIEW,u).addCategory(Intent.CATEGORY_BROWSABLE));}
     catch(android.content.ActivityNotFoundException e){Toast.makeText(EmbeddedActivity.this,"Для ссылки нужен браузер",Toast.LENGTH_LONG).show();}
    }
    return true;
   }
   @Override public void onPageStarted(WebView w,String url,Bitmap icon){
    signedIn=false;disconnect();
    if(!trusted(Uri.parse(url))){w.stopLoading();failed();}
   }
   @Override public void onPageFinished(WebView w,String url){
    if(!home()||!trusted(Uri.parse(url)))return;
    splash.setVisibility(View.GONE);
    CookieManager.getInstance().flush();
    if(callback(Uri.parse(url)))w.clearHistory();
    if("/".equals(Uri.parse(w.getUrl()).getPath())){
     w.evaluateJavascript(script,null);syncVoice.run();
     connect(generation,0);
    }
   }
   @Override public void onReceivedError(WebView w,WebResourceRequest r,WebResourceError e){
    if(r.isForMainFrame())failed();
   }
   @Override public void onReceivedHttpError(WebView w,WebResourceRequest r,WebResourceResponse e){
    if(r.isForMainFrame()&&e.getStatusCode()>=500)failed();
   }
  });
  web.setWebChromeClient(new WebChromeClient(){
   @Override public void onPermissionRequest(PermissionRequest request){
    if(!trusted(request.getOrigin())||!home()||pending!=null||
       !Arrays.asList(request.getResources()).contains(PermissionRequest.RESOURCE_AUDIO_CAPTURE)){
     request.deny();return;
    }
    pending=request;
    if(checkSelfPermission(Manifest.permission.RECORD_AUDIO)==PackageManager.PERMISSION_GRANTED)answer(true);
    else requestPermissions(new String[]{Manifest.permission.RECORD_AUDIO},MIC);
   }
   @Override public void onPermissionRequestCanceled(PermissionRequest request){if(request==pending)pending=null;}
   @Override public boolean onShowFileChooser(WebView w,ValueCallback<Uri[]> reply,FileChooserParams params){
    if(!home()||chooser!=null)return false;
    chooser=reply;
    try{startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"),FILE);}
    catch(android.content.ActivityNotFoundException e){chooser=null;return false;}
    return true;
   }
  });
  getOnBackPressedDispatcher().addCallback(this,new OnBackPressedCallback(true){
   @Override public void handleOnBackPressed(){
    if(web.canGoBack())web.goBack();else finish();
   }
  });
  load(getIntent());
 }
 private void failed(){
  splash.setVisibility(View.GONE);retry.setVisibility(View.VISIBLE);
 }
 private void load(Intent intent){
  Uri u=intent.getData();
  if(trusted(u)&&"/".equals(u.getPath())&&u.getQueryParameter("room")!=null){
   String room=u.getQueryParameter("room");
   if(home()&&"/".equals(Uri.parse(web.getUrl()).getPath())&&room.matches("[a-zA-Z0-9_-]{1,80}")){
    web.evaluateJavascript("window.dispatchEvent(new CustomEvent('orbita-room',{detail:"+org.json.JSONObject.quote(room)+"}))",null);
    return;
   }
   web.loadUrl(u.toString());return;
  }
  web.loadUrl(callback(u)?u.toString():ORIGIN+"/");
 }
 @Override protected void onNewIntent(Intent i){super.onNewIntent(i);if(trusted(i.getData()))load(i);}
 private void answer(boolean granted){
  PermissionRequest request=pending;pending=null;
  if(request==null)return;
  if(granted&&home()&&trusted(request.getOrigin()))request.grant(new String[]{PermissionRequest.RESOURCE_AUDIO_CAPTURE});
  else request.deny();
 }
 @Override public void onRequestPermissionsResult(int code,String[] p,int[] results){
  super.onRequestPermissionsResult(code,p,results);
  if(code==MIC)answer(results.length>0&&results[0]==PackageManager.PERMISSION_GRANTED);
 }
 @Override protected void onActivityResult(int code,int result,Intent data){
  super.onActivityResult(code,result,data);
  if(code==FILE&&chooser!=null){
   Uri uri=result==RESULT_OK&&data!=null?data.getData():null;
   ValueCallback<Uri[]> reply=chooser;chooser=null;
   reply.onReceiveValue(uri!=null&&"content".equals(uri.getScheme())&&home()?new Uri[]{uri}:null);
  }
 }
 private void disconnect(){
  generation++;answer(false);
  if(chooser!=null){chooser.onReceiveValue(null);chooser=null;}
  if(port!=null){port.close();port=null;CallPanel.disconnect();}
 }
 private void connect(int ticket,int attempt){
  if(generation!=ticket||isDestroyed()||!home())return;
  if(port!=null)port.close();
  WebMessagePort[] pair=web.createWebMessageChannel();
  port=pair[0];
  CallPanel.connect(this,(CallPanel.Transport)data->{
   if(port!=pair[0]||!home())return -1;
   port.postMessage(new WebMessage(data));return 0;
  });
  port.setWebMessageCallback(new WebMessagePort.WebMessageCallback(){
   @Override public void onMessage(WebMessagePort channel,WebMessage msg){
    if(port==channel&&home()&&msg.getData()!=null)CallPanel.receive(msg.getData());
   }
  });
  web.postWebMessage(new WebMessage("orbita-call-bridge-v1",new WebMessagePort[]{pair[1]}),ORIGIN);
  if(attempt<3)web.postDelayed(()->{if(!CallPanel.ready&&port==pair[0])connect(ticket,attempt+1);},1500);
 }
 @Override protected void onDestroy(){
  disconnect();web.stopLoading();((FrameLayout)web.getParent()).removeView(web);web.destroy();super.onDestroy();
 }
}
