package lab.vybe;

import org.junit.Test;
import static org.junit.Assert.*;

public class TalkTest {
    // Nobody sends a message, a block or a report again on its own.
    @Test public void aFailedActionNeverPromisesToRetryByItself() {
        assertEquals(R.string.try_again, Talk.problem(0, false));
        assertEquals(R.string.try_again, Talk.problem(500, false));
        assertEquals(R.string.try_again, Talk.problem(503, false));
        assertEquals(R.string.excluded, Talk.problem(403, true));
        assertEquals(R.string.gone, Talk.problem(404, false));
        assertEquals(R.string.note_waiting, Talk.problem(409, false));
        assertEquals(R.string.block_full, Talk.problem(507, false));
    }

    @Test public void aConfirmationClearsOnlyTheTextThatWasSent() {
        assertTrue(Talk.stillSent("ciao a te", "ciao a te"));
        // The text is sent without the extra spaces, which stay in the field.
        assertTrue(Talk.stillSent(" ciao  a te\n", "ciao a te"));
        assertFalse(Talk.stillSent("ciao a te, come va?", "ciao a te"));
        assertFalse(Talk.stillSent("altro", "ciao a te"));
        assertFalse(Talk.stillSent("", "ciao a te"));
    }
}
