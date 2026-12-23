package it.posta.app;

import android.app.Activity;
import android.content.res.Configuration;
import android.graphics.*;
import android.view.*;
import android.widget.*;

/** Piccoli aiuti per disegnare le schermate dell'app. */
final class Vista {
    private Vista() {}
    static int dp(Activity a, float n) { return Math.round(n * a.getResources().getDisplayMetrics().density); }
    static boolean scuro(Activity a) { return (a.getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES; }
    static int fondo(Activity a) { return scuro(a) ? 0xFF000000 : 0xFFF2F3F7; }
    /** Il contenuto non finisce mai sotto le barre del sistema, la fotocamera o la tastiera. */
    static void radice(Activity a, View v) {
        FrameLayout f = new FrameLayout(a);
        f.setBackgroundColor(fondo(a));
        f.addView(v, new FrameLayout.LayoutParams(-1, -1));
        f.setOnApplyWindowInsetsListener((x, i) -> {
            if (android.os.Build.VERSION.SDK_INT >= 30) { Insets b = i.getInsets(WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout() | WindowInsets.Type.ime()); x.setPadding(b.left, b.top, b.right, b.bottom); return WindowInsets.CONSUMED; }
            x.setPadding(i.getSystemWindowInsetLeft(), i.getSystemWindowInsetTop(), i.getSystemWindowInsetRight(), i.getSystemWindowInsetBottom());
            return i.consumeSystemWindowInsets();
        });
        a.setContentView(f);
        barre(a);
    }
    static void barre(Activity a) {
        Window w = a.getWindow();
        View f = ((ViewGroup) a.findViewById(android.R.id.content)).getChildAt(0);
        if (f != null) f.setBackgroundColor(fondo(a));
        if (android.os.Build.VERSION.SDK_INT >= 30) {
            w.setDecorFitsSystemWindows(false);
            int c = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
            w.getInsetsController().setSystemBarsAppearance(scuro(a) ? 0 : c, c);
        } else w.getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | (scuro(a) ? 0 : View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR | View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR));
        w.setStatusBarColor(Color.TRANSPARENT);
        w.setNavigationBarColor(Color.TRANSPARENT);
    }
    static LinearLayout colonna(Activity a) { LinearLayout l = new LinearLayout(a); l.setOrientation(LinearLayout.VERTICAL); l.setPadding(dp(a, 24), dp(a, 24), dp(a, 24), dp(a, 24)); return l; }
    static TextView testo(Activity a, String s, float sp, boolean forte) { TextView t = new TextView(a); t.setText(s); t.setTextSize(sp); if (forte) t.setTypeface(Typeface.DEFAULT_BOLD); t.setPadding(0, dp(a, 8), 0, dp(a, 4)); return t; }
    static Button bottone(Activity a, String s, View.OnClickListener c) { Button b = new Button(a); b.setText(s); b.setAllCaps(false); b.setOnClickListener(c); return b; }
}
