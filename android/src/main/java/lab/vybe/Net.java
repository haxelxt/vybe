package lab.vybe;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Requests, and how they wait for each other. Nothing here needs Android. */
final class Net {
    /** One request at a time in each, in order. None of them waits for the others. */
    static final ExecutorService PROFILE = Executors.newSingleThreadExecutor();
    static final ExecutorService POLLING = Executors.newSingleThreadExecutor();
    /** Notes, messages and whatever else somebody does to a person. */
    static final ExecutorService MESSAGES = Executors.newSingleThreadExecutor();

    static final int TIMEOUT = 2500;

    record Reply(int code, String body) {
        /** By whoever runs the server. Trying again does not help. */
        boolean excluded() { return code == 403 && body.equals("EXCLUDED"); }
    }

    static Reply call(String server, String credential, String method, String path, String body)
            throws IOException {
        HttpURLConnection conn = (HttpURLConnection) new URL(server + path).openConnection(Proxy.NO_PROXY);
        try {
            conn.setInstanceFollowRedirects(false);
            conn.setConnectTimeout(TIMEOUT);
            conn.setReadTimeout(TIMEOUT);
            conn.setRequestMethod(method);
            conn.setRequestProperty("Authorization", "Bearer " + credential);
            conn.setRequestProperty("Content-Type", "application/json");
            // This app keeps its lists when they arrive as null. Older servers ignore it.
            conn.setRequestProperty("Vybe-Partial", "1");
            if (!method.equals("DELETE")) {
                conn.setDoOutput(true);
                try (OutputStream out = conn.getOutputStream()) {
                    if (body != null) out.write(body.getBytes(StandardCharsets.UTF_8));
                }
            }
            int code = conn.getResponseCode();
            return new Reply(code, code == 200 ? read(conn.getInputStream())
                    : code == 403 ? read(conn.getErrorStream()) : "");
        } finally {
            conn.disconnect();
        }
    }

    private static String read(InputStream in) throws IOException {
        if (in == null) return "";
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] part = new byte[8192];
        for (int size; (size = in.read(part)) > 0; ) out.write(part, 0, size);
        return new String(out.toByteArray(), StandardCharsets.UTF_8);
    }

    /**
     * How long to wait after this many failures in a row: twice as much every time, up to
     * the longest. The random part, from 0 to 1, keeps the phones from coming back all together.
     */
    static int pause(int base, int longest, int failures, double random) {
        if (failures == 0) return base;
        long pause = Math.min((long) base << Math.min(failures - 1, 20), longest);
        return (int) (pause + pause * random / 5);
    }

    /** The items in the new order: those just arrived, otherwise those already here. */
    static <T> List<T> merge(List<String> order, Map<String, T> known, Map<String, T> changed)
            throws IOException {
        List<T> all = new ArrayList<>();
        for (String id : order) {
            T item = changed.containsKey(id) ? changed.get(id) : known.get(id);
            if (item == null) throw new IOException("Missing item");
            all.add(item);
        }
        return all;
    }

    private Net() {}
}
