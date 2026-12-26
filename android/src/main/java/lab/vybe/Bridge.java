package lab.vybe;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.media.MediaMetadata;
import android.media.session.MediaController;
import android.media.session.MediaSessionManager;
import android.media.session.PlaybackState;
import android.os.Handler;
import android.os.Looper;
import android.service.notification.NotificationListenerService;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Set;

public class Bridge extends NotificationListenerService {
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static Bridge connected;
    private static volatile long revision;
    private static int status = R.string.waiting;
    private static Music.Song current;
    private static Runnable observer;
    private static Runnable timer;
    // In a row, only touched by the main thread.
    private static int failures;
    // Without a song, how often the profile page checks that the server still answers.
    private static final int CHECK = 10000;
    // Whether the server has everything and there is no song to repeat: whatever is sent
    // then is only a check, for the profile page.
    private static boolean settled;
    private static boolean watched;

    private MediaSessionManager manager;
    private final List<MediaController> players = new ArrayList<>();
    private boolean watching;
    private final MediaSessionManager.OnActiveSessionsChangedListener sessions = this::attach;
    private final Runnable changed = () -> sync(this);
    private final MediaController.Callback callback = new MediaController.Callback() {
        @Override public void onMetadataChanged(MediaMetadata data) { schedule(); }
        @Override public void onPlaybackStateChanged(PlaybackState state) { schedule(); }
        @Override public void onSessionDestroyed() { reload(); }
    };

    static SharedPreferences prefs(Context context) {
        return context.getSharedPreferences("vybe", MODE_PRIVATE);
    }

    static void observe(Runnable listener) {
        observer = listener;
        watched = false;
    }

    /** For the profile page, which also tells when the server does not answer. */
    static void watch(Context context, Runnable listener) {
        observer = listener;
        watched = true;
        if (settled || failures > 0) send(context);
    }

    static int status() { return status; }
    static Music.Song current() { return current; }
    static boolean hasAccess() { return connected != null; }

    @Override public void onListenerConnected() {
        connected = this;
        manager = getSystemService(MediaSessionManager.class);
        configure(this);
    }

    @Override public void onListenerDisconnected() { disconnect(); }
    @Override public void onDestroy() { disconnect(); super.onDestroy(); }

    private void disconnect() {
        if (connected != this) return;
        connected = null;
        stopWatching();
        sync(this);
    }

    static void configure(Context context) {
        if (connected != null) {
            connected.stopWatching();
            if (prefs(context).getBoolean("enabled", false)) {
                connected.startWatching();
                return;
            }
        }
        sync(context);
    }

    private void startWatching() {
        try {
            manager.addOnActiveSessionsChangedListener(sessions,
                    new ComponentName(this, Bridge.class), MAIN);
            watching = true;
            reload();
        } catch (SecurityException denied) {
            disconnect();
        }
    }

    private void reload() {
        if (!watching) return;
        try {
            attach(manager.getActiveSessions(new ComponentName(this, Bridge.class)));
        } catch (SecurityException denied) {
            disconnect();
        }
    }

    private void stopWatching() {
        if (watching) manager.removeOnActiveSessionsChangedListener(sessions);
        watching = false;
        detach();
    }

    private void detach() {
        MAIN.removeCallbacks(changed);
        for (MediaController player : players) player.unregisterCallback(callback);
        players.clear();
    }

    private void attach(List<MediaController> active) {
        if (!watching) return;
        detach();
        Set<String> selected = prefs(this).getStringSet("sources", Collections.emptySet());
        if (active != null) {
            for (MediaController player : active) {
                if (!Music.allowed(player.getPackageName(), selected)) continue;
                players.add(player);
                player.registerCallback(callback, MAIN);
            }
        }
        sync(this);
    }

    private void schedule() {
        if (!watching) return;
        MAIN.removeCallbacks(changed);
        MAIN.postDelayed(changed, 250);
    }

    private Music.Song readSong() {
        for (MediaController player : players) {
            PlaybackState state = player.getPlaybackState();
            if (state == null || state.getState() != PlaybackState.STATE_PLAYING) continue;
            MediaMetadata data = player.getMetadata();
            if (data == null) continue;
            Music.Song song = Music.song(data.getString(MediaMetadata.METADATA_KEY_TITLE),
                    data.getString(MediaMetadata.METADATA_KEY_ARTIST),
                    data.getString(MediaMetadata.METADATA_KEY_ALBUM_ARTIST),
                    data.getString(MediaMetadata.METADATA_KEY_GENRE),
                    data.getString(MediaMetadata.METADATA_KEY_MEDIA_ID));
            if (song != null) return song;
        }
        return null;
    }

    private static void display(int message) {
        status = message;
        if (observer != null) observer.run();
    }

    // Main-thread state transitions invalidate queued tracks before a pause or source change.
    private static void sync(Context context) {
        settled = false;
        send(context);
    }

    private static void send(Context context) {
        if (settled && !watched) return;
        Context app = context.getApplicationContext();
        SharedPreferences settings = prefs(app);
        long version = ++revision;
        if (timer != null) MAIN.removeCallbacks(timer);
        boolean sharing = connected != null && settings.getBoolean("enabled", false);
        Around.background(app, sharing);
        Music.Song song = sharing ? connected.readSong() : null;
        current = song;
        if (song != null) settled = false;
        if (!settings.getBoolean("adult", false)) {
            display(R.string.waiting);
            return;
        }
        // The next time VYBE is opened Around finds out whether it is over.
        if (Device.excluded()) {
            settled = false;
            failures = 1;
            display(R.string.excluded);
            return;
        }
        String name = settings.getString("name", "");
        int avatar = settings.getInt("avatar", 0);
        if (!settled) display(R.string.syncing);
        Net.PROFILE.execute(() -> {
            // The profile may have been deleted since this was queued.
            if (revision != version || !Device.enrolled(app)) return;
            try {
                if (!Device.send(app, name, avatar, sharing, song)) {
                    MAIN.post(() -> forgotten(app));
                    return;
                }
                MAIN.post(() -> {
                    failures = 0;
                    Around.reachable();
                    if (revision != version) return;
                    display(!sharing ? R.string.paused : song == null ? R.string.ready : R.string.sent);
                    settled = song == null;
                    later(app, settled ? CHECK : 45000);
                });
            } catch (Exception unavailable) {
                MAIN.post(() -> {
                    if (revision != version) return;
                    if (Device.excluded()) {
                        settled = false;
                        failures = 1;
                        display(R.string.excluded);
                        return;
                    }
                    display(R.string.failed);
                    later(app, Net.pause(15000, 120000, ++failures, Math.random()));
                });
            }
        });
    }

    /** The server answered somebody else: no need to wait any longer. */
    static void reachable(Context app) {
        if (failures == 0) return;
        failures = 0;
        send(app);
    }

    /** Deletes the profile. Nothing changes on the phone unless the server confirms. */
    static void leave(Context context, Runnable failed) {
        Context app = context.getApplicationContext();
        revision++;
        if (timer != null) MAIN.removeCallbacks(timer);
        display(R.string.syncing);
        Net.PROFILE.execute(() -> {
            boolean done = false;
            try {
                done = Device.delete(app);
            } catch (Exception unavailable) {
                // Explained by the caller.
            }
            boolean gone = done;
            MAIN.post(() -> {
                if (gone) {
                    forgotten(app);
                } else {
                    failed.run();
                    sync(app);
                }
            });
        });
    }

    // Back to how VYBE was before registering.
    private static void forgotten(Context app) {
        boolean onScreen = observer != null || Around.watched();
        configure(app);
        Around.reset();
        if (onScreen) app.startActivity(new Intent(app, Setup.class)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_CLEAR_TASK));
    }

    private static void later(Context app, int delay) {
        timer = () -> send(app);
        MAIN.postDelayed(timer, delay);
    }
}
