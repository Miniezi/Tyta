package site.orbita.client;
import android.webkit.CookieManager;
import org.json.*;
import java.net.*;
import java.io.*;
import java.nio.charset.StandardCharsets;
import javax.net.ssl.HttpsURLConnection;
import java.util.concurrent.*;

final class Api {
 static final String BASE="https://orbita-chat.duckdns.org";
 static final ExecutorService IO=Executors.newFixedThreadPool(2);
 private final String cookie, bearer;
 Api(String c,String b){cookie=c;bearer=b;}
 static Api current(){
  String cookies=CookieManager.getInstance().getCookie(BASE+"/");
  if(cookies!=null)for(String c:cookies.split(";")){
   if(c.trim().matches("orbita_session=[a-fA-F0-9]{64}"))return new Api(c.trim(),null);
  }
  return new Api(null,null);
 }
 static JSONObject obj(Object... pairs){
  JSONObject result=new JSONObject();
  try{for(int i=0;i<pairs.length;i+=2)result.put((String)pairs[i],pairs[i+1]);}
  catch(JSONException e){throw new IllegalArgumentException(e);}
  return result;
 }
 static final class Status extends IOException{
  final int code;
  Status(int c){super("HTTP "+c);code=c;}
 }
 JSONObject get(String path)throws Exception{return request(path,null);}
 JSONObject request(String path,JSONObject body)throws Exception{
  HttpsURLConnection c=(HttpsURLConnection)new URL(BASE+"/api/"+path).openConnection();
  try{
   c.setConnectTimeout(5000);c.setReadTimeout(7000);c.setInstanceFollowRedirects(false);c.setUseCaches(false);
   if(cookie!=null)c.setRequestProperty("Cookie",cookie);
   if(bearer!=null)c.setRequestProperty("Authorization","Bearer "+bearer);
   if(body!=null){
    c.setRequestMethod("POST");c.setDoOutput(true);
    c.setRequestProperty("Origin",BASE);c.setRequestProperty("Content-Type","application/json");
    try(OutputStream o=c.getOutputStream()){o.write(body.toString().getBytes(StandardCharsets.UTF_8));}
   }
   int status=c.getResponseCode();
   if(status!=200)throw new Status(status);
   try(InputStream in=c.getInputStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){
    byte[] buf=new byte[8192];int n;
    while((n=in.read(buf))!=-1){if(out.size()+n>4194304)throw new IOException();out.write(buf,0,n);}
    return new JSONObject(out.toString("UTF-8"));
   }
  }finally{c.disconnect();}
 }
}
