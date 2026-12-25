package lab.vybe;

import org.junit.Test;
import java.util.Set;
import static org.junit.Assert.*;

public class MusicTest {
    @Test public void onlyExplicitlyChosenMusicPackages() {
        Set<String> selected = Set.of("com.spotify.music", "com.google.android.apps.youtube.music",
                "com.google.android.youtube", "com.example.podcasts");
        assertTrue(Music.allowed("com.spotify.music", selected));
        assertTrue(Music.allowed("com.google.android.apps.youtube.music", selected));
        assertFalse(Music.allowed("com.google.android.youtube", selected));
        assertFalse(Music.allowed("com.example.podcasts", selected));
        assertFalse(Music.allowed("com.apple.android.music", selected));
        assertFalse(Music.allowed("com.spotify.music", Set.of()));
    }

    @Test public void skipIdentifiableNonMusic() {
        assertNull(Music.song("News", "Host", null, "PODCAST", null));
        assertNull(Music.song("Doc", "Host", null, null, "spotify:episode:123"));
        assertNull(Music.song("Clip", "Band", null, "Music Video", null));
        assertNull(Music.song("Book", "Author", null, "Audiobook", null));
    }

    @Test public void keepVideoGameMusic() {
        assertNotNull(Music.song("Theme", "Composer", null, "Video Game Music", null));
        assertNotNull(Music.song("Theme", "Composer", null, "Videogame", null));
        assertNull(Music.song("Clip", "Band", null, "Video", null));
    }

    @Test public void rejectIncompleteMetadata() {
        assertNull(Music.song(null, "Band", null, null, null));
        assertNull(Music.song("Song", " ", null, null, null));
        assertNull(Music.song("Song", "<unknown>", null, null, null));
    }

    @Test public void cleanMetadataAndFallbackToAlbumArtist() {
        assertEquals(new Music.Song("Midnight City", "M83"),
                Music.song("  Midnight\nCity ", null, " M83", null, "spotify:track:abc"));
    }

    @Test public void preserveUnicodeAtLimit() {
        String value = "x".repeat(127) + "\ud83c\udfb5";
        assertEquals(value, Music.field(value + "y"));
    }

    // The server refuses a title that ends with a space, however many times it is sent.
    @Test public void noSpaceLeftWhereALongTitleIsCut() {
        String value = "x".repeat(127);
        assertEquals(value, Music.field(value + " (Remastered)"));
        assertEquals(new Music.Song(value, value),
                Music.song(value + " (Remastered)", value + " & Friends", null, null, null));
    }
}
