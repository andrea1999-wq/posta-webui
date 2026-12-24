package it.posta.app;

import android.app.*;
import android.content.*;
import android.content.pm.PackageInstaller;
import android.os.*;
import android.util.Log;
import java.io.*;
import java.security.*;
import java.util.concurrent.atomic.AtomicBoolean;
import javax.net.ssl.HttpsURLConnection;
import org.json.*;

/**
 * Aggiornamenti dal proprio GitLab: se non si raggiunge (fuori casa, senza VPN) non succede nulla.
 * Vale solo ciò che è firmato con la nostra chiave; poi Android controlla anche la firma dell'app.
 * La prima volta Android chiede conferma, da allora si aggiorna da sola quando non la si sta usando.
 */
public final class Aggiorna extends BroadcastReceiver {
    private static final String ESITO = "it.posta.app.INSTALLATO", CANALE = "aggiornamenti";
    private static final int N = 3;
    private static final long IN_CASA = 29 * 60_000L, FUORI = 14 * 60_000L;
    private static final AtomicBoolean gira = new AtomicBoolean();
    private static volatile long prossima;

    /** Si può chiamare spesso: cerca solo quando è ora. `esito` se lo chiede l'utente. */
    static void cerca(Context c, java.util.function.Consumer<String> esito) {
        if (Canale.BASE.isEmpty()) { if (esito != null) esito.accept(Testi.di(c, "Questa versione non si aggiorna da sola.")); return; }
        if (esito == null && (SystemClock.elapsedRealtime() < prossima || MainActivity.davanti)) return;
        if (!gira.compareAndSet(false, true)) { if (esito != null) esito.accept(Testi.di(c, "Sto già cercando.")); return; }
        Context a = c.getApplicationContext();
        new Thread(() -> {
            String t;
            prossima = SystemClock.elapsedRealtime() + FUORI;
            try { t = prova(a, esito != null); }
            catch (IOException | GeneralSecurityException | JSONException | RuntimeException e) { Log.i("Posta", "aggiornamenti: " + e); t = Testi.di(a, "Non riesco a cercare aggiornamenti: servono la rete di casa o la VPN."); }
            finally { gira.set(false); }
            if (esito != null) esito.accept(t);
        }, "aggiornamenti").start();
    }
    private static HttpsURLConnection chiedi(String cosa) throws IOException, GeneralSecurityException {
        HttpsURLConnection h = Rete.apri(Canale.BASE + "/" + cosa, new Rete.Controllo(Canale.TLS));
        h.setConnectTimeout(8000);
        h.setRequestProperty("Deploy-Token", Canale.GETTONE);
        h.setRequestProperty("Accept-Encoding", "identity");
        if (h.getResponseCode() != 200) { int s = h.getResponseCode(); h.disconnect(); throw new IOException("HTTP " + s); }
        return h;
    }
    private static String prova(Context c, boolean chiesto) throws IOException, GeneralSecurityException, JSONException {
        HttpsURLConnection h = chiedi("avviso/1.0.0/ultima.txt");
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        try (InputStream i = h.getInputStream()) { byte[] b = new byte[8192]; for (int n; (n = i.read(b)) > 0; ) { o.write(b, 0, n); if (o.size() > 65536) throw new IOException("avviso troppo lungo"); } } finally { h.disconnect(); }
        String t = Pacchetto.verificato(o.toByteArray(), Canale.FIRMA);
        if (t == null) throw new SecurityException("la firma dell'aggiornamento non è valida");
        JSONObject a = new JSONObject(t), x = a.optJSONObject("android");
        Pacchetto p = new Pacchetto();
        p.versione = a.optString("versione");
        if (x != null) { p.file = x.optString("file"); p.sha256 = x.optString("sha256"); p.misura = x.optLong("misura"); }
        File d = new File(c.getCacheDir(), "aggiornamento");
        if (!p.buono(Dati.versione(c))) { pulisci(d, null); prossima = SystemClock.elapsedRealtime() + IN_CASA; return Testi.di(c, "Hai già la versione più recente."); }
        // Già proposta: non si ripete la domanda a ogni giro, basta l'avviso rimasto o il pulsante nelle impostazioni.
        if (!chiesto && p.versione.equals(Dati.di(c).getString("proposta", null))) { prossima = SystemClock.elapsedRealtime() + IN_CASA; return ""; }
        File f = new File(d, "Posta-" + p.versione + ".apk");
        if (!p.sha256.equals(impronta(f))) {
            pulisci(d, null);
            d.mkdirs();
            h = chiedi("posta/" + p.versione + "/" + p.file);
            h.setReadTimeout(60_000);
            long tot = 0;
            try (InputStream i = h.getInputStream(); OutputStream w = new FileOutputStream(f)) { byte[] b = new byte[65536]; for (int n; (n = i.read(b)) > 0; ) { if ((tot += n) > p.misura) throw new IOException("pacchetto troppo grande"); w.write(b, 0, n); } } finally { h.disconnect(); }
            if (!p.sha256.equals(impronta(f))) { f.delete(); throw new SecurityException("il pacchetto non corrisponde a quello firmato"); }
        }
        if (!chiesto && MainActivity.davanti) return "";
        installa(c, f, p.versione);
        return Testi.di(c, "Installo la versione {0}…", p.versione);
    }
    private static void pulisci(File d, File tranne) { File[] l = d.listFiles(); if (l != null) for (File x : l) if (!x.equals(tranne)) x.delete(); }
    private static String impronta(File f) throws GeneralSecurityException {
        MessageDigest m = MessageDigest.getInstance("SHA-256");
        try (InputStream i = new FileInputStream(f)) { byte[] b = new byte[65536]; for (int n; (n = i.read(b)) > 0; ) m.update(b, 0, n); } catch (IOException e) { return null; }
        StringBuilder s = new StringBuilder();
        for (byte b : m.digest()) s.append(String.format("%02x", b));
        return s.toString();
    }
    private static void installa(Context c, File f, String versione) throws IOException {
        PackageInstaller q = c.getPackageManager().getPackageInstaller();
        for (PackageInstaller.SessionInfo s : q.getMySessions()) try { q.abandonSession(s.getSessionId()); } catch (RuntimeException e) { Log.i("Posta", "sessione: " + e); }
        PackageInstaller.SessionParams p = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
        p.setAppPackageName(c.getPackageName());
        p.setSize(f.length());
        if (Build.VERSION.SDK_INT >= 31) p.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
        int id = q.createSession(p);
        try (PackageInstaller.Session s = q.openSession(id)) {
            try (InputStream i = new FileInputStream(f); OutputStream o = s.openWrite("posta.apk", 0, f.length())) { byte[] b = new byte[65536]; for (int n; (n = i.read(b)) > 0; ) o.write(b, 0, n); s.fsync(o); }
            // Android ci scrive dentro l'esito, quindi dev'essere modificabile; è diretto solo a questa classe.
            Intent i = new Intent(c, Aggiorna.class).setAction(ESITO).putExtra("versione", versione);
            s.commit(PendingIntent.getBroadcast(c, id, i, PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0)).getIntentSender());
        }
    }

    @Override public void onReceive(Context c, Intent i) {
        if (!ESITO.equals(i.getAction())) return;
        int s = i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        if (s == PackageInstaller.STATUS_SUCCESS) return;
        if (s != PackageInstaller.STATUS_PENDING_USER_ACTION) { Log.w("Posta", "aggiornamento non riuscito: " + i.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE)); return; }
        Intent conferma = i.getParcelableExtra(Intent.EXTRA_INTENT);
        if (conferma == null) return;
        Dati.di(c).edit().putString("proposta", i.getStringExtra("versione")).apply();
        conferma.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        if (MainActivity.davanti || Impostazioni.davanti) { try { c.startActivity(conferma); return; } catch (RuntimeException e) { Log.i("Posta", "conferma: " + e); } }
        NotificationManager n = c.getSystemService(NotificationManager.class);
        n.createNotificationChannel(new NotificationChannel(CANALE, Testi.di(c, "Aggiornamenti"), NotificationManager.IMPORTANCE_DEFAULT));
        n.notify(N, new Notification.Builder(c, CANALE).setSmallIcon(R.drawable.segno).setColor(0xFF0A64F0).setContentTitle(Testi.di(c, "Aggiornamento di Posta")).setContentText(Testi.di(c, "La versione {0} è pronta: tocca per installarla.", i.getStringExtra("versione")))
            .setContentIntent(PendingIntent.getActivity(c, N, conferma, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT)).setAutoCancel(true).build());
    }
}
