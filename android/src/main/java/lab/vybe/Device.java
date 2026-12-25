package lab.vybe;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;

import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import javax.crypto.KeyGenerator;
import javax.crypto.Mac;
import org.json.JSONObject;

final class Device {
    private static final String ALIAS = "vybe.install.v1";
    // Set while a deletion is not confirmed: the answer of the server may have been lost.
    private static final String LEAVING = "leaving";

    private static volatile boolean excluded;

    // The key stays in the Android Keystore. One at a time, or two threads would create two,
    // and never after the profile is gone, or a late request would leave a new one behind.
    private static synchronized String credential(Context app) throws Exception {
        if (!enrolled(app)) throw new IOException("No profile");
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        if (!store.containsAlias(ALIAS)) {
            KeyGenerator generator = KeyGenerator.getInstance(
                    KeyProperties.KEY_ALGORITHM_HMAC_SHA256, "AndroidKeyStore");
            generator.init(new KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN)
                    .setKeySize(256).build());
            generator.generateKey();
        }
        Mac mac = Mac.getInstance("HmacSHA256");
        mac.init(store.getKey(ALIAS, null));
        byte[] bytes = mac.doFinal("vybe/local/v1".getBytes(StandardCharsets.UTF_8));
        StringBuilder value = new StringBuilder(64);
        for (byte b : bytes) {
            value.append(Character.forDigit((b & 255) >>> 4, 16));
            value.append(Character.forDigit(b & 15, 16));
        }
        return value.toString();
    }

    static boolean enrolled(Context app) { return Bridge.prefs(app).getBoolean("adult", false); }

    /** False if the profile turned out to be deleted, and nothing was sent. */
    static boolean send(Context app, String name, int avatar, boolean sharing, Music.Song song)
            throws Exception {
        SharedPreferences prefs = Bridge.prefs(app);
        JSONObject profile = new JSONObject().put("name", name).put("avatar", avatar)
                .put("adult", true);
        JSONObject body = new JSONObject(profile.toString()).put("sharing", sharing)
                .put("song", song == null ? JSONObject.NULL : new JSONObject()
                        .put("title", song.title()).put("artist", song.artist()));
        int code = call(app, "PUT", "/api/me/playback", body).code();
        if (code == 404) {
            if (prefs.getBoolean(LEAVING, false)) {
                forget(app);
                return false;
            }
            // The server creates a profile only when asked to.
            if (call(app, "POST", "/api/me", profile).code() == 204) {
                code = call(app, "PUT", "/api/me/playback", body).code();
            }
        }
        if (code != 204) throw new IOException("Update rejected");
        if (prefs.contains(LEAVING)) prefs.edit().remove(LEAVING).apply();
        return true;
    }

    /** Whether the server confirmed. Until then everything stays on the phone. */
    static boolean delete(Context app) throws Exception {
        Bridge.prefs(app).edit().putBoolean(LEAVING, true).commit();
        int code = call(app, "DELETE", "/api/me", null).code();
        // 404: already gone, only the confirmation was lost.
        if (code != 204 && code != 404) return false;
        forget(app);
        return true;
    }

    // The preferences go last: interrupted before that, the next attempt starts over.
    private static synchronized void forget(Context app) throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        // Somebody excluded stays the same person: a new key would let them in again.
        if (!excluded) store.deleteEntry(ALIAS);
        Notices.clear(app);
        Bridge.prefs(app).edit().clear().commit();
    }

    /** Until a request goes through again. Whatever repeats by itself stops meanwhile. */
    static boolean excluded() { return excluded; }

    static Net.Reply call(Context app, String method, String path, JSONObject body) throws Exception {
        Net.Reply reply = Net.call(BuildConfig.SERVER, credential(app), method, path,
                body == null ? null : body.toString());
        if (reply.excluded()) excluded = true;
        // 404: readmitted after deleting the profile, it can register again.
        else if ((reply.code() / 100 == 2 || reply.code() == 404) && !method.equals("DELETE")) excluded = false;
        return reply;
    }
}
