package lab.vybe;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import javax.crypto.KeyGenerator;
import javax.crypto.Mac;
import org.json.JSONObject;

final class Device {
    static final ExecutorService NETWORK = Executors.newSingleThreadExecutor();
    private static final String ALIAS = "vybe.install.v1";
    // Set while a deletion is not confirmed: the answer of the server may have been lost.
    private static final String LEAVING = "leaving";

    // Called only on the serial network worker. Retain the key in Android Keystore.
    private static String credential() throws Exception {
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
        int code = call("PUT", "/api/me/playback", body).code();
        if (code == 404) {
            if (prefs.getBoolean(LEAVING, false)) {
                forget(app);
                return false;
            }
            // The server creates a profile only when asked to.
            if (call("POST", "/api/me", profile).code() == 204) {
                code = call("PUT", "/api/me/playback", body).code();
            }
        }
        if (code != 204) throw new IOException("Update rejected");
        if (prefs.contains(LEAVING)) prefs.edit().remove(LEAVING).apply();
        return true;
    }

    /** Whether the server confirmed. Until then everything stays on the phone. */
    static boolean delete(Context app) throws Exception {
        Bridge.prefs(app).edit().putBoolean(LEAVING, true).commit();
        int code = call("DELETE", "/api/me", null).code();
        // 404: already gone, only the confirmation was lost.
        if (code != 204 && code != 404) return false;
        forget(app);
        return true;
    }

    // The preferences go last: interrupted before that, the next attempt starts over.
    private static void forget(Context app) throws Exception {
        KeyStore store = KeyStore.getInstance("AndroidKeyStore");
        store.load(null);
        store.deleteEntry(ALIAS);
        Notices.clear(app);
        Bridge.prefs(app).edit().clear().commit();
    }

    record Reply(int code, String body) {}

    static Reply call(String method, String path, JSONObject body) throws Exception {
        URL url = new URL("http://127.0.0.1:4317" + path);
        HttpURLConnection conn = (HttpURLConnection) url.openConnection(Proxy.NO_PROXY);
        try {
            conn.setInstanceFollowRedirects(false);
            conn.setConnectTimeout(2500);
            conn.setReadTimeout(2500);
            conn.setRequestMethod(method);
            conn.setRequestProperty("Authorization", "Bearer " + credential());
            conn.setRequestProperty("Content-Type", "application/json");
            if (!method.equals("DELETE")) {
                conn.setDoOutput(true);
                try (OutputStream out = conn.getOutputStream()) {
                    if (body != null) out.write(body.toString().getBytes(StandardCharsets.UTF_8));
                }
            }
            int code = conn.getResponseCode();
            return new Reply(code, code == 200 ? read(conn.getInputStream()) : "");
        } finally {
            conn.disconnect();
        }
    }

    private static String read(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] part = new byte[8192];
        for (int size; (size = in.read(part)) > 0; ) out.write(part, 0, size);
        return new String(out.toByteArray(), StandardCharsets.UTF_8);
    }
}
