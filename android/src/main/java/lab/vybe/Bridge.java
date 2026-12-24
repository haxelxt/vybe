package lab.vybe;

import android.content.ComponentName;
import android.media.MediaMetadata;
import android.media.session.*;
import android.service.notification.NotificationListenerService;
import java.net.*;
import java.util.concurrent.*;
import org.json.JSONObject;

public class Bridge extends NotificationListenerService {
    private ScheduledExecutorService worker;

    @Override public void onListenerConnected() {
        stopPolling();
        worker = Executors.newSingleThreadScheduledExecutor();
        worker.scheduleWithFixedDelay(this::sync, 0, 3, TimeUnit.SECONDS);
    }

    private void stopPolling() {
        if (worker != null) worker.shutdownNow();
    }
    @Override public void onListenerDisconnected() { stopPolling(); }
    @Override public void onDestroy() { stopPolling(); super.onDestroy(); }

    private String field(MediaMetadata data, String key) {
        String raw = data.getString(key);
        if (raw == null) return "";
        String value = raw.replaceAll("\\p{Cntrl}", " ").trim();
        return value.substring(0, value.offsetByCodePoints(0,
            Math.min(64, value.codePointCount(0, value.length()))));
    }

    private Object currentSong() throws Exception {
        MediaSessionManager manager = getSystemService(MediaSessionManager.class);
        for (MediaController player : manager.getActiveSessions(new ComponentName(this, Bridge.class))) {
            PlaybackState state = player.getPlaybackState();
            if (state == null || state.getState() != PlaybackState.STATE_PLAYING) continue;
            MediaMetadata data = player.getMetadata();
            if (data == null) continue;
            String title = field(data, MediaMetadata.METADATA_KEY_TITLE);
            String artist = field(data, MediaMetadata.METADATA_KEY_ARTIST);
            if (artist.isEmpty()) artist = field(data, MediaMetadata.METADATA_KEY_ALBUM_ARTIST);
            if (!title.isEmpty() && !artist.isEmpty())
                return new JSONObject().put("title", title).put("artist", artist).put("cover", 0);
        }
        return JSONObject.NULL;
    }

    private HttpURLConnection connect(URL url) throws java.io.IOException {
        HttpURLConnection conn = (HttpURLConnection) url.openConnection(Proxy.NO_PROXY);
        conn.setInstanceFollowRedirects(false);
        conn.setConnectTimeout(1500);
        conn.setReadTimeout(1500);
        return conn;
    }

    private void sync() {
        if (!getSharedPreferences("bridge", MODE_PRIVATE).getBoolean("enabled", false)) return;
        HttpURLConnection conn = null;
        try {
            URL url = new URL("http://127.0.0.1:4317/api/0?radius=150");
            conn = connect(url);
            try (java.io.BufferedReader reader = new java.io.BufferedReader(
                    new java.io.InputStreamReader(conn.getInputStream(), "UTF-8"))) {
                JSONObject view = new JSONObject(reader.readLine());
                if (!view.getBoolean("automatic") || !view.getBoolean("active")) return;
            }
            conn.disconnect();
            JSONObject body = new JSONObject().put("action","playback").put("song",currentSong());
            if (Thread.currentThread().isInterrupted() ||
                !getSharedPreferences("bridge", MODE_PRIVATE).getBoolean("enabled", false)) return;
            conn = connect(url);
            conn.setDoOutput(true);
            conn.setRequestProperty("Content-Type","application/json");
            try (java.io.OutputStream out = conn.getOutputStream()) {
                out.write(body.toString().getBytes(java.nio.charset.StandardCharsets.UTF_8));
            }
            conn.getResponseCode();
        } catch (Exception unavailable) {
            // Retry on the next tick. The server expires stale sessions independently.
        } finally {
            if (conn != null) conn.disconnect();
        }
    }
}
