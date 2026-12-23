package it.posta.app;

import java.nio.charset.StandardCharsets;
import java.security.*;
import java.security.spec.X509EncodedKeySpec;
import java.util.*;

/** Aggiornamento annunciato dal proprio GitLab. Niente di Android qui dentro: si prova anche sul PC. */
final class Pacchetto {
    String versione, file, sha256; long misura;

    /** Prima riga: firma. Il resto è l'avviso, che si legge solo se la firma è giusta. */
    static String verificato(byte[] b, String chiave) {
        int n = 0;
        while (n < b.length && b[n] != '\n') n++;
        if (n == b.length) return null;
        try {
            Signature s = Signature.getInstance("SHA256withECDSA");
            s.initVerify(KeyFactory.getInstance("EC").generatePublic(new X509EncodedKeySpec(Base64.getDecoder().decode(chiave))));
            s.update(b, n + 1, b.length - n - 1);
            return s.verify(Base64.getDecoder().decode(new String(b, 0, n, StandardCharsets.US_ASCII))) ? new String(b, n + 1, b.length - n - 1, StandardCharsets.UTF_8) : null;
        } catch (GeneralSecurityException | IllegalArgumentException e) { return null; }
    }
    /** "1.2.3" -> numero confrontabile, -1 se non è una versione. */
    static long numero(String v) {
        if (v == null || !v.matches("\\d{1,4}\\.\\d{1,4}\\.\\d{1,4}")) return -1;
        long n = 0;
        for (String x : v.split("\\.")) n = n * 10000 + Integer.parseInt(x);
        return n;
    }
    boolean buono(String attuale) { return numero(versione) > numero(attuale) && numero(attuale) >= 0 && file != null && file.matches("[A-Za-z0-9._-]{1,99}") && sha256 != null && sha256.matches("[0-9a-f]{64}") && misura > 0 && misura < 100L << 20; }
}
