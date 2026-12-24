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
        info.setText("VYBE Bridge\n\nConcedi accesso alle notifiche per rilevare le sessioni multimediali. Il permesso consente anche di leggere le notifiche. VYBE usa solo titolo e artista della sessione attiva, anche per video o podcast.\n\nCon USB e adb reverse i dati arrivano al profilo Alex sul PC. Attiva Android anche nel menu Cambia brano. Disattiva qui quando finisci.");
        layout.addView(info);
        Button settings = new Button(this);
        settings.setText("Apri accesso notifiche");
        settings.setOnClickListener(v -> startActivity(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)));
        layout.addView(settings);
        CheckBox enable = new CheckBox(this);
        enable.setText("Invia gli ascolti a Alex anche in background");
        android.content.SharedPreferences prefs = getSharedPreferences("bridge", MODE_PRIVATE);
        enable.setChecked(prefs.getBoolean("enabled",false));
        enable.setOnCheckedChangeListener((v,on) -> prefs.edit().putBoolean("enabled",on).apply());
        layout.addView(enable);
        setContentView(layout);
    }
}
