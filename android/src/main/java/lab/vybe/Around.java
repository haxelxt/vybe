package lab.vybe;

import android.Manifest;
import android.annotation.SuppressLint;
import android.content.Context;
import android.content.pm.PackageManager;
import android.location.Location;
import android.location.LocationListener;
import android.location.LocationManager;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.function.IntConsumer;

/** People in range and the notes exchanged with them. Fast while a screen is watching,
 *  slow and without the position while VYBE shares in the background. */
final class Around {
    enum Match { NONE, RECENT, ARTIST, SONG }

    record Person(String id, int avatar, String title, String artist, Match match) {}
    record Message(boolean mine, String text) {}
    record Chat(String id, int avatar, String name, long total, List<Message> messages) {
        boolean open() { return name != null; }
        Message last() { return messages.get(messages.size() - 1); }
        boolean unread() { return Notices.unread(app, this); }
    }

    /** Nickname and song are null when they were not visible at the time of the block. */
    record Blocked(String id, int avatar, String name, String title, String artist) {}

    enum State { LOADING, READY, FAILED }

    static final int NOTE_LIMIT = 280;
    private static final int EVERY = 3000, QUIET = 30000;
    private static final float PRECISE = 100;
    private static final long FRESH = 2 * 60 * 1_000_000_000L, SETTLED = 10 * 1_000_000_000L;
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private static State state = State.LOADING;
    private static boolean visible, limited;
    private static List<Person> people = List.of();
    private static List<Chat> chats = List.of();
    private static List<Blocked> blocked = List.of();
    private static Context app;
    private static Runnable observer;
    private static boolean quiet;
    private static Location fix;
    private static int round;
    private static final Runnable poll = Around::refresh;

    // Every method is spelled out: before Android 11 they have no default implementation.
    private static final LocationListener listener = new LocationListener() {
        @Override public void onLocationChanged(Location location) { accept(location); }
        @Override public void onStatusChanged(String provider, int status, Bundle extras) {}
        @Override public void onProviderEnabled(String provider) {}
        @Override public void onProviderDisabled(String provider) {}
    };

    static State state() { return state; }
    static boolean visible() { return visible; }
    /** Too many different places in a short time: nobody to see, nor to be seen by. */
    static boolean limited() { return limited; }
    static List<Person> people() { return people; }
    static List<Chat> chats() { return chats; }
    static List<Blocked> blocked() { return blocked; }

    static Person person(String id) {
        for (Person person : people) if (person.id().equals(id)) return person;
        return null;
    }

    static Chat chat(String id) {
        for (Chat chat : chats) if (chat.id().equals(id)) return chat;
        return null;
    }

    static boolean mayLocate(Context context) {
        return context.checkSelfPermission(Manifest.permission.ACCESS_FINE_LOCATION)
                == PackageManager.PERMISSION_GRANTED;
    }

    static boolean locationOn(Context context) {
        LocationManager manager = context.getSystemService(LocationManager.class);
        return manager.isProviderEnabled(LocationManager.GPS_PROVIDER)
                || manager.isProviderEnabled(LocationManager.NETWORK_PROVIDER);
    }

    static void watch(Context context, Runnable changed) {
        app = context.getApplicationContext();
        observer = changed;
        locate();
        refresh();
    }

    static void stop() {
        observer = null;
        round++;
        MAIN.removeCallbacks(poll);
        app.getSystemService(LocationManager.class).removeUpdates(listener);
        if (quiet) MAIN.postDelayed(poll, QUIET);
    }

    /** Keeps looking for notes and messages while no screen does. */
    static void background(Context context, boolean on) {
        if (quiet == on) return;
        app = context.getApplicationContext();
        quiet = on;
        if (observer != null) return;
        round++;
        MAIN.removeCallbacks(poll);
        if (on) MAIN.postDelayed(poll, QUIET);
    }

    @SuppressLint("MissingPermission")
    private static void locate() {
        if (!mayLocate(app)) return;
        LocationManager manager = app.getSystemService(LocationManager.class);
        for (String provider : manager.getProviders(true)) {
            if (provider.equals(LocationManager.PASSIVE_PROVIDER)) continue;
            Location last = manager.getLastKnownLocation(provider);
            if (last != null) accept(last);
            manager.requestLocationUpdates(provider, EVERY, 0, listener, Looper.getMainLooper());
        }
    }

    private static long age(Location location) {
        return SystemClock.elapsedRealtimeNanos() - location.getElapsedRealtimeNanos();
    }

    // Cells of 100 metres make sense only with a fix at least that precise.
    private static void accept(Location next) {
        if (!next.hasAccuracy() || next.getAccuracy() > PRECISE || age(next) > FRESH) return;
        if (fix == null || age(fix) > SETTLED || next.getAccuracy() <= fix.getAccuracy()) fix = next;
    }

    static boolean watched() { return observer != null; }

    /** Forgets everybody, and whatever is still on its way. */
    static void reset() {
        round++;
        MAIN.removeCallbacks(poll);
        state = State.LOADING;
        visible = limited = false;
        people = List.of();
        chats = List.of();
        blocked = List.of();
        fix = null;
    }

    static void refresh() {
        if (observer == null && !quiet) return;
        MAIN.removeCallbacks(poll);
        int current = ++round;
        Location here = observer != null && fix != null && age(fix) <= FRESH && mayLocate(app) ? fix : null;
        Device.NETWORK.execute(() -> {
            // Without a profile there is nobody to ask for, and no key to ask with.
            if (!Device.enrolled(app)) return;
            Device.Reply reply = null;
            JSONObject body = null;
            try {
                reply = Device.call("POST", "/api/me/nearby", new JSONObject().put("place",
                        here == null ? JSONObject.NULL : new JSONObject()
                                .put("lat", here.getLatitude()).put("lon", here.getLongitude())));
                if (reply.code() == 200) body = new JSONObject(reply.body());
            } catch (Exception unavailable) {
                // Shown as a failure below, then retried.
            }
            int code = reply == null ? 0 : reply.code();
            JSONObject data = body;
            MAIN.post(() -> {
                if (round != current) return;
                if (observer != null) {
                    receive(code, data);
                    observer.run();
                } else if (data != null) {
                    receive(code, data);
                    Notices.update(app, chats);
                }
                MAIN.postDelayed(poll, observer != null ? EVERY : QUIET);
            });
        });
    }

    private static void receive(int code, JSONObject data) {
        // The server no longer knows this phone: introduce it again.
        if (code == 404) {
            state = State.LOADING;
            Bridge.configure(app);
            return;
        }
        try {
            if (data == null) throw new JSONException("No data");
            List<Person> nextPeople = new ArrayList<>();
            JSONArray list = data.getJSONArray("people");
            for (int i = 0; i < list.length(); i++) {
                JSONObject item = list.getJSONObject(i);
                nextPeople.add(new Person(item.getString("person"), item.getInt("avatar"),
                        item.getString("title"), item.getString("artist"),
                        Match.valueOf(item.getString("match").toUpperCase(Locale.ROOT))));
            }
            List<Chat> nextChats = new ArrayList<>();
            list = data.getJSONArray("chats");
            for (int i = 0; i < list.length(); i++) {
                JSONObject item = list.getJSONObject(i);
                List<Message> messages = new ArrayList<>();
                JSONArray texts = item.getJSONArray("messages");
                for (int k = 0; k < texts.length(); k++) {
                    JSONObject text = texts.getJSONObject(k);
                    messages.add(new Message(text.getBoolean("mine"), text.getString("text")));
                }
                nextChats.add(new Chat(item.getString("person"), item.getInt("avatar"),
                        item.isNull("name") ? null : item.getString("name"),
                        item.getLong("total"), messages));
            }
            List<Blocked> nextBlocked = new ArrayList<>();
            list = data.getJSONArray("blocked");
            for (int i = 0; i < list.length(); i++) {
                JSONObject item = list.getJSONObject(i);
                JSONObject song = item.optJSONObject("song");
                nextBlocked.add(new Blocked(item.getString("person"), item.getInt("avatar"),
                        item.isNull("name") ? null : item.getString("name"),
                        song == null ? null : song.getString("title"),
                        song == null ? null : song.getString("artist")));
            }
            people = nextPeople;
            chats = nextChats;
            blocked = nextBlocked;
            visible = data.getBoolean("visible");
            limited = data.getBoolean("limited");
            state = State.READY;
            Notices.prune(app, chats);
        } catch (JSONException | IllegalArgumentException invalid) {
            state = State.FAILED;
        }
    }

    static void write(String person, String text, IntConsumer done) {
        act(person, "note", Map.of("text", text), done);
    }

    static void ignore(String person, IntConsumer done) { act(person, "ignore", Map.of(), done); }
    static void block(String person, IntConsumer done) { act(person, "block", Map.of(), done); }
    static void unblock(String person, IntConsumer done) { act(person, "unblock", Map.of(), done); }

    /** Also blocks the person. */
    static void report(String person, String reason, IntConsumer done) {
        act(person, "report", Map.of("reason", reason), done);
    }

    // Reports the HTTP status, or 0 when the server cannot be reached.
    private static void act(String person, String action, Map<String, String> body, IntConsumer done) {
        Device.NETWORK.execute(() -> {
            int code = 0;
            try {
                code = !Device.enrolled(app) ? 404 : Device.call("POST", "/api/people/" + person + "/" + action,
                        body.isEmpty() ? null : new JSONObject(body)).code();
            } catch (Exception unavailable) {
                // The caller explains it.
            }
            int result = code;
            MAIN.post(() -> {
                done.accept(result);
                refresh();
            });
        });
    }
}
