package lab.vybe;

import static org.junit.Assert.*;

import org.junit.Before;
import org.junit.Test;

import java.util.List;

public class DraftsTest {
    private static final String ANNA = "a", LEO = "b";

    @Before public void empty() { Drafts.clear(); }

    private static String send(String person, String text) {
        Drafts.type(person, text);
        return Drafts.send(person, text);
    }

    private static void nothingLeft(String person) {
        assertEquals(new Drafts.Draft("", null, null), Drafts.of(person));
    }

    @Test public void everyPersonHasTheirOwnDraft() {
        Drafts.type(ANNA, "ciao Anna");
        Drafts.type(LEO, "ciao Leo");
        assertEquals("ciao Anna", Drafts.of(ANNA).text());
        assertEquals("ciao Leo", Drafts.of(LEO).text());
        Drafts.type(ANNA, "");
        nothingLeft(ANNA);
        assertEquals("ciao Leo", Drafts.of(LEO).text());
    }

    @Test public void tryingAgainUsesTheSameCodeAndANewTextAnotherOne() {
        String code = send(ANNA, "ciao");
        assertEquals("ciao", Drafts.of(ANNA).text());
        assertEquals(code, Drafts.send(ANNA, "ciao"));
        // Not even emptying the field and writing it again makes it another message.
        Drafts.type(ANNA, "");
        assertEquals(code, send(ANNA, "ciao"));
        assertNotEquals(code, send(LEO, "ciao"));
        assertNotEquals(code, send(ANNA, "ciao a te"));
    }

    @Test public void aConfirmationDropsTheDraft() {
        String code = send(ANNA, "ciao");
        Drafts.type(ANNA, "ciao ");
        Drafts.type(LEO, "ciao");
        Drafts.confirm(ANNA, "ciao", code);
        nothingLeft(ANNA);
        assertEquals("ciao", Drafts.of(LEO).text());
        // The same text, later, is another message.
        assertNotEquals(code, send(ANNA, "ciao"));
    }

    @Test public void aConfirmationLeavesANewerText() {
        String code = send(ANNA, "ciao");
        Drafts.type(ANNA, "ciao, come va?");
        Drafts.confirm(ANNA, "ciao", code);
        assertEquals(new Drafts.Draft("ciao, come va?", null, null), Drafts.of(ANNA));
    }

    @Test public void aLateConfirmationLeavesTheMessageSentAfter() {
        String first = send(ANNA, "ciao");
        String second = send(ANNA, "come va?");
        Drafts.confirm(ANNA, "ciao", first);
        assertEquals(new Drafts.Draft("come va?", "come va?", second), Drafts.of(ANNA));
        Drafts.confirm(ANNA, "come va?", second);
        nothingLeft(ANNA);
    }

    @Test public void sentTwiceWithTheSameCodeTheSecondConfirmationChangesNothing() {
        String code = send(ANNA, "ciao");
        assertEquals(code, Drafts.send(ANNA, "ciao"));
        Drafts.confirm(ANNA, "ciao", code);
        Drafts.type(ANNA, "ciao");
        Drafts.confirm(ANNA, "ciao", code);
        assertEquals("ciao", Drafts.of(ANNA).text());
    }

    @Test public void aDraftGoesWithItsConversation() {
        Drafts.prune(List.of(ANNA, LEO), List.of());
        send(ANNA, "ciao");
        Drafts.type(LEO, "ciao");
        Drafts.prune(List.of(LEO), List.of());
        nothingLeft(ANNA);
        assertEquals("ciao", Drafts.of(LEO).text());
    }

    @Test public void theDraftOfAFirstNoteStaysUntilTheyAreBlocked() {
        Drafts.type(ANNA, "ciao");
        Drafts.prune(List.of(LEO), List.of());
        assertEquals("ciao", Drafts.of(ANNA).text());
        Drafts.prune(List.of(LEO), List.of(ANNA));
        nothingLeft(ANNA);
    }

    @Test public void aRestoredDraftKeepsItsCodeAndStillGoesWithItsConversation() {
        Drafts.restore(ANNA, new Drafts.Draft("ciao", "ciao", "code"), true);
        assertEquals("code", Drafts.send(ANNA, "ciao"));
        Drafts.prune(List.of(), List.of());
        nothingLeft(ANNA);
    }

    @Test public void nothingSurvivesTheProfile() {
        String code = send(ANNA, "ciao");
        Drafts.type(LEO, "ciao");
        Drafts.clear();
        Drafts.confirm(ANNA, "ciao", code);
        nothingLeft(ANNA);
        nothingLeft(LEO);
    }
}
