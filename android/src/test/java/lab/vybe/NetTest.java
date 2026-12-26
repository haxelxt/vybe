package lab.vybe;

import static org.junit.Assert.*;

import org.junit.Test;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.InetAddress;
import java.net.ServerSocket;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CopyOnWriteArrayList;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Future;
import java.util.concurrent.TimeUnit;

public class NetTest {
    private interface Answer { String to(String request) throws Exception; }

    /** A server that takes every connection on its own thread. A null answer never comes. */
    private static final class Server implements AutoCloseable {
        final List<String> arrived = new CopyOnWriteArrayList<>();
        final ServerSocket socket = new ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"));
        final String url = "http://127.0.0.1:" + socket.getLocalPort();

        Server(Answer answer) throws IOException {
            Thread listening = new Thread(() -> {
                while (true) {
                    try {
                        Socket next = socket.accept();
                        Thread worker = new Thread(() -> serve(next, answer));
                        worker.setDaemon(true);
                        worker.start();
                    } catch (IOException closed) {
                        return;
                    }
                }
            });
            listening.setDaemon(true);
            listening.start();
        }

        private void serve(Socket client, Answer answer) {
            try {
                String request = read(client.getInputStream());
                arrived.add(request);
                String reply = answer.to(request);
                if (reply == null) return;
                client.getOutputStream().write(reply.getBytes(StandardCharsets.UTF_8));
                client.close();
            } catch (Exception gone) {
                // The phone gave up.
            }
        }

        private static String read(InputStream in) throws IOException {
            ByteArrayOutputStream out = new ByteArrayOutputStream();
            int end = -1, length = 0;
            while (end < 0 || out.size() < end + length) {
                int next = in.read();
                if (next < 0) break;
                out.write(next);
                String text = out.toString();
                if (end < 0 && text.endsWith("\r\n\r\n")) {
                    end = out.size();
                    for (String line : text.split("\r\n")) {
                        if (line.toLowerCase().startsWith("content-length:")) {
                            length = Integer.parseInt(line.substring(15).trim());
                        }
                    }
                }
            }
            return out.toString();
        }

        @Override public void close() throws IOException { socket.close(); }
    }

    private static String reply(String status, String body) {
        return "HTTP/1.1 " + status + "\r\nConnection: close\r\nContent-Length: " + body.length()
                + "\r\n\r\n" + body;
    }

    @Test public void messagesDoNotWaitForPollingAndKeepTheirOrder() throws Exception {
        CountDownLatch polling = new CountDownLatch(1), release = new CountDownLatch(1);
        try (Server server = new Server(request -> {
            if (request.startsWith("POST /nearby")) {
                polling.countDown();
                release.await();
                return reply("200 OK", "{}");
            }
            // The first ones are the slowest: only waiting for each other keeps them in order.
            int number = Integer.parseInt(request.substring(request.length() - 1));
            Thread.sleep(100 - number * 20);
            return reply("204 No Content", "");
        })) {
            Future<Net.Reply> poll = Net.POLLING.submit(
                    () -> Net.call(server.url, "k", "POST", "/nearby", "{}"));
            assertTrue(polling.await(2, TimeUnit.SECONDS));
            List<Future<Net.Reply>> sent = new ArrayList<>();
            for (int n = 0; n < 5; n++) {
                String text = "message " + n;
                sent.add(Net.MESSAGES.submit(() -> Net.call(server.url, "k", "POST", "/note", text)));
            }
            for (Future<Net.Reply> one : sent) assertEquals(204, one.get(2, TimeUnit.SECONDS).code());
            assertFalse(poll.isDone());
            release.countDown();
            assertEquals("{}", poll.get(2, TimeUnit.SECONDS).body());
            assertEquals(6, server.arrived.size());
            for (int n = 0; n < 5; n++) {
                assertTrue(server.arrived.get(n + 1).endsWith("message " + n));
            }
        }
    }

    @Test public void aSilentServerIsGivenUp() throws Exception {
        try (Server server = new Server(request -> null)) {
            long start = System.nanoTime();
            assertThrows(SocketTimeoutException.class,
                    () -> Net.call(server.url, "k", "POST", "/note", "{}"));
            long waited = TimeUnit.NANOSECONDS.toMillis(System.nanoTime() - start);
            assertTrue("" + waited, waited >= 2000 && waited < 6000);
        }
    }

    @Test public void onlyTheServerExcludes() throws Exception {
        for (String body : new String[]{"EXCLUDED", "INVALID_HOST", ""}) {
            try (Server server = new Server(request -> reply("403 Forbidden", body))) {
                Net.Reply reply = Net.call(server.url, "k", "PUT", "/playback", "{}");
                assertEquals(403, reply.code());
                assertEquals(body.equals("EXCLUDED"), reply.excluded());
            }
        }
    }

    @Test public void everyRequestSaysThatListsMayBeNull() throws Exception {
        try (Server server = new Server(request -> reply("200 OK", "{}"))) {
            Net.call(server.url, "k", "POST", "/nearby", "{}");
            assertTrue(server.arrived.get(0).toLowerCase().contains("\r\nvybe-partial: 1\r\n"));
        }
    }

    @Test public void pausesGrowUpToTheLongest() {
        int[] expected = {3000, 3000, 6000, 12000, 24000, 48000, 60000, 60000};
        for (int n = 0; n < expected.length; n++) {
            assertEquals(expected[n], Net.pause(3000, 60000, n, 0));
        }
        assertEquals(60000, Net.pause(3000, 60000, Integer.MAX_VALUE, 0));
        assertEquals(72000, Net.pause(3000, 60000, 50, 1));
        // All is well: no reason to change the rhythm.
        assertEquals(3000, Net.pause(3000, 60000, 0, 1));
    }

    @Test public void onlyChangesTravel() throws Exception {
        Map<String, String> known = Map.of("a", "A", "b", "B", "c", "C");
        assertEquals(List.of("D", "B2", "A"),
                Net.merge(List.of("d", "b", "a"), known, Map.of("b", "B2", "d", "D")));
        assertEquals(List.of(), Net.merge(List.of(), known, Map.of()));
        // Better to ask for everything again than to lose one.
        assertThrows(IOException.class, () -> Net.merge(List.of("x"), known, Map.of()));
    }
}
