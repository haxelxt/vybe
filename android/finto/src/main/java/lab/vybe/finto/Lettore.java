package lab.vybe.finto;

import android.app.Activity;
import android.content.Intent;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Bundle;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

/** Publishes a real media session without audio. Driven by its buttons or by "am start" extras. */
public class Lettore extends Activity {
    private static final String[][] SONGS = {{"Midnight City", "M83"}, {"Teardrop", "Massive Attack"},
            {"La cura", "Franco Battiato"}, {"Hyperballad", "Björk"}};

    // Outlives the activity, like the session of a real player in the background.
    private static MediaSession session;
    private static String title = SONGS[0][0], artist = SONGS[0][1], genre = "";
    private static boolean playing;
    private static int index;

    private TextView label;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        if (session == null) session = new MediaSession(getApplicationContext(), "finto");
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(60, 200, 60, 60);
        layout.setFitsSystemWindows(true);
        label = new TextView(this);
        label.setTextSize(24);
        layout.addView(label);
        button(layout, "Riproduci / Pausa", () -> playing = !playing);
        button(layout, "Brano successivo", () -> {
            index = (index + 1) % SONGS.length;
            play(SONGS[index][0], SONGS[index][1], "");
        });
        button(layout, "Podcast", () -> play("Notizie del giorno", "Radio finta", "Podcast"));
        setContentView(layout);
        command(getIntent());
    }

    @Override protected void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        command(intent);
    }

    private void button(LinearLayout layout, String text, Runnable action) {
        Button view = new Button(this);
        view.setText(text);
        view.setOnClickListener(v -> {
            action.run();
            publish();
        });
        layout.addView(view);
    }

    private static void play(String newTitle, String newArtist, String newGenre) {
        title = newTitle;
        artist = newArtist;
        genre = newGenre;
        playing = true;
    }

    private void command(Intent intent) {
        if (intent.hasExtra("title")) {
            play(intent.getStringExtra("title"), intent.getStringExtra("artist"), intent.getStringExtra("genre"));
        }
        if (intent.hasExtra("playing")) playing = intent.getBooleanExtra("playing", false);
        publish();
    }

    private void publish() {
        session.setMetadata(new MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                .putString(MediaMetadata.METADATA_KEY_GENRE, genre).build());
        session.setPlaybackState(new PlaybackState.Builder()
                .setState(playing ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, 0, playing ? 1 : 0)
                .build());
        session.setActive(true);
        label.setText((playing ? "▶ " : "⏸ ") + title + "\n" + artist);
    }
}
