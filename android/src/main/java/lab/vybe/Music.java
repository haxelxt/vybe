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
