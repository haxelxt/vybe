package lab.vybe;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.provider.Settings;
import android.widget.*;

public class Setup extends Activity {
    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(48,80,48,48);
        TextView info = new TextView(this);
        info.setText(R.string.info);
        layout.addView(info);
        Button settings = new Button(this);
        settings.setText(R.string.settings);
        settings.setOnClickListener(v -> startActivity(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)));
        layout.addView(settings);
        CheckBox enable = new CheckBox(this);
        enable.setText(R.string.enable);
        android.content.SharedPreferences prefs = getSharedPreferences("bridge", MODE_PRIVATE);
        enable.setChecked(prefs.getBoolean("enabled",false));
        enable.setOnCheckedChangeListener((v,on) -> prefs.edit().putBoolean("enabled",on).apply());
        layout.addView(enable);
        EditText code = new EditText(this);
        code.setHint(R.string.code);
        code.setSingleLine(true);
        layout.addView(code);
        Button pair = new Button(this);
        pair.setText(R.string.pair);
        layout.addView(pair);
        TextView status = new TextView(this);
        layout.addView(status);
        pair.setOnClickListener(v -> {
            String pin = code.getText().toString().trim().toUpperCase(java.util.Locale.ROOT);
            pair.setEnabled(false);
            new Thread(() -> {
                int result;
                try {
                    String reply = Bridge.request("pair", null, new org.json.JSONObject().put("code",pin));
                    prefs.edit().putString("token", new org.json.JSONObject(reply).getString("token")).apply();
                    result = R.string.connected;
                } catch (Exception unavailable) {
                    result = R.string.failed;
                }
                final int message = result;
                runOnUiThread(() -> {
                    status.setText(message);
                    pair.setEnabled(true);
                });
            }).start();
        });
        ScrollView scroll = new ScrollView(this);
        scroll.addView(layout);
        setContentView(scroll);
    }
}
