package it.posta.app;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.net.Uri;
import android.net.http.*;
import android.os.*;
import android.provider.MediaStore;
import android.view.*;
import android.webkit.*;
import android.widget.*;
import java.io.*;
import java.security.cert.*;
import javax.net.ssl.HttpsURLConnection;
import org.json.JSONObject;

/** La posta: le pagine del proprio server. Nessun ponte verso il telefono, la pagina non può chiamare l'app. */
public final class MainActivity extends Activity {
    private static final int FILE = 1;
    /** Si sta usando, oppure c'è un messaggio lasciato a metà: non è il momento di aggiornarsi. */
    static volatile boolean davanti;
    private WebView web; private LinearLayout guasto, chiusa; private String base, chiave; private ValueCallback<Uri[]> scelta; private boolean pronta;

    private String tr(String chiave, Object... valori) { return Testi.di(this, chiave, valori); }
    @Override protected void onCreate(Bundle b) { super.onCreate(b); Avvisi.canali(this); apri(getIntent()); }
    @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); setIntent(i); apri(i); }

    private void apri(Intent i) {
        base = Dati.base(this);
        if (base == null) { startActivity(new Intent(this, Impostazioni.class)); finish(); return; }
        if ("it.posta.app.IMPOSTAZIONI".equals(i.getAction())) startActivity(new Intent(this, Impostazioni.class));
        String dove = Rete.percorso(i.getStringExtra("apri"));
        // Lo può chiedere anche un'altra app: solo pagine, mai scaricamenti o richieste al server.
        if (dove != null && (dove.startsWith("/api") || dove.startsWith("/auth"))) dove = null;
        if (i.getData() != null && "mailto".equalsIgnoreCase(i.getData().getScheme())) dove = "/?mailto=" + Uri.encode(i.getDataString());
        boolean nuovo = "it.posta.app.NUOVO".equals(i.getAction());
        // Ruotare o riaprire l'app non deve rifare la stessa azione.
        i.removeExtra("apri"); i.setData(null); i.setAction(Intent.ACTION_MAIN);
        if (web == null || nuovo) { crea(); web.loadUrl(base + (dove == null ? "/" : dove)); permesso(); }
        else if (dove != null) vai(dove);
    }
    /** La pagina apre il messaggio senza ricaricarsi, così non si perde ciò che si sta scrivendo. */
    private void vai(String dove) {
        if (!pronta) { web.loadUrl(base + dove); return; }
        String u = JSONObject.quote(dove);
        web.evaluateJavascript("if(window.dispatchEvent(new CustomEvent('posta-apri',{detail:" + u + ",cancelable:true})))location.assign(" + u + ")", null);
    }
    private void permesso() { if (Build.VERSION.SDK_INT >= 33 && Dati.avvisi(this) && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) requestPermissions(new String[] { Manifest.permission.POST_NOTIFICATIONS }, 2); }

    private void crea() {
        if (web != null) web.destroy();
        pronta = false;
        chiave = Dati.chiave(this);
        web = new WebView(this);
        web.setBackgroundColor(Vista.fondo(this));
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        s.setSupportMultipleWindows(true);
        s.setBuiltInZoomControls(false);
        s.setUserAgentString(s.getUserAgentString() + " PostaApp/" + Dati.versione(this));
        CookieManager.getInstance().setAcceptThirdPartyCookies(web, false);
        web.setWebViewClient(new Pagine());
        web.setWebChromeClient(new Finestre());
        web.setDownloadListener((url, agente, disposizione, tipo, n) -> scarica(url, disposizione, tipo));
        FrameLayout f = new FrameLayout(this);
        f.addView(web, new FrameLayout.LayoutParams(-1, -1));
        guasto = Vista.colonna(this);
        guasto.setGravity(Gravity.CENTER_VERTICAL);
        guasto.setBackgroundColor(Vista.fondo(this));
        guasto.setVisibility(View.GONE);
        f.addView(guasto, new FrameLayout.LayoutParams(-1, -1));
        chiusa = Vista.colonna(this);
        chiusa.setGravity(Gravity.CENTER);
        chiusa.setBackgroundColor(Vista.fondo(this));
        chiusa.setClickable(true);
        f.addView(chiusa, new FrameLayout.LayoutParams(-1, -1));
        scritte();
        Vista.radice(this, f);
        copri();
    }
    private void scritte() {
        guasto.removeAllViews();
        guasto.addView(Vista.testo(this, tr("Il server non risponde"), 22, true));
        guasto.addView(Vista.testo(this, base + "\n\n" + tr("Controlla la rete e, se serve, che la VPN sia accesa."), 15, false));
        guasto.addView(Vista.bottone(this, tr("Riprova"), v -> { guasto.setVisibility(View.GONE); web.reload(); }));
        guasto.addView(Vista.bottone(this, tr("Cambia server"), v -> startActivity(new Intent(this, Impostazioni.class))));
        chiusa.removeAllViews();
        chiusa.addView(Vista.testo(this, tr("Posta è bloccata"), 22, true));
        chiusa.addView(Vista.bottone(this, tr("Sblocca"), v -> sblocca()));
    }
    /** Copre la posta finché chi ha in mano il telefono non dimostra di essere il proprietario. */
    private boolean copri() {
        boolean si = Blocco.chiuso(this);
        if (web == null) return si;
        chiusa.setVisibility(si ? View.VISIBLE : View.GONE);
        chiusa.setBackgroundColor(Vista.fondo(this));
        web.setVisibility(si ? View.INVISIBLE : View.VISIBLE);
        return si;
    }
    private void sblocca() { Blocco.chiedi(this, tr("Apri Posta"), this::copri, this::copri); }

    /** I collegamenti escono nel browser; quelli del nostro server restano qui; tutto il resto si ignora. */
    private void collegamento(Uri u) {
        String s = u.getScheme() == null ? "" : u.getScheme().toLowerCase(java.util.Locale.ROOT);
        if (u.toString().equals("posta-app:aggiorna")) { avviso(tr("Cerco aggiornamenti…")); Aggiorna.cerca(this, t -> runOnUiThread(() -> { if (!isDestroyed()) avviso(t); })); return; }
        if (s.equals("posta-app")) { startActivity(new Intent(this, Impostazioni.class)); return; }
        if (Rete.nostro(u.toString(), base)) { String p = Rete.percorso((u.getEncodedPath() == null || u.getEncodedPath().isEmpty() ? "/" : u.getEncodedPath()) + (u.getEncodedQuery() == null ? "" : "?" + u.getEncodedQuery())); if (p != null) vai(p); return; }
        if (!s.equals("http") && !s.equals("https") && !s.equals("tel") && !s.equals("mailto")) return;
        try { startActivity(new Intent(Intent.ACTION_VIEW, u).addCategory(Intent.CATEGORY_BROWSABLE)); } catch (ActivityNotFoundException e) { avviso(tr("Nessuna app per aprire questo collegamento")); }
    }
    private void avviso(String t) { Toast.makeText(this, t, Toast.LENGTH_LONG).show(); }

    private final class Pagine extends WebViewClient {
        @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
            if (Rete.nostro(r.getUrl().toString(), base)) return false;
            if (r.isForMainFrame()) collegamento(r.getUrl());
            return true;
        }
        @Override public void onReceivedSslError(WebView v, SslErrorHandler h, SslError e) {
            // Vale solo la chiave confermata dall'utente, e solo per il suo server.
            X509Certificate c = certificato(e.getCertificate());
            String u = e.getUrl() == null ? "" : e.getUrl().replaceFirst("^wss://", "https://");
            if (chiave != null && c != null && Rete.nostro(u, base) && chiave.equals(Rete.chiaveDi(c))) { h.proceed(); return; }
            h.cancel();
            avviso(tr("Il certificato del server non è quello confermato: collegamento bloccato"));
            guasto.setVisibility(View.VISIBLE);
        }
        @Override public void onReceivedError(WebView v, WebResourceRequest r, WebResourceError e) { if (r.isForMainFrame()) { pronta = false; guasto.setVisibility(View.VISIBLE); } }
        @Override public void onPageFinished(WebView v, String url) {
            if (guasto.getVisibility() == View.VISIBLE || !Rete.nostro(url, base)) return;
            pronta = true;
            if (Testi.segui(MainActivity.this, CookieManager.getInstance().getCookie(base))) { scritte(); Avvisi.canali(MainActivity.this); }
        }
        @Override public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail d) { if (v == web) { web = null; ((ViewGroup) v.getParent()).removeView(v); v.destroy(); crea(); web.loadUrl(base + "/"); } return true; }
    }
    private static X509Certificate certificato(SslCertificate c) {
        try {
            if (c.getX509Certificate() != null) return c.getX509Certificate();
            byte[] b = SslCertificate.saveState(c).getByteArray("x509-certificate");
            return b == null ? null : (X509Certificate) CertificateFactory.getInstance("X.509").generateCertificate(new ByteArrayInputStream(b));
        } catch (CertificateException e) { return null; }
    }

    private final class Finestre extends WebChromeClient {
        /** Un collegamento che vorrebbe una scheda nuova: una vista di passaggio dice dove porta. */
        @Override public boolean onCreateWindow(WebView v, boolean dialogo, boolean tocco, Message m) {
            if (!tocco) return false;
            WebView x = new WebView(MainActivity.this);
            x.getSettings().setAllowFileAccess(false);
            x.setWebViewClient(new WebViewClient() {
                private boolean fatto;
                private void via(WebView y, Uri u) { if (fatto) return; fatto = true; y.stopLoading(); collegamento(u); y.post(y::destroy); }
                @Override public boolean shouldOverrideUrlLoading(WebView y, WebResourceRequest r) { via(y, r.getUrl()); return true; }
                @Override public void onPageStarted(WebView y, String u, android.graphics.Bitmap i) { if (u != null && !u.startsWith("about:")) via(y, Uri.parse(u)); }
                @Override public WebResourceResponse shouldInterceptRequest(WebView y, WebResourceRequest r) { return new WebResourceResponse("text/plain", "utf-8", new ByteArrayInputStream(new byte[0])); }
            });
            ((WebView.WebViewTransport) m.obj).setWebView(x);
            m.sendToTarget();
            return true;
        }
        @Override public boolean onShowFileChooser(WebView v, ValueCallback<Uri[]> f, FileChooserParams p) {
            if (scelta != null) scelta.onReceiveValue(null);
            scelta = f;
            Intent i = new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, p.getMode() == FileChooserParams.MODE_OPEN_MULTIPLE);
            try { startActivityForResult(i, FILE); } catch (ActivityNotFoundException e) { scelta = null; return false; }
            return true;
        }
    }
    @Override protected void onActivityResult(int n, int esito, Intent i) {
        super.onActivityResult(n, esito, i);
        if (n != FILE || scelta == null) return;
        Uri[] l = null;
        if (esito == RESULT_OK && i != null) {
            if (i.getClipData() != null) { l = new Uri[i.getClipData().getItemCount()]; for (int k = 0; k < l.length; k++) l[k] = i.getClipData().getItemAt(k).getUri(); }
            else if (i.getData() != null) l = new Uri[] { i.getData() };
        }
        // Solo documenti scelti dall'utente: mai file interni dell'app.
        if (l != null) for (Uri u : l) if (!"content".equals(u.getScheme()) || (getPackageName() + "").equals(u.getAuthority())) { l = null; break; }
        scelta.onReceiveValue(l);
        scelta = null;
    }

    /** Gli allegati finiscono in Download. Solo dal nostro server, con lo stesso accesso della pagina. */
    private void scarica(String url, String disposizione, String tipo) {
        if (!Rete.nostro(url, base)) { avviso(tr("Non posso scaricare questo file")); return; }
        String nome = URLUtil.guessFileName(url, disposizione, tipo).replaceAll("[\\p{Cntrl}/\\\\:*?\"<>|]", "_"), b = Dati.biscotto(base), k = chiave;
        avviso(tr("Scarico {0}", nome));
        Context c = getApplicationContext();
        new Thread(() -> {
            ContentResolver r = c.getContentResolver();
            Uri u = null; boolean ok = false; String t = tipo;
            try {
                HttpsURLConnection h = Rete.apri(url, new Rete.Controllo(k));
                h.setReadTimeout(120_000);
                if (b != null) h.setRequestProperty("Cookie", b);
                h.setRequestProperty("X-Posta", "1");
                if (h.getResponseCode() != 200) throw new IOException("HTTP " + h.getResponseCode());
                if (t == null || t.isEmpty()) t = "application/octet-stream";
                ContentValues v = new ContentValues();
                v.put(MediaStore.Downloads.DISPLAY_NAME, nome); v.put(MediaStore.Downloads.MIME_TYPE, t); v.put(MediaStore.Downloads.IS_PENDING, 1);
                u = r.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, v);
                try (InputStream i = h.getInputStream(); OutputStream o = r.openOutputStream(u)) { byte[] p = new byte[65536]; for (int n; (n = i.read(p)) > 0; ) o.write(p, 0, n); } finally { h.disconnect(); }
                v.clear(); v.put(MediaStore.Downloads.IS_PENDING, 0); r.update(u, v, null, null);
                ok = true;
            } catch (IOException | java.security.GeneralSecurityException | RuntimeException e) { android.util.Log.w("Posta", "scaricamento non riuscito: " + e); if (u != null) r.delete(u, null, null); }
            Uri file = u; String mime = t; boolean bene = ok;
            runOnUiThread(() -> { if (!bene) { avviso(tr("Non sono riuscita a scaricare {0}", nome)); return; } if (!isDestroyed() && hasWindowFocus()) chiediApri(nome, file, mime); else avviso(tr("{0} è in Download", nome)); });
        }).start();
    }
    private void chiediApri(String nome, Uri u, String tipo) {
        new AlertDialog.Builder(this).setTitle(tr("Scaricato")).setMessage(tr("{0} è nella cartella Download.", nome)).setNegativeButton(tr("Chiudi"), null).setPositiveButton(tr("Apri"), (d, w) -> {
            try { startActivity(new Intent(Intent.ACTION_VIEW).setDataAndType(u, tipo).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)); } catch (ActivityNotFoundException e) { avviso(tr("Nessuna app per aprire questo file")); }
        }).show();
    }

    @Override public void onConfigurationChanged(Configuration c) { super.onConfigurationChanged(c); Vista.barre(this); }
    @Override protected void onStart() { super.onStart(); copri(); }
    @Override protected void onResume() { super.onResume(); davanti = true; Blocco.nascondi(this); if (web != null) web.onResume(); if (!copri()) Blocco.dentro(); else if (web != null && Blocco.daSolo()) sblocca(); }
    /** Dopo l'accesso (o l'uscita) gli avvisi si adeguano appena si lascia l'app. */
    @Override protected void onPause() { super.onPause(); Blocco.fuori(); davanti = web != null && web.getTitle() != null && web.getTitle().endsWith("scrivi"); if (web != null) web.onPause(); CookieManager.getInstance().flush(); if (base != null) Avvisi.sveglia(this); Aggiorna.cerca(this, null); }
    @SuppressWarnings("deprecation") @Override public void onBackPressed() { if (web != null && !Blocco.chiuso(this) && guasto.getVisibility() != View.VISIBLE && web.canGoBack()) web.goBack(); else moveTaskToBack(true); }
    @Override protected void onDestroy() { davanti = false; if (web != null) web.destroy(); super.onDestroy(); }
}
