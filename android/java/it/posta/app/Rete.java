package it.posta.app;

import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.*;
import java.security.cert.*;
import java.util.*;
import javax.net.ssl.*;

/**
 * Collegamento al server di Posta. Un certificato fatto in casa si accetta solo dopo che l'utente ne ha visto
 * l'impronta, e da allora valgono quella chiave o un certificato normale. Niente di Android qui dentro: si prova anche sul PC.
 */
final class Rete {
    private Rete() {}

    /** "posta.example.com:8443/x" -> https://posta.example.com:8443 ; null se non va bene. Mai senza cifratura. */
    static String indirizzo(String s) {
        s = s.trim();
        try {
            URI u = new URI(s.contains("://") ? s : "https://" + s);
            String h = u.getHost();
            if (!"https".equalsIgnoreCase(u.getScheme()) || h == null || h.isEmpty() || u.getRawUserInfo() != null || u.getPort() > 65535) return null;
            return "https://" + h.toLowerCase(Locale.ROOT) + (u.getPort() > 0 && u.getPort() != 443 ? ":" + u.getPort() : "");
        } catch (URISyntaxException e) { return null; }
    }
    /** Vero se l'indirizzo è del nostro server: confronto esatto di protocollo, nome e porta. */
    static boolean nostro(String url, String base) { return base != null && url != null && base.equals(url.contains("://") ? indirizzo(url) : null); }
    /** Percorso interno sicuro, oppure null: "//altro.it" sarebbe un altro sito. */
    static String percorso(String p) { return p != null && p.length() < 20000 && p.startsWith("/") && !p.startsWith("//") && !p.startsWith("/\\") ? p : null; }

    private static byte[] sha256(byte[] b) { try { return MessageDigest.getInstance("SHA-256").digest(b); } catch (NoSuchAlgorithmException e) { throw new IllegalStateException(e); } }
    static String chiaveDi(X509Certificate c) { return Base64.getEncoder().encodeToString(sha256(c.getPublicKey().getEncoded())); }
    static String improntaDi(X509Certificate c) throws CertificateException {
        StringBuilder s = new StringBuilder();
        for (byte b : sha256(c.getEncoded())) s.append(s.length() > 0 ? ":" : "").append(String.format("%02X", b));
        return s.toString();
    }

    /** Accetta la chiave confermata; per tutto il resto valgono le autorità del sistema. */
    static final class Controllo implements X509TrustManager {
        final String chiave; volatile X509Certificate visto; private final X509TrustManager normale;
        Controllo(String chiave) throws GeneralSecurityException {
            this.chiave = chiave;
            TrustManagerFactory f = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm());
            f.init((KeyStore) null);
            X509TrustManager t = null;
            for (TrustManager x : f.getTrustManagers()) if (x instanceof X509TrustManager) t = (X509TrustManager) x;
            normale = Objects.requireNonNull(t);
        }
        public void checkServerTrusted(X509Certificate[] c, String tipo) throws CertificateException {
            if (c == null || c.length == 0) throw new CertificateException("nessun certificato");
            visto = c[0];
            if (chiave == null || !chiave.equals(chiaveDi(c[0]))) normale.checkServerTrusted(c, tipo);
        }
        public void checkClientTrusted(X509Certificate[] c, String tipo) throws CertificateException { throw new CertificateException("non previsto"); }
        public X509Certificate[] getAcceptedIssuers() { return normale.getAcceptedIssuers(); }
    }
    static HttpsURLConnection apri(String url, Controllo k) throws IOException, GeneralSecurityException {
        SSLContext x = SSLContext.getInstance("TLS");
        x.init(null, new TrustManager[] { k }, null);
        HttpsURLConnection c = (HttpsURLConnection) new URL(url).openConnection();
        c.setSSLSocketFactory(x.getSocketFactory());
        // Il nome conta per i certificati normali; per quello confermato conta la chiave.
        HostnameVerifier di_serie = HttpsURLConnection.getDefaultHostnameVerifier();
        c.setHostnameVerifier((nome, s) -> {
            try { if (k.chiave != null && k.chiave.equals(chiaveDi((X509Certificate) s.getPeerCertificates()[0]))) return true; } catch (SSLPeerUnverifiedException e) { return false; }
            return di_serie.verify(nome, s);
        });
        c.setInstanceFollowRedirects(false);
        c.setUseCaches(false);
        c.setConnectTimeout(15000);
        c.setReadTimeout(20000);
        return c;
    }

    /** `errore` è in italiano: lo traduce chi lo mostra. */
    static final class Esito { boolean ok; String errore, impronta, chiave; }
    /** Prova il server senza mandare nulla di segreto: va bene, oppure c'è un certificato da confermare, oppure un errore. */
    static Esito prova(String base, String chiave) {
        Esito e = new Esito();
        Controllo k = null;
        try {
            k = new Controllo(chiave);
            HttpsURLConnection c = apri(base + "/auth/methods", k);
            try {
                String t = c.getResponseCode() == 200 ? leggi(c.getInputStream(), 65536) : "";
                e.ok = t.contains("\"password\":") && t.contains("\"registration\":");
                if (!e.ok) e.errore = "A questo indirizzo risponde qualcosa che non è Posta.";
            } finally { c.disconnect(); }
        } catch (SSLException x) {
            if (k == null || k.visto == null) e.errore = "Il server non accetta il collegamento cifrato.";
            else if (chiave != null) e.errore = "Il certificato è cambiato rispetto a quello che hai confermato. Riprova da capo e confronta l'impronta.";
            else try { e.impronta = improntaDi(k.visto); e.chiave = chiaveDi(k.visto); } catch (CertificateException y) { e.errore = "Il certificato del server non è leggibile."; }
        } catch (IOException | GeneralSecurityException x) { e.errore = "Il server non risponde. Controlla l'indirizzo e, se serve, che la VPN sia accesa."; }
        return e;
    }
    static String leggi(InputStream i, int max) throws IOException {
        ByteArrayOutputStream o = new ByteArrayOutputStream();
        byte[] b = new byte[8192];
        for (int n; (n = i.read(b)) > 0 && o.size() < max; ) o.write(b, 0, n);
        return o.toString("UTF-8");
    }

    interface Ascolto { void evento(String nome, String dati); void vivo(); }
    /** Legge "text/event-stream" finché il collegamento resta aperto. */
    static void eventi(InputStream i, Ascolto a) throws IOException {
        BufferedReader r = new BufferedReader(new InputStreamReader(i, StandardCharsets.UTF_8));
        String nome = ""; StringBuilder dati = new StringBuilder();
        for (String l; (l = r.readLine()) != null; ) {
            a.vivo();
            if (l.isEmpty()) { if (!nome.isEmpty()) a.evento(nome, dati.toString()); nome = ""; dati.setLength(0); }
            else if (l.startsWith("event:")) nome = l.substring(6).trim();
            else if (l.startsWith("data:") && dati.length() < 262144) dati.append(l.startsWith("data: ") ? l.substring(6) : l.substring(5));
        }
    }
}
