package it.posta.app;

import android.content.*;
import android.webkit.CookieManager;

/** Ciò che l'app ricorda: il server, la chiave confermata, se avvisare. L'accesso resta nei cookie della pagina. */
final class Dati {
    private Dati() {}
    static SharedPreferences di(Context c) { return c.getSharedPreferences("posta", Context.MODE_PRIVATE); }
    static String base(Context c) { return di(c).getString("indirizzo", null); }
    static String chiave(Context c) { return di(c).getString("chiave", null); }
    static boolean avvisi(Context c) { return di(c).getBoolean("avvisi", true); }
    static boolean blocco(Context c) { return di(c).getBoolean("blocco", false); }
    static long ultimo(Context c) { return di(c).getLong("ultimo", 0); }
    static void ultimo(Context c, long n) { di(c).edit().putLong("ultimo", n).apply(); }
    /** Il cookie dell'accesso, oppure null se non si è entrati. */
    static String biscotto(String base) {
        String t = CookieManager.getInstance().getCookie(base);
        if (t != null) for (String x : t.split(";")) if (x.trim().startsWith("__Host-posta=") && x.trim().length() > 13) return x.trim();
        return null;
    }
    static String versione(Context c) { try { return c.getPackageManager().getPackageInfo(c.getPackageName(), 0).versionName; } catch (Exception e) { return "0"; } }
}
