package it.posta.app;

import android.Manifest;
import android.app.Activity;
import android.content.*;
import android.content.pm.PackageManager;
import android.net.Uri;
import android.os.*;
import android.provider.Settings;
import android.text.InputType;
import android.view.*;
import android.webkit.*;
import android.widget.*;

/** Il server a cui collegarsi e gli avvisi. */
public final class Impostazioni extends Activity {
    private EditText indirizzo; private TextView esito, impronta; private Button collega; private LinearLayout certificato, avvisi, blocco; private View tutto;
    /** Certificato mostrato e in attesa di conferma, solo per quell'indirizzo. */
    private String vistoPer, vistaChiave;

    private String tr(String chiave, Object... valori) { return Testi.di(this, chiave, valori); }

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        LinearLayout l = Vista.colonna(this);
        l.addView(Vista.testo(this, Dati.base(this) == null ? tr("Collega il tuo server") : tr("Impostazioni di Posta"), 24, true));
        l.addView(Vista.testo(this, tr("Indirizzo di Posta"), 14, true));
        indirizzo = new EditText(this);
        indirizzo.setSingleLine(true);
        indirizzo.setHint("https://posta.example.com");
        indirizzo.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_URI | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        if (Dati.base(this) != null) indirizzo.setText(Dati.base(this));
        indirizzo.addTextChangedListener(new android.text.TextWatcher() {
            public void beforeTextChanged(CharSequence s, int a, int b, int c) {}
            public void onTextChanged(CharSequence s, int a, int b, int c) {}
            public void afterTextChanged(android.text.Editable s) { pulisci(); }
        });
        l.addView(indirizzo);
        l.addView(Vista.testo(this, tr("È lo stesso indirizzo che apriresti nel browser."), 13, false));
        esito = Vista.testo(this, "", 15, false);
        esito.setTextColor(Vista.scuro(this) ? 0xFFFF8A80 : 0xFFB3261E);
        esito.setAccessibilityLiveRegion(View.ACCESSIBILITY_LIVE_REGION_POLITE);
        l.addView(esito);
        certificato = Vista.colonna(this);
        certificato.setPadding(0, 0, 0, 0);
        certificato.addView(Vista.testo(this, tr("Riconosci questo server?"), 16, true));
        certificato.addView(Vista.testo(this, tr("Il suo certificato è fatto in casa, quindi non lo garantisce nessuno. Confronta l'impronta con quella del server: se è diversa, qualcuno potrebbe essere in mezzo."), 14, false));
        impronta = Vista.testo(this, "", 13, false);
        impronta.setTypeface(android.graphics.Typeface.MONOSPACE);
        impronta.setTextIsSelectable(true);
        certificato.addView(impronta);
        certificato.addView(Vista.testo(this, tr("Se lo accetti, Posta si collegherà solo a chi ha questo certificato."), 14, false));
        l.addView(certificato);
        collega = Vista.bottone(this, tr("Collega"), v -> prova());
        l.addView(collega);
        avvisi = Vista.colonna(this);
        avvisi.setPadding(0, Vista.dp(this, 24), 0, 0);
        l.addView(avvisi);
        blocco = Vista.colonna(this);
        blocco.setPadding(0, Vista.dp(this, 24), 0, 0);
        l.addView(blocco);
        l.addView(Vista.testo(this, "Posta " + Dati.versione(this), 12, false));
        TextView novita = Vista.testo(this, "", 14, false);
        l.addView(Vista.bottone(this, tr("Cerca aggiornamenti"), v -> { novita.setText(tr("Cerco…")); Aggiorna.cerca(this, t -> runOnUiThread(() -> novita.setText(t))); }));
        l.addView(novita);
        ScrollView s = new ScrollView(this);
        s.addView(l);
        tutto = s;
        Vista.radice(this, s);
        pulisci();
    }
    static volatile boolean davanti;
    /** Da qui si può cambiare server: col blocco acceso serve anche per entrarci. */
    @Override protected void onStart() { super.onStart(); tutto.setVisibility(Blocco.chiuso(this) ? View.INVISIBLE : View.VISIBLE); }
    @Override protected void onResume() {
        super.onResume();
        davanti = true;
        Blocco.nascondi(this);
        boolean chiuso = Blocco.chiuso(this);
        tutto.setVisibility(chiuso ? View.INVISIBLE : View.VISIBLE);
        if (!chiuso) Blocco.dentro(); else if (Blocco.daSolo()) Blocco.chiedi(this, tr("Impostazioni di Posta"), () -> tutto.setVisibility(View.VISIBLE), this::finish); else if (!Blocco.inAttesa()) finish();
        mostraAvvisi();
        mostraBlocco();
    }
    @Override protected void onPause() { davanti = false; Blocco.fuori(); super.onPause(); }
    private void pulisci() { vistoPer = vistaChiave = null; if (certificato != null) { certificato.setVisibility(View.GONE); esito.setText(""); collega.setText(tr("Collega")); } }

    private void prova() {
        String base = Rete.indirizzo(indirizzo.getText().toString());
        if (base == null) { pulisci(); esito.setText(tr("Indirizzo non valido: deve iniziare con https://")); return; }
        String chiave = base.equals(vistoPer) ? vistaChiave : null;
        collega.setEnabled(false);
        esito.setText("");
        new Thread(() -> { Rete.Esito e = Rete.prova(base, chiave); runOnUiThread(() -> { if (!isDestroyed()) finito(base, chiave, e); }); }).start();
    }
    private void finito(String base, String chiave, Rete.Esito e) {
        collega.setEnabled(true);
        if (e.errore != null) { pulisci(); esito.setText(tr(e.errore)); return; }
        if (!e.ok) { vistoPer = base; vistaChiave = e.chiave; impronta.setText(e.impronta); certificato.setVisibility(View.VISIBLE); collega.setText(tr("È il mio server, collega")); return; }
        SharedPreferences.Editor m = Dati.di(this).edit().putString("indirizzo", base).putString("chiave", chiave);
        // Su un altro server l'accesso e i dati di prima non devono restare.
        if (!base.equals(Dati.base(this))) { m.putLong("ultimo", 0); CookieManager.getInstance().removeAllCookies(null); WebStorage.getInstance().deleteAllData(); }
        m.commit();
        startActivity(new Intent(this, MainActivity.class).setAction("it.posta.app.NUOVO").addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP));
        finish();
    }

    private void mostraBlocco() {
        blocco.removeAllViews();
        if (Dati.base(this) == null) return;
        if (!Blocco.possibile(this)) {
            blocco.addView(Vista.testo(this, tr("Per chiedere l'impronta o il volto quando si apre Posta, il telefono deve avere un blocco schermo."), 14, false));
            blocco.addView(Vista.bottone(this, tr("Imposta il blocco schermo"), v -> { try { startActivity(new Intent(Settings.ACTION_SECURITY_SETTINGS)); } catch (ActivityNotFoundException e) { startActivity(new Intent(Settings.ACTION_SETTINGS)); } }));
            return;
        }
        Switch s = new Switch(this);
        s.setText(tr("Chiedi impronta o volto per aprire Posta"));
        s.setTextSize(16);
        s.setMinHeight(Vista.dp(this, 48));
        s.setChecked(Dati.blocco(this));
        // Si cambia solo dopo la verifica, sia per accenderlo sia per spegnerlo.
        s.setOnCheckedChangeListener((v, si) -> Blocco.chiedi(this, si ? tr("Attiva il blocco di Posta") : tr("Togli il blocco di Posta"), () -> { Dati.di(this).edit().putBoolean("blocco", si).commit(); Blocco.nascondi(this); mostraBlocco(); }, this::mostraBlocco));
        blocco.addView(s);
        blocco.addView(Vista.testo(this, tr("All'apertura e dopo un minuto che non la usi. Va bene anche il PIN del telefono. Le notifiche mostrano comunque chi scrive: cosa si vede lo scegli nelle impostazioni di Posta."), 14, false));
    }
    private void mostraAvvisi() {
        avvisi.removeAllViews();
        if (Dati.base(this) == null) return;
        Switch s = new Switch(this);
        s.setText(tr("Avvisami della posta nuova"));
        s.setTextSize(16);
        s.setMinHeight(Vista.dp(this, 48));
        s.setChecked(Dati.avvisi(this));
        s.setOnCheckedChangeListener((v, si) -> { Dati.di(this).edit().putBoolean("avvisi", si).commit(); Avvisi.sveglia(this); mostraAvvisi(); });
        avvisi.addView(s);
        if (!Dati.avvisi(this)) return;
        avvisi.addView(Vista.testo(this, tr("L'app resta collegata al tuo server: gli avvisi non passano da Google."), 14, false));
        Avvisi.canali(this);
        if (getSystemService(android.app.NotificationManager.class).getNotificationChannel(Avvisi.CANALE_STATO).getImportance() != android.app.NotificationManager.IMPORTANCE_NONE) {
            avvisi.addView(Vista.testo(this, tr("Per questo Android mostra sempre la notifica “Avvisi attivi”. Puoi spegnere solo quella: la posta nuova continua ad arrivare."), 14, false));
            avvisi.addView(Vista.bottone(this, tr("Nascondi la notifica fissa"), v -> startActivity(new Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, getPackageName()).putExtra(Settings.EXTRA_CHANNEL_ID, Avvisi.CANALE_STATO))));
        }
        if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED)
            avvisi.addView(Vista.bottone(this, tr("Permetti le notifiche"), v -> startActivity(new Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, getPackageName()))));
        if (!getSystemService(PowerManager.class).isIgnoringBatteryOptimizations(getPackageName())) {
            avvisi.addView(Vista.testo(this, tr("A telefono fermo Android può sospendere il collegamento e gli avvisi arriverebbero in ritardo."), 14, false));
            avvisi.addView(Vista.bottone(this, tr("Lascia attivi gli avvisi a telefono fermo"), v -> startActivity(new Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:" + getPackageName())))));
        }
    }
}
