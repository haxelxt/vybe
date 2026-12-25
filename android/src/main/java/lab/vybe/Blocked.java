package lab.vybe;

import android.app.Activity;
import android.app.AlertDialog;
import android.os.Build;
import android.os.Bundle;
import android.widget.Button;
import android.widget.ImageButton;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import java.util.List;

/** The people this phone has blocked, each with a way back. */
public class Blocked extends Activity {
    private LinearLayout list;
    private List<Object> shown;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        ScrollView scroll = new ScrollView(this);
        scroll.setFitsSystemWindows(true);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout page = Look.page(this, 20, 8, 20, 28);
        ImageButton back = new ImageButton(this);
        back.setImageResource(R.drawable.back);
        back.setContentDescription(getString(R.string.back));
        back.setBackground(Look.pressable(this, Look.DARK, 26));
        back.setOnClickListener(v -> finish());
        LinearLayout.LayoutParams corner = new LinearLayout.LayoutParams(dp(48), dp(48));
        corner.leftMargin = -dp(12);
        page.addView(back, corner);
        TextView heading = Look.text(this, getString(R.string.blocked), 32, Look.WHITE, 750);
        if (Build.VERSION.SDK_INT >= 28) heading.setAccessibilityHeading(true);
        page.addView(heading, Look.wide(this, 12));
        list = Look.column(this);
        page.addView(list, Look.wide(this, 10));
        scroll.addView(page);
        setContentView(scroll);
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

    private void render() {
        List<Object> next = List.of(Around.state(), Around.blocked());
        if (next.equals(shown)) return;
        shown = next;
        list.removeAllViews();
        for (Around.Blocked person : Around.blocked()) list.addView(row(person), Look.wide(this, 12));
        if (!Around.blocked().isEmpty()) return;
        list.addView(Look.text(this, getString(switch (Around.state()) {
            case LOADING -> R.string.syncing;
            case FAILED -> R.string.failed;
            case EXCLUDED -> R.string.excluded_info;
            case READY -> R.string.blocked_none;
        }), 16, Look.SOFT, 450));
    }

    private LinearLayout row(Around.Blocked person) {
        String name = person.name() != null ? person.name()
                : getString(Look.AVATAR_NAMES[person.avatar()]);
        LinearLayout row = Look.row(this);
        row.addView(Look.avatar(this, person.avatar(), Look.PANEL), dp(52), dp(52));
        LinearLayout words = Look.column(this);
        words.addView(Look.text(this, name, 18, Look.WHITE, 650));
        // Without a nickname, the song they were playing tells them apart.
        if (person.title() != null) {
            words.addView(Look.text(this, getString(R.string.blocked_song, person.title(), person.artist()),
                    15, Look.SOFT, 450), Look.wide(this, 1));
        }
        LinearLayout.LayoutParams middle = new LinearLayout.LayoutParams(0, -2, 1);
        middle.setMargins(dp(14), 0, dp(10), 0);
        row.addView(words, middle);
        Button unblock = Look.button(this, R.string.unblock, false);
        unblock.setOnClickListener(v -> confirm(person.id()));
        row.addView(unblock);
        return row;
    }

    private void confirm(String person) {
        new AlertDialog.Builder(this).setTitle(R.string.unblock_title).setMessage(R.string.unblock_info)
                .setNegativeButton(R.string.cancel, null)
                .setPositiveButton(R.string.unblock, (d, w) -> Around.unblock(person, code -> {
                    // 404: already lifted, or their profile no longer exists.
                    if (code != 204 && code != 404) {
                        Toast.makeText(this, R.string.try_again, Toast.LENGTH_LONG).show();
                    }
                })).show();
    }
}
