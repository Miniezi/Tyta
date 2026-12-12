package site.orbita.client;

import android.app.Activity;
import android.content.Context;
import android.content.Intent;
import android.os.Bundle;

/** Only dispatch the launcher intent. Never forward extras or URLs from another app. */
public final class StartActivity extends Activity {
 static boolean embedded(Context c){
  return c.getSharedPreferences("shell",MODE_PRIVATE).getBoolean("embedded",true);
 }
 @Override public void onCreate(Bundle state){
  super.onCreate(state);
  startActivity(new Intent(this,embedded(this)?EmbeddedActivity.class:OrbitaActivity.class));
  finish();
 }
}
