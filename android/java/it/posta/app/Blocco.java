package it.posta.app;

import android.app.*;
import android.content.*;
import android.hardware.biometrics.*;
import android.os.*;
import android.view.WindowManager;

/**
 * Il blocco dell'app: impronta, volto o PIN del telefono all'apertura e dopo un minuto che non la si usa.
 * Protegge dalla mano di chi ha il telefono già sbloccato; i dati li protegge la cifratura del telefono.
 */
final class Blocco {
    private Blocco() {}
    static final long PAUSA = 60_000;
    /** Vale finché vive il processo: riavviata l'app, si parte chiusi. */
    private static volatile boolean aperto;
    private static volatile long uscita, chiesto, rifiuto = -PAUSA;
    private static CancellationSignal inCorso;

    /** Senza un blocco schermo non c'è niente con cui verificare. Per toglierlo serve il PIN, quindi non è una scappatoia. */
    static boolean possibile(Context c) { return c.getSystemService(KeyguardManager.class).isDeviceSecure(); }
    static boolean chiuso(Context c) {
        if (!Dati.blocco(c) || !possibile(c)) return false;
        if (aperto && uscita > 0 && SystemClock.elapsedRealtime() - uscita > PAUSA) aperto = false;
        return !aperto;
    }
    /** Una schermata dell'app è davanti e aperta: il conto dell'assenza riparte da quando la si lascia. */
    static void dentro() { if (aperto) uscita = 0; }
    static void fuori() { if (aperto) uscita = SystemClock.elapsedRealtime(); }
    /** La richiesta del sistema è aperta. Se non risponde per un minuto si considera persa. */
    static boolean inAttesa() { return inCorso != null && SystemClock.elapsedRealtime() - chiesto < PAUSA; }
    /** Dopo un rifiuto non si richiede subito da soli: resta il pulsante. */
    static boolean daSolo() { return !inAttesa() && SystemClock.elapsedRealtime() - rifiuto > 2000; }

    /** Mai il contenuto della posta fra le app recenti. */
    static void nascondi(Activity a) {
        boolean si = Dati.blocco(a);
        if (Build.VERSION.SDK_INT >= 33) a.setRecentsScreenshotEnabled(!si);
        else if (si) a.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE); else a.getWindow().clearFlags(WindowManager.LayoutParams.FLAG_SECURE);
    }
    @SuppressWarnings("deprecation")
    static void chiedi(Activity a, String titolo, Runnable si, Runnable no) {
        if (inCorso != null) inCorso.cancel();
        CancellationSignal s = inCorso = new CancellationSignal();
        chiesto = SystemClock.elapsedRealtime();
        BiometricPrompt.Builder b = new BiometricPrompt.Builder(a).setTitle(titolo).setConfirmationRequired(false);
        if (Build.VERSION.SDK_INT >= 30) b.setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_WEAK | BiometricManager.Authenticators.DEVICE_CREDENTIAL); else b.setDeviceCredentialAllowed(true);
        b.build().authenticate(s, a.getMainExecutor(), new BiometricPrompt.AuthenticationCallback() {
            @Override public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult r) {
                // Una richiesta già sostituita da un'altra non conta.
                if (inCorso != s) return;
                inCorso = null; aperto = true; uscita = 0;
                if (!a.isDestroyed()) si.run();
            }
            @Override public void onAuthenticationError(int codice, CharSequence m) {
                if (inCorso != s) return;
                inCorso = null; rifiuto = SystemClock.elapsedRealtime();
                if (!a.isDestroyed()) no.run();
            }
        });
    }
}
