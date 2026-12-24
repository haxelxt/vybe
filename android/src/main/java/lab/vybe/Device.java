package lab.vybe;

import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;

import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import javax.crypto.KeyGenerator;
import javax.crypto.Mac;
import org.json.JSONObject;

final class Device {
    private static final String ALIAS = "vybe.install.v1";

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

    static void send(String name, int avatar, boolean sharing, Music.Song song) throws Exception {
        JSONObject body = new JSONObject().put("name", name).put("avatar", avatar)
                .put("adult", true).put("sharing", sharing)
                .put("song", song == null ? JSONObject.NULL : new JSONObject()
                        .put("title", song.title()).put("artist", song.artist()));
        URL url = new URL("http://127.0.0.1:4317/api/me/playback");
        HttpURLConnection conn = (HttpURLConnection) url.openConnection(Proxy.NO_PROXY);
        try {
            conn.setInstanceFollowRedirects(false);
            conn.setConnectTimeout(2500);
            conn.setReadTimeout(2500);
            conn.setRequestMethod("PUT");
            conn.setRequestProperty("Authorization", "Bearer " + credential());
            conn.setRequestProperty("Content-Type","application/json");
            conn.setDoOutput(true);
            try (java.io.OutputStream out = conn.getOutputStream()) {
                out.write(body.toString().getBytes(StandardCharsets.UTF_8));
            }
            if (conn.getResponseCode() != 204) throw new java.io.IOException("Update rejected");
        } finally {
            conn.disconnect();
        }
    }
}
