package lab.vybe;

import java.util.Locale;
import java.util.Set;

final class Music {
    enum Source {
        SPOTIFY("com.spotify.music", "Spotify"),
        YOUTUBE_MUSIC("com.google.android.apps.youtube.music", "YouTube Music"),
        APPLE("com.apple.android.music", "Apple Music"),
        AMAZON("com.amazon.mp3", "Amazon Music"),
        TIDAL("com.aspiro.tidal", "TIDAL"),
        DEEZER("deezer.android.app", "Deezer");

        final String pkg;
        final String label;

        Source(String pkg, String label) {
            this.pkg = pkg;
            this.label = label;
        }
    }

    static boolean allowed(String pkg, Set<String> selected) {
        for (Source source : Source.values()) {
            if (source.pkg.equals(pkg)) return selected.contains(pkg);
        }
        return false;
    }

    static String field(String raw) {
        if (raw == null) return "";
        String value = raw.replaceAll("[\\p{Cc}\\p{Z}]+", " ").trim();
        // The cut may fall right after a space, and the server refuses one at the end.
        return value.substring(0, value.offsetByCodePoints(0,
                Math.min(128, value.codePointCount(0, value.length())))).trim();
    }

    // Characters that show nothing or turn the text around: with them a nickname could look
    // empty, or like another one. The server refuses the same, in profile.rs.
    private static final String DECEPTIVE = "[\\u00ad\\u034f\\u061c\\u115f\\u1160\\u17b4\\u17b5"
            + "\\u180b-\\u180f\\u200b\\u200e\\u200f\\u2028-\\u202e\\u2060-\\u206f\\u2800\\u3164\\ufeff"
            + "\\uffa0\\ufff0-\\ufffb\\x{1d173}-\\x{1d17a}\\x{e0000}-\\x{e0fff}]";
    // Needed by some scripts and emoji, but nothing by themselves.
    private static final String JOINERS = "[\\u200c\\u200d\\ufe00-\\ufe0f\\s]";

    /** A nickname as the server accepts it, or empty if nothing of it can be seen. */
    static String name(String raw) {
        String value = field(raw.replaceAll(DECEPTIVE, ""));
        return value.replaceAll(JOINERS, "").isEmpty() ? "" : value;
    }

    record Song(String title, String artist) {}

    static Song song(String title, String artist, String albumArtist, String genre, String mediaId) {
        // Video game soundtracks are music, unlike the other "video" genres.
        String style = field(genre).toLowerCase(Locale.ROOT).replaceAll("video ?games?", "game");
        String kind = (style + " " + field(mediaId)).toLowerCase(Locale.ROOT);
        if (kind.contains("podcast") || kind.contains("episode") || kind.contains("audiobook")
                || kind.contains("video") || kind.contains("spotify:show:")) return null;
        title = field(title);
        artist = field(artist);
        if (artist.isEmpty()) artist = field(albumArtist);
        if (title.isEmpty() || artist.isEmpty() || artist.equalsIgnoreCase("<unknown>")) return null;
        return new Song(title, artist);
    }
}
