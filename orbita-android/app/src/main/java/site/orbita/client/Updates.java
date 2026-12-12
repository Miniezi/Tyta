package site.orbita.client;

import android.app.*;
import android.content.*;
import android.net.Uri;
import org.json.*;
import java.io.*;
import java.net.*;
import java.util.Scanner;
import javax.net.ssl.HttpsURLConnection;

final class Updates {
 static void check(Activity a,boolean manual){
  SharedPreferences prefs=a.getSharedPreferences("shell",0);
  if(!manual&&System.currentTimeMillis()-prefs.getLong("checked",0)<86400000L)return;
  prefs.edit().putLong("checked",System.currentTimeMillis()).apply();
  Api.IO.execute(()->{
   int best=0;
   try{
    HttpsURLConnection c=(HttpsURLConnection)new URL("https://api.github.com/repos/Miniezi/Tyta/releases?per_page=30").openConnection();
    c.setInstanceFollowRedirects(false);c.setConnectTimeout(5000);c.setReadTimeout(6000);
    c.setRequestProperty("User-Agent","OrbitaAndroid");
    try(InputStream in=c.getInputStream();Scanner s=new Scanner(in,"UTF-8")){
     JSONArray list=new JSONArray(s.useDelimiter("\\A").next());
     for(int i=0;i<list.length();i++){
      JSONObject r=list.getJSONObject(i);String tag=r.optString("tag_name");
      if(!r.optBoolean("draft")&&tag.matches("orbita-android-[0-9]{1,8}"))best=Math.max(best,Integer.parseInt(tag.substring(tag.lastIndexOf('-')+1)));
     }
    }finally{c.disconnect();}
    int current=a.getPackageManager().getPackageInfo(a.getPackageName(),0).versionCode;
    if(best+1000<=current)best=0;
   }catch(Exception e){best=-1;}
   int result=best;
   a.runOnUiThread(()->{
    if(a.isFinishing()||a.isDestroyed()||!a.hasWindowFocus()||VoiceService.active!=null)return;
    if(result<=0){if(manual)android.widget.Toast.makeText(a,result==0?"Установлена последняя сборка":"Не удалось проверить обновление",android.widget.Toast.LENGTH_LONG).show();return;}
    new AlertDialog.Builder(a).setTitle("Доступна сборка №"+result)
     .setMessage("Открыть выпуск Орбиты на GitHub? Установку нужно подтвердить вручную.")
     .setNegativeButton("Позже",null).setPositiveButton("Открыть",(d,w)->{
      try{a.startActivity(new Intent(Intent.ACTION_VIEW,Uri.parse("https://github.com/Miniezi/Tyta/releases/tag/orbita-android-"+result)));}catch(ActivityNotFoundException ignored){}
     }).show();
   });
  });
 }
}
