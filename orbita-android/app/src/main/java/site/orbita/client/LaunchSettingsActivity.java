package site.orbita.client;

import android.app.Activity;
import android.content.Intent;
import android.graphics.Color;
import android.os.Bundle;
import android.provider.Settings;
import android.view.View;
import android.widget.*;

/** Shortcut and app settings share the same preference. Intents never change it. */
public final class LaunchSettingsActivity extends Activity {
 private int dp(int value){return Math.round(value*getResources().getDisplayMetrics().density);}
 private TextView label(LinearLayout layout,String text,int size){
  TextView v=new TextView(this);v.setText(text);v.setTextSize(size);v.setTextColor(Color.rgb(222,231,236));
  v.setPadding(0,dp(12),0,dp(12));layout.addView(v);return v;
 }
 private RadioButton option(RadioGroup group,String title){
  RadioButton b=new RadioButton(this);b.setId(View.generateViewId());b.setText(title);
  b.setTextSize(17);b.setMinHeight(dp(56));group.addView(b);return b;
 }
 @Override public void onCreate(Bundle state){
  super.onCreate(state);
  ScrollView scroll=new ScrollView(this);
  scroll.setBackgroundColor(Color.rgb(19,25,31));
  int gap=dp(20);
  scroll.setOnApplyWindowInsetsListener((v,i)->{
   v.setPadding(gap+i.getSystemWindowInsetLeft(),gap+i.getSystemWindowInsetTop(),
     gap+i.getSystemWindowInsetRight(),gap+i.getSystemWindowInsetBottom());return i;
  });
  LinearLayout body=new LinearLayout(this);body.setOrientation(LinearLayout.VERTICAL);
  scroll.addView(body);setContentView(scroll);
  label(body,"Режим запуска",26);
  label(body,"Выбор сохранится на этом телефоне и применится при следующем запуске. У каждого режима свой вход в аккаунт.",15);
  RadioGroup group=new RadioGroup(this);body.addView(group);
  RadioButton embedded=option(group,"В приложении");
  RadioButton browser=option(group,"Через браузер · TWA");
  group.check((StartActivity.embedded(this)?embedded:browser).getId());
  label(body,"Встроенный режим работает без панели браузера. Для Web Push используйте совместимый браузер и включите подписку в Орбите.",15);
  group.setOnCheckedChangeListener((g,id)->{
   if(id==embedded.getId()||id==browser.getId())
    getSharedPreferences("shell",MODE_PRIVATE).edit().putBoolean("embedded",id==embedded.getId()).apply();
  });
  Button done=new Button(this);done.setText("Готово");done.setOnClickListener(v->finish());body.addView(done);
  Button notifications=new Button(this);notifications.setText("Уведомления Android");
  notifications.setOnClickListener(v->startActivity(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
   .putExtra(Settings.EXTRA_APP_PACKAGE,getPackageName())));
  body.addView(notifications);
 }
}
