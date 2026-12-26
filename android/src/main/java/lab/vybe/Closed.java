package lab.vybe;

import android.app.Activity;
import android.os.Bundle;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.Toast;

import java.util.List;

/** Conversations that are gone, whose people can still be reported for a few days. Never why
 *  they are gone: this phone does not know either. */
public class Closed extends Activity {
    private LinearLayout list;
    private List<Object> shown;

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        list = Look.list(this, R.string.closed);
    }

    @Override protected void onResume() {
        super.onResume();
        Around.follow(this, this::render);
        render();
    }

    @Override protected void onPause() {
        Around.stop();
        super.onPause();
    }

    private void render() {
        List<Object> next = List.of(Around.state(), Around.closed());
        if (next.equals(shown)) return;
        shown = next;
        list.removeAllViews();
        boolean some = !Around.closed().isEmpty();
        list.addView(Look.text(this, getString(some ? R.string.closed_info : switch (Around.state()) {
            case LOADING -> R.string.syncing;
            case FAILED -> R.string.failed;
            case EXCLUDED -> R.string.excluded_info;
            case READY -> R.string.closed_none;
        }), 16, Look.SOFT, 450));
        for (Around.Closed person : Around.closed()) list.addView(row(person), Look.wide(this, 12));
    }

    private LinearLayout row(Around.Closed person) {
        String name = person.name() != null ? person.name()
                : getString(Look.AVATAR_NAMES[person.avatar()]);
        Button report = Look.button(this, R.string.report, false);
        report.setOnClickListener(v -> Talk.report(this, person.id(), code -> {
            if (code != 204 && code != Talk.FULL) {
                Toast.makeText(this, Talk.problem(code, Device.excluded()), Toast.LENGTH_LONG).show();
            }
        }));
        return Look.entry(this, person.avatar(), Look.text(this, name, 18, Look.WHITE, 650), report);
    }
}
