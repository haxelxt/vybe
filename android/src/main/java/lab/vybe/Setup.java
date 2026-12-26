package lab.vybe;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Intent;
import android.content.SharedPreferences;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.provider.Settings;
import android.text.InputFilter;
import android.view.Gravity;
import android.view.View;
import android.widget.*;

import java.util.Collections;
import java.util.HashSet;
import java.util.Set;

public class Setup extends Activity {
    private static final int LIME = Look.LIME, DARK = Look.DARK, PANEL = Look.PANEL;
    private static final int WHITE = Look.WHITE, SOFT = Look.SOFT;

    private SharedPreferences prefs;
    private LinearLayout layout;
    private CheckBox adult;
    private EditText name;
    private TextView access, status, track;
    private Button toggle;
    private Set<String> selected;
    private int avatar;
    private boolean editing, enrolled;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        prefs = Bridge.prefs(this);
        selected = new HashSet<>(prefs.getStringSet("sources", Collections.emptySet()));
        avatar = state == null ? prefs.getInt("avatar", 0) : state.getInt("avatar");
        if (state != null) {
            selected.clear();
            Collections.addAll(selected, state.getStringArray("sources"));
            editing = state.getBoolean("editing");
        }
        draw();
        if (state != null && name != null) {
            name.setText(state.getString("name"));
            adult.setChecked(state.getBoolean("adult"));
        }
    }

    @Override protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putInt("avatar", avatar);
        state.putBoolean("editing", editing);
        state.putStringArray("sources", selected.toArray(new String[0]));
        if (name != null) {
            state.putString("name", name.getText().toString());
            state.putBoolean("adult", adult.isChecked());
        }
    }

    @Override protected void onResume() {
        super.onResume();
        // Deleted while this page was in the background.
        if (enrolled && !Device.enrolled(this)) {
            startActivity(new Intent(this, Setup.class));
            finish();
            return;
        }
        Bridge.watch(this, this::refresh);
        refresh();
    }

    @Override protected void onPause() {
        Bridge.observe(null);
        super.onPause();
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private GradientDrawable rounded(int color) {
        GradientDrawable shape = new GradientDrawable();
        shape.setColor(color);
        shape.setCornerRadius(dp(22));
        return shape;
    }

    private void add(View view, int gap) {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, -2);
        params.topMargin = dp(gap);
        layout.addView(view, params);
    }

    private TextView text(int label, int size, int color, int gap) {
        TextView view = new TextView(this);
        if (label != 0) view.setText(label);
        view.setTextSize(size);
        view.setTextColor(color);
        view.setLineSpacing(dp(2), 1f);
        if (size >= 19) view.setTypeface(Typeface.DEFAULT_BOLD);
        add(view, gap);
        return view;
    }

    private Button button(int label, boolean primary) {
        Button view = new Button(this);
        view.setText(label);
        view.setAllCaps(false);
        view.setTextSize(16);
        view.setTextColor(primary ? DARK : LIME);
        view.setBackground(rounded(primary ? LIME : PANEL));
        view.setMinHeight(dp(52));
        add(view, 14);
        return view;
    }

    private void draw() {
        ScrollView scroll = new ScrollView(this);
        scroll.setFitsSystemWindows(true);
        layout = Look.page(this, 22, 28, 22, 36);
        layout.setFocusableInTouchMode(true);
        ImageView logo = new ImageView(this);
        logo.setImageResource(R.drawable.brand);
        logo.setContentDescription(getString(R.string.app_name));
        logo.setScaleType(ImageView.ScaleType.FIT_START);
        layout.addView(logo, dp(115), dp(32));
        enrolled = Device.enrolled(this);
        if (enrolled && !editing) {
            name = null;
            TextView user = text(0, 25, WHITE, 24);
            user.setText(prefs.getString("name", ""));
            user.setGravity(Gravity.CENTER_VERTICAL);
            user.setCompoundDrawablePadding(dp(12));
            user.setCompoundDrawablesWithIntrinsicBounds(Look.AVATARS[avatar], 0, 0, 0);
            track = text(0, 23, WHITE, 20);
            track.setBackground(rounded(PANEL));
            track.setPadding(dp(18), dp(18), dp(18), dp(18));
            status = text(0, 15, LIME, 10);
            toggle = button(R.string.pause, true);
            toggle.setOnClickListener(v -> {
                if (prefs.getBoolean("enabled", false)) share(false);
                else start();
            });
            button(R.string.edit, false).setOnClickListener(v -> edit(true));
            button(R.string.blocked, false).setOnClickListener(
                    v -> startActivity(new Intent(this, Blocked.class)));
            button(R.string.closed, false).setOnClickListener(
                    v -> startActivity(new Intent(this, Closed.class)));
        } else {
            toggle = null;
            profile(enrolled);
        }

        text(R.string.sources, 20, WHITE, 26);
        text(R.string.sources_info, 15, SOFT, 6);
        for (Music.Source source : Music.Source.values()) {
            CheckBox box = new CheckBox(this);
            box.setText(source.label);
            box.setMinHeight(dp(48));
            box.setChecked(selected.contains(source.pkg));
            box.setOnCheckedChangeListener((v, checked) -> {
                if (checked) selected.add(source.pkg);
                else selected.remove(source.pkg);
                if (enrolled) share(!selected.isEmpty() && prefs.getBoolean("enabled", false));
            });
            add(box, 0);
        }

        text(R.string.access, 20, WHITE, 20);
        text(R.string.info, 15, SOFT, 6);
        access = text(0, 15, LIME, 10);
        button(R.string.settings, false).setOnClickListener(v -> {
            try {
                startActivity(new Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS));
            } catch (ActivityNotFoundException missing) {
                explain(R.string.unavailable);
            }
        });
        if (!enrolled) button(R.string.enable, true).setOnClickListener(v -> start());
        text(R.string.account, 14, SOFT, 24);
        if (enrolled && !editing) button(R.string.delete, false).setOnClickListener(this::confirmDelete);
        scroll.addView(layout);
        setContentView(scroll);
        refresh();
    }

    private void edit(boolean open) {
        editing = open;
        avatar = prefs.getInt("avatar", 0);
        draw();
    }

    private void save() {
        String value = Music.field(name.getText().toString());
        if (value.isEmpty()) {
            explain(R.string.invalid_name);
            return;
        }
        prefs.edit().putString("name", value).putInt("avatar", avatar).apply();
        edit(false);
        Bridge.configure(this);
    }

    private void profile(boolean enrolled) {
        text(enrolled ? R.string.edit : R.string.intro, 29, WHITE, 22);
        adult = new CheckBox(this);
        adult.setText(R.string.adult);
        adult.setMinHeight(dp(48));
        adult.setChecked(enrolled);
        if (!enrolled) add(adult, 8);
        name = new EditText(this);
        name.setHint(R.string.name);
        name.setSingleLine(true);
        name.setFilters(new InputFilter[]{new InputFilter.LengthFilter(24)});
        name.setText(prefs.getString("name", ""));
        add(name, 6);
        text(R.string.choose, 19, WHITE, 18);
        LinearLayout row = new LinearLayout(this);
        add(row, 10);
        for (int i = 0; i < Look.AVATARS.length; i++) {
            ImageButton item = new ImageButton(this);
            item.setImageResource(Look.AVATARS[i]);
            item.setContentDescription(getString(Look.AVATAR_NAMES[i]));
            item.setPadding(dp(6), dp(6), dp(6), dp(6));
            item.setScaleType(ImageView.ScaleType.FIT_CENTER);
            item.setOnClickListener(v -> {
                avatar = row.indexOfChild(v);
                highlight(row);
            });
            row.addView(item, new LinearLayout.LayoutParams(0, dp(68), 1));
        }
        highlight(row);
        if (enrolled) {
            button(R.string.save, true).setOnClickListener(v -> save());
            button(R.string.cancel, false).setOnClickListener(v -> edit(false));
        }
    }

    private void confirmDelete(View button) {
        new AlertDialog.Builder(this).setTitle(R.string.delete_title).setMessage(R.string.delete_info)
                .setNegativeButton(R.string.cancel, null)
                .setPositiveButton(R.string.delete, (d, w) -> {
                    button.setEnabled(false);
                    // Once confirmed, this page starts over from the registration.
                    Bridge.leave(this, () -> {
                        button.setEnabled(true);
                        explain(R.string.delete_failed);
                    });
                }).show();
    }

    private void highlight(LinearLayout row) {
        for (int i = 0; i < row.getChildCount(); i++) {
            View item = row.getChildAt(i);
            item.setSelected(i == avatar);
            item.setBackground(rounded(i == avatar ? LIME : DARK));
        }
    }

    private void explain(int message) {
        Toast.makeText(this, message, Toast.LENGTH_LONG).show();
    }

    private void start() {
        if (name != null && (!adult.isChecked() || Music.field(name.getText().toString()).isEmpty())) {
            explain(R.string.invalid);
            return;
        }
        if (selected.isEmpty()) {
            explain(R.string.missing);
            return;
        }
        if (!Bridge.hasAccess()) {
            explain(R.string.permission);
            return;
        }
        boolean first = name != null;
        if (first) {
            prefs.edit().putString("name", Music.field(name.getText().toString()))
                    .putInt("avatar", avatar).putBoolean("adult", true).apply();
            draw();
        }
        share(true);
        if (first) {
            startActivity(new Intent(this, Nearby.class));
            finish();
        }
    }

    private void share(boolean enabled) {
        prefs.edit().putStringSet("sources", new HashSet<>(selected))
                .putBoolean("enabled", enabled).apply();
        Bridge.configure(this);
    }

    private void refresh() {
        access.setText(Bridge.hasAccess() ? R.string.connected : R.string.waiting);
        if (toggle == null) return;
        boolean enabled = prefs.getBoolean("enabled", false);
        toggle.setText(enabled ? R.string.pause : R.string.resume);
        Music.Song song = Bridge.current();
        if (song != null) track.setText(getString(R.string.track, song.title(), song.artist()));
        else track.setText(!enabled ? R.string.paused :
                Bridge.hasAccess() ? R.string.sharing : R.string.permission);
        status.setText(Bridge.status());
    }
}
