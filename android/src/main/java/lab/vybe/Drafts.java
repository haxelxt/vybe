package lab.vybe;

import java.util.Collection;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.UUID;

/** What was written to each person and not sent yet. Only in memory, and only touched by the
 *  main thread. Nothing here needs Android. */
final class Drafts {
    /** The last message not confirmed goes with its code: sent again with the same one it
     *  cannot arrive twice. Both are null when there is none. */
    record Draft(String text, String unsent, String code) {}

    private static final Draft NONE = new Draft("", null, null);

    /** Tells whether a screen was saved by this process, whose drafts are newer, or by one that is gone. */
    static final String RUN = UUID.randomUUID().toString();

    private static final Map<String, Draft> drafts = new HashMap<>();
    // Whoever had a conversation. A first note has none yet: its draft must not go with those that ended.
    private static final Set<String> talking = new HashSet<>();

    static Draft of(String person) { return drafts.getOrDefault(person, NONE); }

    static boolean talking(String person) { return talking.contains(person); }

    private static void put(String person, Draft draft) {
        if (draft.text().isEmpty() && draft.unsent() == null) drafts.remove(person);
        else drafts.put(person, draft);
    }

    static void type(String person, String text) {
        Draft old = of(person);
        put(person, new Draft(text, old.unsent(), old.code()));
    }

    /** The code to send this text with: a new one, unless it is the message not confirmed. */
    static String send(String person, String text) {
        Draft old = of(person);
        if (text.equals(old.unsent())) return old.code();
        String code = UUID.randomUUID().toString().replace("-", "");
        put(person, new Draft(old.text(), text, code));
        return code;
    }

    /** The server has this message. Whatever was written or sent after it stays. */
    static void confirm(String person, String text, String code) {
        Draft old = of(person);
        if (!code.equals(old.code())) return;
        put(person, new Draft(Talk.stillSent(old.text(), text) ? "" : old.text(), null, null));
    }

    /** From a screen saved by a process that is gone. */
    static void restore(String person, Draft draft, boolean talked) {
        put(person, draft);
        if (talked) talking.add(person);
    }

    /** Drops what was meant for conversations that ended, and for people just blocked. */
    static void prune(Collection<String> chats, Collection<String> blocked) {
        talking.removeAll(chats);
        drafts.keySet().removeAll(talking);
        drafts.keySet().removeAll(blocked);
        talking.clear();
        talking.addAll(chats);
    }

    static void clear() {
        drafts.clear();
        talking.clear();
    }

    private Drafts() {}
}
