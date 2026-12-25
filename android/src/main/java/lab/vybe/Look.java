package lab.vybe;

import android.app.Activity;
import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.Typeface;
import android.graphics.drawable.Drawable;
import android.graphics.drawable.GradientDrawable;
import android.graphics.drawable.RippleDrawable;
import android.os.Build;
import android.view.Gravity;
import android.view.View;
import android.widget.Button;
import android.widget.FrameLayout;
import android.widget.ImageButton;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

/** Colours, type and artwork shared by every screen. */
final class Look {
    static final int LIME = 0xffd1fa68, DARK = 0xff131416, PANEL = 0xff232428;
    static final int WHITE = 0xfffafaf7, SOFT = 0xffabaeb5;
    private static final int WIDEST = 640;
    static final int[] AVATARS = {R.drawable.headphones, R.drawable.bloom,
            R.drawable.star, R.drawable.cat};
    static final int[] AVATAR_NAMES = {R.string.avatar_0, R.string.avatar_1,
            R.string.avatar_2, R.string.avatar_3};
    private static final int[] SLEEVES = {R.drawable.sleeve_0, R.drawable.sleeve_1,
            R.drawable.sleeve_2, R.drawable.sleeve_3, R.drawable.sleeve_4,
            R.drawable.sleeve_5, R.drawable.sleeve_6};

    static int dp(Context context, float value) {
        return Math.round(value * context.getResources().getDisplayMetrics().density);
    }

    static GradientDrawable rounded(Context context, int color, int radius) {
        GradientDrawable shape = new GradientDrawable();
        shape.setColor(color);
        shape.setCornerRadius(dp(context, radius));
        return shape;
    }

    static Drawable pressable(Context context, int color, int radius) {
        return new RippleDrawable(ColorStateList.valueOf(0x33ffffff),
                rounded(context, color, radius), rounded(context, WHITE, radius));
    }

    static TextView text(Context context, CharSequence value, int size, int color, int weight) {
        TextView view = new TextView(context);
        view.setText(value);
        view.setTextSize(size);
        view.setTextColor(color);
        type(view, size, weight);
        return view;
    }

    static void type(TextView view, int size, int weight) {
        Typeface face = view.getResources().getFont(R.font.bricolage);
        view.setTypeface(face);
        // The optical size follows the text size, tighter and livelier when large.
        view.setFontVariationSettings("'wght' " + weight + ", 'opsz' " + Math.max(12, size));
        if (size >= 24) view.setLetterSpacing(-.02f);
    }

    static Button button(Context context, int label, boolean primary) {
        Button view = new Button(context);
        view.setText(label);
        view.setAllCaps(false);
        view.setTextSize(16);
        view.setTextColor(primary ? DARK : LIME);
        view.setStateListAnimator(null);
        view.setBackground(pressable(context, primary ? LIME : PANEL, 26));
        view.setMinHeight(dp(context, 52));
        view.setPadding(dp(context, 22), 0, dp(context, 22), 0);
        type(view, 16, 650);
        return view;
    }

    /** The same song gets the same sleeve everywhere, web page included. */
    static ImageView sleeve(Context context, String title, String artist, int radius) {
        int hash = 0;
        for (int c : (title + "\n" + artist).codePoints().toArray()) hash = hash * 31 + c;
        ImageView view = new ImageView(context);
        view.setImageResource(SLEEVES[Integer.remainderUnsigned(hash, SLEEVES.length)]);
        view.setScaleType(ImageView.ScaleType.CENTER_CROP);
        view.setBackground(rounded(context, PANEL, radius));
        view.setClipToOutline(true);
        return view;
    }

    /** An avatar cut out of the surface it sits on. */
    static ImageView avatar(Context context, int avatar, int surface) {
        ImageView view = new ImageView(context);
        view.setImageResource(AVATARS[avatar]);
        view.setContentDescription(context.getString(AVATAR_NAMES[avatar]));
        GradientDrawable ring = new GradientDrawable();
        ring.setShape(GradientDrawable.OVAL);
        ring.setColor(surface);
        view.setBackground(ring);
        int edge = dp(context, 3);
        view.setPadding(edge, edge, edge, edge);
        return view;
    }

    /** A small sleeve with its listener peeking from the corner. */
    static View listener(Context context, String title, String artist, int avatar, int surface) {
        FrameLayout frame = new FrameLayout(context);
        frame.addView(sleeve(context, title, artist, 16),
                new FrameLayout.LayoutParams(dp(context, 68), dp(context, 68)));
        frame.addView(avatar(context, avatar, surface), new FrameLayout.LayoutParams(
                dp(context, 38), dp(context, 38), Gravity.END | Gravity.BOTTOM));
        frame.setLayoutParams(new LinearLayout.LayoutParams(dp(context, 78), dp(context, 74)));
        return frame;
    }

    static LinearLayout column(Context context) {
        LinearLayout view = new LinearLayout(context);
        view.setOrientation(LinearLayout.VERTICAL);
        return view;
    }

    /** A column that stops growing on large screens and stays in the middle. Margins in dp. */
    static LinearLayout page(Context context, int left, int top, int right, int bottom) {
        // Measured, not read once: a window can be resized without recreating the screen.
        LinearLayout view = new LinearLayout(context) {
            @Override protected void onMeasure(int width, int height) {
                int side = Math.max(0, (MeasureSpec.getSize(width) - dp(context, WIDEST)) / 2);
                setPadding(side + dp(context, left), dp(context, top),
                        side + dp(context, right), dp(context, bottom));
                super.onMeasure(width, height);
            }
        };
        view.setOrientation(LinearLayout.VERTICAL);
        return view;
    }

    /** Fills the screen with a way back, a heading and the column returned, to put a list in. */
    static LinearLayout list(Activity screen, int title) {
        ScrollView scroll = new ScrollView(screen);
        scroll.setFitsSystemWindows(true);
        scroll.setVerticalScrollBarEnabled(false);
        LinearLayout page = page(screen, 20, 8, 20, 28);
        ImageButton back = new ImageButton(screen);
        back.setImageResource(R.drawable.back);
        back.setContentDescription(screen.getString(R.string.back));
        back.setBackground(pressable(screen, DARK, 26));
        back.setOnClickListener(v -> screen.finish());
        LinearLayout.LayoutParams corner = new LinearLayout.LayoutParams(dp(screen, 48), dp(screen, 48));
        corner.leftMargin = -dp(screen, 12);
        page.addView(back, corner);
        TextView heading = text(screen, screen.getString(title), 32, WHITE, 750);
        if (Build.VERSION.SDK_INT >= 28) heading.setAccessibilityHeading(true);
        page.addView(heading, wide(screen, 12));
        LinearLayout list = column(screen);
        page.addView(list, wide(screen, 10));
        scroll.addView(page);
        screen.setContentView(scroll);
        return list;
    }

    /** Somebody in a list: their avatar, the words about them and what can be done. */
    static LinearLayout entry(Context context, int avatar, View words, Button action) {
        LinearLayout row = row(context);
        row.addView(avatar(context, avatar, PANEL), dp(context, 52), dp(context, 52));
        LinearLayout.LayoutParams middle = new LinearLayout.LayoutParams(0, -2, 1);
        middle.setMargins(dp(context, 14), 0, dp(context, 10), 0);
        row.addView(words, middle);
        row.addView(action);
        return row;
    }

    static LinearLayout row(Context context) {
        LinearLayout view = new LinearLayout(context);
        view.setGravity(Gravity.CENTER_VERTICAL);
        return view;
    }

    static LinearLayout.LayoutParams wide(Context context, int gap) {
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, -2);
        params.topMargin = dp(context, gap);
        return params;
    }
}
