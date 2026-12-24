package lab.vybe;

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
        if (call("PUT", "/api/me/playback", body).code() != 204) {
            throw new IOException("Update rejected");
        }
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
            conn.setDoOutput(true);
            try (OutputStream out = conn.getOutputStream()) {
                if (body != null) out.write(body.toString().getBytes(StandardCharsets.UTF_8));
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
