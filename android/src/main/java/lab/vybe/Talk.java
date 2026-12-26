package lab.vybe;

import android.app.Activity;
import android.app.AlertDialog;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputFilter;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.widget.Button;
import android.widget.EditText;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.PopupMenu;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.util.Arrays;
import java.util.List;
import java.util.function.IntConsumer;

/** One person: their song, the first note and, once answered, the chat. */
public class Talk extends Activity {
    static final String PERSON = "person";
    // Same order as the labels in report.
    private static final String[] REASONS = {"harassment", "spam", "minor", "other"};

    // The block limit was reached. A report still went through.
    static final int FULL = 507;

    private String id;
    private ScrollView scroll;
    private LinearLayout header, content, compose;
    private TextView hint;
    private Button ignore;
    private EditText input;
    private ImageButton send;
    private List<Object> shown;
    // Stay on screen even if they walk away while a note is being written.
    private Around.Person person;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        id = getIntent().getStringExtra(PERSON);
        // Android may have closed the process meanwhile, and the drafts with it.
        if (state != null && !Drafts.RUN.equals(state.getString("run")) && Device.enrolled(this)) {
            Drafts.restore(id, new Drafts.Draft(state.getString("text", ""), state.getString("unsent"),
                    state.getString("code")), state.getBoolean("talking"));
        }
        LinearLayout root = Look.column(this);
        root.setFitsSystemWindows(true);

        LinearLayout top = Look.page(this, 8, 8, 12, 8);
        LinearLayout bar = Look.row(this);
        bar.addView(icon(R.drawable.back, R.string.back, Look.DARK, this::finish), dp(48), dp(48));
        header = Look.row(this);
        bar.addView(header, new LinearLayout.LayoutParams(0, -2, 1));
        ImageButton more = icon(R.drawable.more, R.string.more, Look.DARK, () -> {});
        more.setOnClickListener(this::menu);
        bar.addView(more, dp(48), dp(48));
        top.addView(bar);
        root.addView(top);

        scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        // The keyboard takes its room from the top, not from what was just being read.
        scroll.addOnLayoutChangeListener((v, l, t, r, b, oldL, oldT, oldR, oldB) -> {
            if (b - t < oldB - oldT) scroll.scrollBy(0, oldB - oldT - (b - t));
        });
        content = Look.page(this, 20, 6, 20, 16);
        scroll.addView(content);
        root.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));

        LinearLayout foot = Look.page(this, 16, 4, 16, 12);
        hint = Look.text(this, "", 15, Look.SOFT, 450);
        hint.setPadding(dp(4), dp(4), dp(4), dp(10));
        foot.addView(hint);
        ignore = Look.button(this, R.string.ignore, false);
        ignore.setOnClickListener(v -> Around.ignore(id, this::leave));
        LinearLayout.LayoutParams gap = new LinearLayout.LayoutParams(-1, -2);
        gap.bottomMargin = dp(10);
        foot.addView(ignore, gap);
        compose = Look.row(this);
        compose.setGravity(Gravity.BOTTOM);
        input = new EditText(this);
        input.setId(R.id.note);
        input.setTextSize(17);
        input.setTextColor(Look.WHITE);
        input.setHintTextColor(Look.SOFT);
        Look.type(input, 17, 500);
        input.setBackground(Look.rounded(this, Look.PANEL, 26));
        input.setPadding(dp(20), dp(14), dp(20), dp(14));
        input.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
        input.setImeOptions(EditorInfo.IME_ACTION_SEND);
        // Single line for the keyboard, several on screen.
        input.setHorizontallyScrolling(false);
        input.setMaxLines(4);
        input.setFilters(new InputFilter[]{new InputFilter.LengthFilter(Around.NOTE_LIMIT)});
        input.setOnEditorActionListener((v, action, event) -> {
            if (action != EditorInfo.IME_ACTION_SEND) return false;
            write();
            return true;
        });
        // The draft is what counts: a text restored by the view may have been sent meanwhile.
        input.setSaveEnabled(false);
        fill();
        input.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence s, int start, int before, int count) {}
            @Override public void afterTextChanged(Editable text) {
                if (Device.enrolled(Talk.this)) Drafts.type(id, text.toString());
            }
        });
        compose.addView(input, new LinearLayout.LayoutParams(0, -2, 1));
        send = icon(R.drawable.send, R.string.send, Look.LIME, this::write);
        LinearLayout.LayoutParams side = new LinearLayout.LayoutParams(dp(52), dp(52));
        side.leftMargin = dp(8);
        compose.addView(send, side);
        foot.addView(compose);
        root.addView(foot);
        setContentView(root);
    }

    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        Drafts.Draft draft = Drafts.of(id);
        state.putString("run", Drafts.RUN);
        state.putString("text", draft.text());
        state.putString("unsent", draft.unsent());
        state.putString("code", draft.code());
        state.putBoolean("talking", Drafts.talking(id));
    }

    // Changes the field only when the draft changed elsewhere: sent, or gone with the conversation.
    private void fill() {
        String text = Drafts.of(id).text();
        if (input.getText().toString().equals(text)) return;
        input.setText(text);
        input.setSelection(input.length());
    }

    @Override protected void onResume() {
        super.onResume();
        Around.watch(this, this::render);
        render();
    }

    @Override protected void onPause() {
        Around.stop();
        super.onPause();
    }

    private int dp(int value) { return Look.dp(this, value); }

    private ImageButton icon(int image, int label, int color, Runnable action) {
        ImageButton view = new ImageButton(this);
        view.setImageResource(image);
        view.setContentDescription(getString(label));
        view.setBackground(Look.pressable(this, color, 26));
        view.setOnClickListener(v -> action.run());
        return view;
    }

    private void render() {
        fill();
        Around.Chat chat = Around.chat(id);
        Around.Person near = Around.person(id);
        if (near != null) person = near;
        if (chat != null) Notices.read(this, chat);
        // Opened from a notification, the conversation may still be on its way.
        boolean loading = Around.state() == Around.State.LOADING;
        boolean excluded = Around.state() == Around.State.EXCLUDED;
        List<Object> next = Arrays.asList(chat, person, near == null, loading, excluded);
        if (next.equals(shown)) return;
        boolean first = shown == null;
        shown = next;

        int avatar = chat != null ? chat.avatar() : person != null ? person.avatar() : 0;
        boolean open = chat != null && chat.open();
        boolean received = chat != null && !open && !chat.last().mine();
        boolean waiting = chat != null && !open && chat.last().mine();
        header.removeAllViews();
        header.addView(Look.avatar(this, avatar, Look.DARK), dp(44), dp(44));
        TextView name = Look.text(this, open ? chat.name() : getString(Look.AVATAR_NAMES[avatar]),
                20, Look.WHITE, 700);
        name.setPadding(dp(8), 0, 0, 0);
        header.addView(name);

        content.removeAllViews();
        if (person != null) song(open);
        if (chat != null) for (Around.Message message : chat.messages()) bubble(message);

        boolean gone = chat == null && near == null;
        compose.setVisibility(waiting || gone ? View.GONE : View.VISIBLE);
        ignore.setVisibility(received ? View.VISIBLE : View.GONE);
        input.setHint(open ? R.string.message : received ? R.string.reply : R.string.note);
        hint.setVisibility(open ? View.GONE : View.VISIBLE);
        hint.setText(excluded ? R.string.excluded_info : gone && loading ? R.string.syncing : gone ? R.string.gone : waiting ? R.string.note_waiting
                : received ? R.string.reply_info : R.string.note_info);
        // No animation on opening: it would undo the scroll of a keyboard that opens by itself.
        if (chat != null) scroll.post(() -> {
            if (first) scroll.scrollTo(0, content.getHeight());
            else scroll.smoothScrollTo(0, content.getHeight());
        });
    }

    private void song(boolean open) {
        LinearLayout words = Look.column(this);
        if (open) {
            LinearLayout row = Look.row(this);
            row.setBackground(Look.rounded(this, Look.PANEL, 22));
            row.setPadding(dp(10), dp(10), dp(16), dp(10));
            row.addView(Look.sleeve(this, person.title(), person.artist(), 14), dp(56), dp(56));
            words.addView(Look.text(this, person.title(), 17, Look.WHITE, 650));
            words.addView(Look.text(this, person.artist(), 15, Look.SOFT, 450));
            LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(0, -2, 1);
            params.leftMargin = dp(12);
            row.addView(words, params);
            content.addView(row, Look.wide(this, 0));
            return;
        }
        content.addView(Look.sleeve(this, person.title(), person.artist(), 34),
                new LinearLayout.LayoutParams(-1, dp(270)));
        words.addView(Look.text(this, person.title(), 34, Look.WHITE, 750));
        words.addView(Look.text(this, person.artist(), 19, Look.SOFT, 500), Look.wide(this, 2));
        words.addView(Look.text(this, getString(Nearby.reason(person.match())), 16,
                person.match() == Around.Match.NONE ? Look.SOFT : Look.LIME, 600), Look.wide(this, 12));
        content.addView(words, Look.wide(this, 20));
    }

    private void bubble(Around.Message message) {
        TextView text = Look.text(this, message.text(), 17,
                message.mine() ? Look.DARK : Look.WHITE, 500);
        text.setBackground(Look.rounded(this, message.mine() ? Look.LIME : Look.PANEL, 22));
        text.setPadding(dp(16), dp(11), dp(16), dp(11));
        text.setMaxWidth(dp(290));
        FrameLayout line = new FrameLayout(this);
        line.addView(text, new FrameLayout.LayoutParams(-2, -2,
                message.mine() ? Gravity.END : Gravity.START));
        content.addView(line, Look.wide(this, 10));
    }

    private void write() {
        String text = clean(input.getText().toString());
        if (text.isEmpty() || !send.isEnabled()) return;
        send.setEnabled(false);
        String code = Drafts.send(id, text);
        Around.write(id, text, code, result -> {
            send.setEnabled(true);
            if (result == 204) {
                Drafts.confirm(id, text, code);
                // This screen may have been closed, and the same person opened again.
                Around.redraw();
            } else {
                explain(result);
            }
        });
    }

    private static String clean(String typed) {
        return typed.replaceAll("[\\p{Cc}\\p{Z}]+", " ").trim();
    }

    /** Whether the field still holds the text just sent, and not something written meanwhile. */
    static boolean stillSent(String typed, String sent) {
        return clean(typed).equals(sent);
    }

    private void menu(View anchor) {
        PopupMenu menu = new PopupMenu(this, anchor);
        menu.getMenu().add(R.string.report).setOnMenuItemClickListener(item -> {
            report(this, id, code -> {
                if (code != FULL) leave(code);
            });
            return true;
        });
        menu.getMenu().add(R.string.block).setOnMenuItemClickListener(item -> {
            confirmBlock();
            return true;
        });
        menu.show();
    }

    /** Asks for the reason, then to confirm. Says it was sent, any other code is up to done. */
    static void report(Activity screen, String person, IntConsumer done) {
        String[] labels = {screen.getString(R.string.report_harassment), screen.getString(R.string.report_spam),
                screen.getString(R.string.report_minor), screen.getString(R.string.report_other)};
        new AlertDialog.Builder(screen).setTitle(R.string.report_title)
                .setItems(labels, (d, which) -> confirmReport(screen, person, REASONS[which], done))
                .setNegativeButton(R.string.cancel, null).show();
    }

    private static void confirmReport(Activity screen, String person, String reason, IntConsumer done) {
        new AlertDialog.Builder(screen).setTitle(R.string.report_confirm).setMessage(R.string.report_info)
                .setNegativeButton(R.string.cancel, null)
                .setPositiveButton(R.string.report, (d, w) -> Around.report(person, reason, code -> {
                    if (code == 204 || code == FULL) Toast.makeText(screen, code == 204 ? R.string.report_sent
                            : R.string.report_full, Toast.LENGTH_LONG).show();
                    done.accept(code);
                })).show();
    }

    private void confirmBlock() {
        new AlertDialog.Builder(this).setTitle(R.string.block_title).setMessage(R.string.block_info)
                .setNegativeButton(R.string.cancel, null)
                .setPositiveButton(R.string.block, (d, w) -> Around.block(id, this::leave)).show();
    }

    private void leave(int code) {
        if (code == 204) finish();
        else explain(code);
    }

    private void explain(int code) {
        Toast.makeText(this, problem(code, Device.excluded()), Toast.LENGTH_LONG).show();
    }

    static int problem(int code, boolean excluded) {
        return code == 403 && excluded ? R.string.excluded : code == 404 ? R.string.gone : code == 409 ? R.string.note_waiting
                : code == FULL ? R.string.block_full : R.string.try_again;
    }
}
