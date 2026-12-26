package lab.vybe;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.provider.Settings;
import android.text.TextUtils;
import android.transition.ChangeBounds;
import android.transition.Fade;
import android.transition.TransitionManager;
import android.transition.TransitionSet;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.HorizontalScrollView;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Home: who is listening nearby, closest taste first. */
public class Nearby extends Activity {
    private enum Panel { EXCLUDED, LOADING, FAILED, ACCESS, PAUSED, PERMISSION, LOCATION, SEARCHING, LIMITED, ALONE, NONE }
    // What a card shows. Equal content keeps its view, so cards glide to a new rank.
    private record Card(String kind, Object content) {}
    private record Entry(Around.Person person, boolean sent) {}

    private SharedPreferences prefs;
    private LinearLayout list, mine;
    private TextView summary;
    private ImageView profile;
    private Map<Card, View> cards = new HashMap<>();
    private List<Card> shown;
    private Object playing;
    private boolean asked;
    private static final int LOCATION = 1, NOTICES = 2;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = Bridge.prefs(this);
        if (!prefs.getBoolean("adult", false)) {
            startActivity(new Intent(this, Setup.class));
            finish();
            return;
        }
        LinearLayout root = Look.column(this);
        root.setFitsSystemWindows(true);
        ScrollView scroll = new ScrollView(this);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout page = Look.page(this, 20, 18, 20, 28);

        LinearLayout bar = Look.row(this);
        ImageView logo = new ImageView(this);
        logo.setImageResource(R.drawable.brand);
        logo.setContentDescription(getString(R.string.app_name));
        logo.setScaleType(ImageView.ScaleType.FIT_START);
        bar.addView(logo, new LinearLayout.LayoutParams(0, dp(28), 1));
        profile = new ImageView(this);
        profile.setContentDescription(getString(R.string.profile));
        profile.setPadding(dp(4), dp(4), dp(4), dp(4));
        profile.setBackground(Look.pressable(this, Look.PANEL, 24));
        profile.setOnClickListener(v -> startActivity(new Intent(this, Setup.class)));
        bar.addView(profile, dp(48), dp(48));
        page.addView(bar);

        TextView heading = Look.text(this, getString(R.string.nearby), 40, Look.WHITE, 750);
        if (Build.VERSION.SDK_INT >= 28) heading.setAccessibilityHeading(true);
        page.addView(heading, Look.wide(this, 22));
        summary = Look.text(this, "", 16, Look.SOFT, 450);
        page.addView(summary, Look.wide(this, 2));
        list = Look.column(this);
        page.addView(list, Look.wide(this, 6));
        scroll.addView(page);
        root.addView(scroll, new LinearLayout.LayoutParams(-1, 0, 1));

        mine = Look.row(this);
        mine.setPadding(dp(12), dp(10), dp(18), dp(10));
        mine.setBackground(Look.rounded(this, Look.PANEL, 24));
        LinearLayout bottom = Look.page(this, 12, 6, 12, 10);
        bottom.addView(mine);
        root.addView(bottom);
        setContentView(root);
    }

    @Override protected void onResume() {
        super.onResume();
        if (isFinishing()) return;
        // Deleted while this page was in the background.
        if (!prefs.getBoolean("adult", false)) {
            startActivity(new Intent(this, Setup.class));
            finish();
            return;
        }
        profile.setImageResource(Look.AVATARS[prefs.getInt("avatar", 0)]);
        Bridge.observe(this::render);
        Around.watch(this, this::render);
        render();
    }

    @Override protected void onPause() {
        if (list != null && Around.watched()) {
            Bridge.observe(null);
            Around.stop();
        }
        super.onPause();
    }

    @Override public void onRequestPermissionsResult(int code, String[] names, int[] results) {
        if (code == NOTICES) {
            // An empty result is an interrupted dialog, not an answer.
            if (results.length > 0) prefs.edit().putBoolean("notices", true).apply();
            render();
            return;
        }
        // Android stops showing the dialog after repeated refusals: settings are the way out.
        asked = !Around.mayLocate(this)
                && !shouldShowRequestPermissionRationale(Manifest.permission.ACCESS_FINE_LOCATION);
        render();
    }

    private int dp(int value) { return Look.dp(this, value); }

    private Panel panel() {
        if (Around.state() == Around.State.EXCLUDED) return Panel.EXCLUDED;
        if (!prefs.getBoolean("enabled", false)) return Panel.PAUSED;
        if (!Around.mayLocate(this)) return Panel.PERMISSION;
        if (!Around.locationOn(this)) return Panel.LOCATION;
        if (Around.state() == Around.State.LOADING) return Panel.LOADING;
        if (Around.state() == Around.State.FAILED) return Panel.FAILED;
        if (!Bridge.hasAccess()) return Panel.ACCESS;
        if (Around.limited()) return Panel.LIMITED;
        if (!Around.visible()) return Panel.SEARCHING;
        return Around.people().isEmpty() ? Panel.ALONE : Panel.NONE;
    }

    private void render() {
        drawMine();
        Notices.shown(this, Around.chats());
        Panel panel = panel();
        List<Around.Person> people = panel == Panel.NONE ? Around.people() : List.of();
        summary.setText(people.isEmpty() ? getString(R.string.range)
                : getResources().getQuantityString(R.plurals.listeners, people.size(), people.size()));

        List<Card> next = new ArrayList<>();
        List<Around.Chat> open = new ArrayList<>();
        List<Boolean> unread = new ArrayList<>();
        for (Around.Chat chat : Around.chats()) {
            if (chat.open()) {
                open.add(chat);
                unread.add(chat.unread());
            } else if (!chat.last().mine()) {
                next.add(new Card("note", chat));
            }
        }
        if (!open.isEmpty()) next.add(0, new Card("chats", List.of(open, unread)));
        // Asked once, after the location. Later it can be changed in Android settings.
        if (panel.compareTo(Panel.SEARCHING) >= 0 && Notices.needPermission(this)
                && !prefs.getBoolean("notices", false)) next.add(new Card("notices", true));
        if (panel != Panel.NONE) next.add(new Card("panel", panel == Panel.PERMISSION && asked
                ? List.of(panel, true) : List.of(panel)));
        for (int i = 0; i < people.size(); i++) {
            Around.Person person = people.get(i);
            Around.Chat chat = Around.chat(person.id());
            Entry entry = new Entry(person, chat != null && !chat.open() && chat.last().mine());
            boolean lead = i == 0 && person.match().compareTo(Around.Match.ARTIST) >= 0;
            next.add(new Card(lead ? "lead" : "person", entry));
        }
        if (next.equals(shown)) return;
        if (shown != null) {
            TransitionManager.beginDelayedTransition(list, new TransitionSet()
                    .addTransition(new Fade()).addTransition(new ChangeBounds()).setDuration(320));
        }
        shown = next;
        Map<Card, View> kept = new HashMap<>();
        list.removeAllViews();
        for (Card card : next) {
            View view = cards.get(card);
            if (view == null) view = build(card);
            kept.put(card, view);
            list.addView(view, Look.wide(this, card.kind().equals("person") ? 4 : 16));
        }
        cards = kept;
    }

    @SuppressWarnings("unchecked")
    private View build(Card card) {
        return switch (card.kind()) {
            case "chats" -> chats((List<Around.Chat>) ((List<?>) card.content()).get(0),
                    (List<Boolean>) ((List<?>) card.content()).get(1));
            case "notices" -> panel(R.string.notices, R.string.notices_info,
                    R.string.notices_allow, this::askNotices);
            case "note" -> note((Around.Chat) card.content());
            case "lead" -> lead((Entry) card.content());
            case "person" -> person((Entry) card.content());
            default -> explain((Panel) ((List<?>) card.content()).get(0));
        };
    }

    private void talk(String person) {
        startActivity(new Intent(this, Talk.class).putExtra(Talk.PERSON, person));
    }

    private View chats(List<Around.Chat> chats, List<Boolean> unread) {
        LinearLayout row = Look.row(this);
        for (int i = 0; i < chats.size(); i++) {
            Around.Chat chat = chats.get(i);
            LinearLayout item = Look.column(this);
            item.setGravity(Gravity.CENTER_HORIZONTAL);
            FrameLayout face = new FrameLayout(this);
            face.addView(Look.avatar(this, chat.avatar(), unread.get(i) ? Look.LIME : Look.PANEL));
            item.addView(face, dp(60), dp(60));
            TextView name = Look.text(this, chat.name(), 14,
                    unread.get(i) ? Look.LIME : Look.WHITE, unread.get(i) ? 700 : 500);
            name.setSingleLine(true);
            name.setEllipsize(TextUtils.TruncateAt.END);
            name.setGravity(Gravity.CENTER);
            item.addView(name, Look.wide(this, 5));
            item.setContentDescription(getString(
                    unread.get(i) ? R.string.chat_unread : R.string.chat_with, chat.name()));
            item.setOnClickListener(v -> talk(chat.id()));
            row.addView(item, dp(76), ViewGroup.LayoutParams.WRAP_CONTENT);
        }
        HorizontalScrollView scroll = new HorizontalScrollView(this);
        scroll.setHorizontalScrollBarEnabled(false);
        scroll.addView(row);
        return scroll;
    }

    private View note(Around.Chat chat) {
        LinearLayout view = Look.row(this);
        view.setBackground(Look.pressable(this, Look.LIME, 26));
        view.setPadding(dp(14), dp(16), dp(20), dp(16));
        view.addView(Look.avatar(this, chat.avatar(), Look.DARK), dp(56), dp(56));
        LinearLayout words = Look.column(this);
        words.addView(Look.text(this, getString(R.string.note_received), 14, Look.DARK, 550));
        TextView text = Look.text(this, chat.last().text(), 19, Look.DARK, 700);
        text.setMaxLines(3);
        text.setEllipsize(TextUtils.TruncateAt.END);
        words.addView(text, Look.wide(this, 2));
        beside(view, words);
        view.setOnClickListener(v -> talk(chat.id()));
        return view;
    }

    private void beside(LinearLayout row, View words) {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(0, -2, 1);
        params.leftMargin = dp(14);
        row.addView(words, params);
    }

    // The best match takes the stage with its full sleeve.
    private View lead(Entry entry) {
        Around.Person person = entry.person();
        LinearLayout view = Look.column(this);
        view.setBackground(Look.pressable(this, Look.PANEL, 30));
        FrameLayout stage = new FrameLayout(this);
        FrameLayout.LayoutParams art = new FrameLayout.LayoutParams(-1, dp(210));
        art.bottomMargin = dp(34);
        stage.addView(Look.sleeve(this, person.title(), person.artist(), 30), art);
        FrameLayout.LayoutParams face = new FrameLayout.LayoutParams(dp(84), dp(84),
                Gravity.BOTTOM | Gravity.START);
        face.leftMargin = dp(16);
        stage.addView(Look.avatar(this, person.avatar(), Look.PANEL), face);
        view.addView(stage);
        LinearLayout words = Look.column(this);
        words.setPadding(dp(20), dp(8), dp(20), dp(20));
        words.addView(Look.text(this, person.title(), 28, Look.WHITE, 750));
        words.addView(Look.text(this, person.artist(), 17, Look.SOFT, 500), Look.wide(this, 2));
        words.addView(reason(entry), Look.wide(this, 12));
        view.addView(words);
        view.setOnClickListener(v -> talk(person.id()));
        return view;
    }

    private View person(Entry entry) {
        Around.Person person = entry.person();
        LinearLayout view = Look.row(this);
        view.setBackground(Look.pressable(this, Look.DARK, 22));
        view.setPadding(0, dp(9), dp(4), dp(9));
        view.addView(Look.listener(this, person.title(), person.artist(), person.avatar(), Look.DARK));
        LinearLayout words = Look.column(this);
        TextView title = Look.text(this, person.title(), 19, Look.WHITE, 650);
        title.setMaxLines(2);
        title.setEllipsize(TextUtils.TruncateAt.END);
        words.addView(title);
        TextView artist = Look.text(this, person.artist(), 15, Look.SOFT, 450);
        artist.setSingleLine(true);
        artist.setEllipsize(TextUtils.TruncateAt.END);
        words.addView(artist, Look.wide(this, 1));
        if (entry.sent() || person.match() != Around.Match.NONE) {
            words.addView(reason(entry), Look.wide(this, 4));
        }
        beside(view, words);
        view.setOnClickListener(v -> talk(person.id()));
        return view;
    }

    private TextView reason(Entry entry) {
        return entry.sent() ? Look.text(this, getString(R.string.note_sent), 15, Look.WHITE, 600)
                : Look.text(this, getString(reason(entry.person().match())), 15, Look.LIME, 600);
    }

    static int reason(Around.Match match) {
        return switch (match) {
            case SONG -> R.string.match_song;
            case ARTIST -> R.string.match_artist;
            case RECENT -> R.string.match_recent;
            case NONE -> R.string.match_none;
        };
    }

    private View explain(Panel panel) {
        return switch (panel) {
            case PAUSED -> panel(R.string.paused, R.string.paused_info, R.string.resume, this::resume);
            case PERMISSION -> panel(R.string.location, R.string.location_info,
                    asked ? R.string.settings : R.string.location_allow, this::askLocation);
            case LOCATION -> panel(R.string.location_off, R.string.location_off_info, R.string.settings,
                    () -> startActivity(new Intent(Settings.ACTION_LOCATION_SOURCE_SETTINGS)));
            case ACCESS -> panel(R.string.access, R.string.permission, R.string.profile,
                    () -> startActivity(new Intent(this, Setup.class)));
            case EXCLUDED -> panel(R.string.excluded, R.string.excluded_info, R.string.profile,
                    () -> startActivity(new Intent(this, Setup.class)));
            case FAILED -> panel(R.string.offline, R.string.failed, 0, null);
            case SEARCHING -> panel(R.string.searching, R.string.searching_info, 0, null);
            case LIMITED -> panel(R.string.limited, R.string.limited_info, 0, null);
            case ALONE -> panel(R.string.alone, R.string.alone_info, 0, null);
            default -> panel(R.string.syncing, 0, 0, null);
        };
    }

    private View panel(int title, int body, int action, Runnable run) {
        LinearLayout view = Look.column(this);
        view.setBackground(Look.rounded(this, Look.PANEL, 30));
        view.setPadding(dp(22), dp(24), dp(22), dp(24));
        view.addView(Look.text(this, getString(title), 24, Look.WHITE, 700));
        if (body != 0) {
            TextView text = Look.text(this, getString(body), 16, Look.SOFT, 450);
            text.setLineSpacing(dp(3), 1);
            view.addView(text, Look.wide(this, 8));
        }
        if (action != 0) {
            Button button = Look.button(this, action, true);
            button.setOnClickListener(v -> run.run());
            view.addView(button, Look.wide(this, 20));
        }
        return view;
    }

    private void resume() {
        if (prefs.getStringSet("sources", Collections.emptySet()).isEmpty()) {
            startActivity(new Intent(this, Setup.class));
            return;
        }
        prefs.edit().putBoolean("enabled", true).apply();
        Bridge.configure(this);
        Around.refresh();
        render();
    }

    private void askLocation() {
        if (asked) {
            startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.fromParts("package", getPackageName(), null)));
        } else {
            requestPermissions(new String[]{Manifest.permission.ACCESS_FINE_LOCATION,
                    Manifest.permission.ACCESS_COARSE_LOCATION}, LOCATION);
        }
    }

    private void askNotices() {
        if (Build.VERSION.SDK_INT >= 33) {
            requestPermissions(new String[]{Manifest.permission.POST_NOTIFICATIONS}, NOTICES);
        }
    }

    // Always in sight: it is what the ranking compares against.
    private void drawMine() {
        Music.Song song = Bridge.current();
        // Playing a song would not help while paused or excluded.
        int silent = Device.excluded() ? R.string.excluded
                : !prefs.getBoolean("enabled", false) ? R.string.paused : R.string.silent;
        Object now = song == null ? silent : song;
        if (now.equals(playing)) return;
        playing = now;
        mine.removeAllViews();
        if (song == null) {
            TextView text = Look.text(this, getString(silent), 15, Look.SOFT, 500);
            text.setPadding(dp(8), dp(8), 0, dp(8));
            mine.addView(text);
            return;
        }
        mine.addView(Look.sleeve(this, song.title(), song.artist(), 12), dp(46), dp(46));
        LinearLayout words = Look.column(this);
        TextView title = Look.text(this, song.title(), 16, Look.WHITE, 650);
        TextView artist = Look.text(this, getString(R.string.you, song.artist()), 14, Look.SOFT, 450);
        for (TextView line : new TextView[]{title, artist}) {
            line.setSingleLine(true);
            line.setEllipsize(TextUtils.TruncateAt.END);
            words.addView(line);
        }
        beside(mine, words);
    }
}
