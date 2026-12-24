package it.posta.app;

import android.app.*;
import android.content.*;
import android.content.pm.ServiceInfo;
import android.net.*;
import android.os.*;
import android.text.*;
import android.text.style.StyleSpan;
import android.util.Log;
import java.io.IOException;
import javax.net.ssl.HttpsURLConnection;
import org.json.*;

/** Resta collegata al server e mostra gli avvisi di posta nuova, senza passare dai servizi di Google. */
public final class Avvisi extends Service {
    static final String CANALE_STATO = "collegamento", CONTROLLO = "it.posta.app.CONTROLLO";
    private static final String STATO = CANALE_STATO, POSTA = "posta";
    private static final int N_STATO = 1, N_POSTA = 2;
    /** Ogni quanti secondi il server manda un segno di vita: più è raro, meno la radio si sveglia. */
    private static final int BATTITO = 240;
    private static final int SILENZIO = (BATTITO + 40) * 1000;
    private volatile boolean vivo;
    private volatile HttpsURLConnection corrente;
    private volatile long ultimoSegno;
    private final Object attesa = new Object();
    private boolean sveglio;
    private Thread filo;
    private ConnectivityManager.NetworkCallback rete;
    private PowerManager.WakeLock blocco;
    /** In italiano: si traduce quando si mostra, così segue la lingua se cambia. */
    private String detto = "Mi collego…";

    /** Accende, spegne o ricollega secondo le impostazioni. */
    static void sveglia(Context c) {
        Intent i = new Intent(c, Avvisi.class);
        if (Dati.base(c) == null || !Dati.avvisi(c)) { c.stopService(i); return; }
        // Da spento e sullo sfondo Android può rifiutare: ripartirà alla prossima apertura.
        try { c.startForegroundService(i); } catch (RuntimeException e) { Log.w("Posta", "avvisi non avviati: " + e); }
    }
    static void canali(Context c) {
        NotificationManager n = c.getSystemService(NotificationManager.class);
        NotificationChannel s = new NotificationChannel(STATO, Testi.di(c, "Collegamento al server"), NotificationManager.IMPORTANCE_MIN);
        s.setDescription(Testi.di(c, "Tiene attivi gli avvisi. Si può nascondere: gli avvisi arrivano lo stesso."));
        s.setShowBadge(false);
        NotificationChannel p = new NotificationChannel(POSTA, Testi.di(c, "Posta nuova"), NotificationManager.IMPORTANCE_HIGH);
        p.setLockscreenVisibility(Notification.VISIBILITY_PRIVATE);
        n.createNotificationChannel(s);
        n.createNotificationChannel(p);
    }

    @Override public IBinder onBind(Intent i) { return null; }
    @Override public void onCreate() {
        super.onCreate();
        canali(this);
        blocco = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Posta:avvisi");
        blocco.setReferenceCounted(false);
        rete = new ConnectivityManager.NetworkCallback() {
            private Network prima;
            // Wi-Fi, dati o VPN: il collegamento di prima non vale più.
            @Override public void onAvailable(Network n) { if (!n.equals(prima)) { prima = n; ricollega(); } }
        };
        getSystemService(ConnectivityManager.class).registerDefaultNetworkCallback(rete);
    }
    @Override public int onStartCommand(Intent i, int f, int id) {
        Notification n = stato(detto);
        if (Build.VERSION.SDK_INT >= 34) startForeground(N_STATO, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE); else startForeground(N_STATO, n);
        if (!vivo) { vivo = true; filo = new Thread(this::gira, "avvisi"); filo.start(); }
        else if (corrente == null || SystemClock.elapsedRealtime() - ultimoSegno > SILENZIO) ricollega();
        // Se il telefono dorme profondamente il filo può restare fermo: ogni tanto si controlla.
        getSystemService(AlarmManager.class).setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + 15 * 60_000, controllo());
        Aggiorna.cerca(this, null);
        return START_STICKY;
    }
    private PendingIntent controllo() { return PendingIntent.getBroadcast(this, 0, new Intent(this, Riavvio.class).setAction(CONTROLLO), PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT); }
    @Override public void onDestroy() {
        vivo = false;
        getSystemService(AlarmManager.class).cancel(controllo());
        getSystemService(ConnectivityManager.class).unregisterNetworkCallback(rete);
        ricollega();
        if (blocco.isHeld()) blocco.release();
        super.onDestroy();
    }
    private void ricollega() {
        HttpsURLConnection c = corrente;
        // Chiudere un collegamento usa la rete: mai sul filo dell'interfaccia.
        if (c != null) new Thread(c::disconnect).start();
        synchronized (attesa) { sveglio = true; attesa.notifyAll(); }
    }

    private void gira() {
        long pausa = 2000;
        while (vivo) {
            synchronized (attesa) { sveglio = false; }
            blocco.acquire(40_000);
            long inizio = SystemClock.elapsedRealtime();
            boolean accesso = true;
            try { accesso = ascolta(); } catch (IOException | java.security.GeneralSecurityException | RuntimeException e) { Log.i("Posta", "collegamento interrotto: " + e.getClass().getSimpleName()); }
            corrente = null;
            if (!vivo) break;
            pausa = !accesso ? 10 * 60_000 : SystemClock.elapsedRealtime() - inizio > 60_000 ? 2000 : Math.min(pausa * 2, 5 * 60_000);
            if (accesso) di("Server non raggiungibile, riprovo da sola"); else di("Apri Posta ed entra per ricevere gli avvisi");
            if (blocco.isHeld()) blocco.release();
            synchronized (attesa) { long fine = SystemClock.elapsedRealtime() + pausa; try { for (long r; vivo && !sveglio && (r = fine - SystemClock.elapsedRealtime()) > 0; ) attesa.wait(r); } catch (InterruptedException e) { return; } }
        }
    }
    /** Falso se non si è entrati. */
    private boolean ascolta() throws IOException, java.security.GeneralSecurityException {
        String base = Dati.base(this), b = base == null ? null : Dati.biscotto(base);
        if (b == null) return false;
        long da = Dati.ultimo(this);
        HttpsURLConnection c = Rete.apri(base + "/api/notifications?battito=" + BATTITO + (da > 0 ? "&da=" + da : ""), new Rete.Controllo(Dati.chiave(this)));
        corrente = c;
        try {
            c.setReadTimeout(SILENZIO);
            c.setRequestProperty("Cookie", b);
            c.setRequestProperty("X-Posta", "1");
            c.setRequestProperty("Accept-Encoding", "identity");
            c.setRequestProperty("User-Agent", "Android PostaApp/" + Dati.versione(this));
            int s = c.getResponseCode();
            if (s == 401) return false;
            if (s != 200) throw new IOException("HTTP " + s);
            Rete.eventi(c.getInputStream(), new Rete.Ascolto() {
                public void vivo() { ultimoSegno = SystemClock.elapsedRealtime(); }
                public void evento(String nome, String dati) {
                    if (nome.equals("pronto")) { if (Dati.ultimo(Avvisi.this) == 0) Dati.ultimo(Avvisi.this, Long.parseLong(dati)); di("Collegata al tuo server"); if (blocco.isHeld()) blocco.release(); }
                    if (nome.equals("avviso")) { blocco.acquire(10_000); try { arriva(new JSONObject(dati)); } catch (JSONException e) { Log.w("Posta", "avviso illeggibile"); } }
                }
            });
        } finally { c.disconnect(); }
        return true;
    }

    private void arriva(JSONObject v) throws JSONException {
        // Si segna prima di mostrarlo: meglio perderne uno in un guasto che ripeterlo all'infinito.
        Dati.ultimo(this, v.getLong("id"));
        JSONObject d = v.getJSONObject("data");
        NotificationManager n = getSystemService(NotificationManager.class);
        if (d.optString("type").equals("clear")) {
            JSONArray t = d.optJSONArray("tags");
            for (int i = 0; t != null && i < t.length(); i++) n.cancel(t.getString(i), N_POSTA);
            return;
        }
        String tag = d.optString("tag", "posta"), url = Rete.percorso(d.optString("url", "/")), corpo = d.optString("body");
        // Con l'anteprima la prima riga è l'oggetto: in grassetto si distingue dal testo.
        SpannableString testo = new SpannableString(corpo);
        int riga = corpo.indexOf('\n');
        if (d.optBoolean("preview") && riga > 0) testo.setSpan(new StyleSpan(android.graphics.Typeface.BOLD), 0, riga, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        Intent i = new Intent(this, MainActivity.class).setAction("it.posta.app.APRI").setData(Uri.fromParts("posta", tag, null)).putExtra("apri", url == null ? "/" : url);
        PendingIntent p = PendingIntent.getActivity(this, 0, i, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT);
        Notification coperta = new Notification.Builder(this, POSTA).setSmallIcon(R.drawable.segno).setColor(0xFF0A64F0).setContentTitle(Testi.di(this, "Posta nuova")).build();
        n.notify(tag, N_POSTA, new Notification.Builder(this, POSTA).setSmallIcon(R.drawable.segno).setColor(0xFF0A64F0).setContentTitle(d.optString("title", Testi.di(this, "Nuova posta"))).setContentText(testo)
            .setStyle(new Notification.BigTextStyle().bigText(testo)).setCategory(Notification.CATEGORY_EMAIL).setContentIntent(p).setAutoCancel(true).setNumber(Math.max(1, d.optInt("badge"))).setPublicVersion(coperta).build());
    }
    private void di(String t) { if (!t.equals(detto) && vivo) { detto = t; getSystemService(NotificationManager.class).notify(N_STATO, stato(t)); } }
    private Notification stato(String t) {
        PendingIntent p = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
        PendingIntent s = PendingIntent.getActivity(this, 1, new Intent(this, Impostazioni.class), PendingIntent.FLAG_IMMUTABLE);
        return new Notification.Builder(this, STATO).setSmallIcon(R.drawable.segno).setColor(0xFF0A64F0).setContentTitle(Testi.di(this, "Avvisi attivi")).setContentText(Testi.di(this, t)).setContentIntent(p).setOngoing(true).setShowWhen(false)
            .addAction(new Notification.Action.Builder(null, Testi.di(this, "Impostazioni"), s).build()).build();
    }
}
