package it.posta.app;
import static org.junit.Assert.*;
import android.app.*;
import android.content.*;
import android.hardware.biometrics.BiometricPrompt;
import android.os.*;
import android.view.*;
import android.widget.*;
import java.util.concurrent.Executor;
import java.time.Duration;
import org.junit.*;
import org.junit.runner.RunWith;
import org.robolectric.*;
import org.robolectric.android.controller.ActivityController;
import org.robolectric.annotation.*;
import org.robolectric.shadows.*;

@RunWith(RobolectricTestRunner.class)
@Config(sdk = {29, 30, 33, 35}, qualifiers = "it", shadows = BloccoTest.Finta.class)
public class BloccoTest {
    /** La richiesta del sistema: si annota chi risponde e decide la prova. */
    @Implements(BiometricPrompt.class) public static class Finta {
        static BiometricPrompt.AuthenticationCallback chi; static int volte;
        @Implementation protected void authenticate(CancellationSignal s, Executor e, BiometricPrompt.AuthenticationCallback c) { chi = c; volte++; }
    }
    Context c;
    static void statico(String n, Object v) throws Exception { var f = Blocco.class.getDeclaredField(n); f.setAccessible(true); f.set(null, v); }
    @Before public void prima() throws Exception {
        c = RuntimeEnvironment.getApplication();
        Finta.volte = 0; Finta.chi = null;
        statico("aperto", false); statico("uscita", 0L); statico("rifiuto", -60_000L); statico("inCorso", null); statico("chiesto", 0L);
        Shadows.shadowOf(c.getSystemService(KeyguardManager.class)).setIsDeviceSecure(true);
        Dati.di(c).edit().putString("indirizzo", "https://posta.example.com").putBoolean("avvisi", false).putBoolean("blocco", true).commit();
        passa(120);
    }
    static void passa(int s) { ShadowSystemClock.advanceBy(Duration.ofSeconds(s)); }
    static View trova(View v, String t) {
        if (v instanceof TextView x && x.getText().toString().equals(t)) return v;
        if (v instanceof ViewGroup g) for (int i = 0; i < g.getChildCount(); i++) { View r = trova(g.getChildAt(i), t); if (r != null) return r; }
        return null;
    }
    static View pagina(View v) { if (v instanceof android.webkit.WebView) return v; if (v instanceof ViewGroup g) for (int i = 0; i < g.getChildCount(); i++) { View r = pagina(g.getChildAt(i)); if (r != null) return r; } return null; }
    static boolean coperta(Activity a) {
        View r = a.getWindow().getDecorView(), s = trova(r, "Posta è bloccata");
        boolean su = ((View) s.getParent()).getVisibility() == View.VISIBLE;
        assertEquals("pagina visibile solo se non coperta", su ? View.INVISIBLE : View.VISIBLE, pagina(r).getVisibility());
        return su;
    }
    static void si() { Finta.chi.onAuthenticationSucceeded(null); }
    static void no() { Finta.chi.onAuthenticationError(BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED, "no"); }
    static void lascia(ActivityController<?> x) { x.pause().stop(); }
    static void torna(ActivityController<?> x) { x.restart().start().resume(); }

    @Test public void apreChiedeERichiudeDopoUnMinuto() {
        var x = Robolectric.buildActivity(MainActivity.class).setup();
        assertTrue(coperta(x.get())); assertEquals(1, Finta.volte);
        si(); assertFalse(coperta(x.get()));
        lascia(x); passa(30); torna(x); assertFalse(coperta(x.get())); assertEquals(1, Finta.volte);
        lascia(x); passa(61); torna(x); assertTrue(coperta(x.get())); assertEquals(2, Finta.volte);
    }
    @Test public void unRifiutoNonApreENonInsiste() {
        var x = Robolectric.buildActivity(MainActivity.class).setup();
        no(); assertTrue(coperta(x.get()));
        lascia(x); torna(x); assertTrue(coperta(x.get())); assertEquals("non richiede da sola subito", 1, Finta.volte);
        trova(x.get().getWindow().getDecorView(), "Sblocca").performClick(); assertEquals(2, Finta.volte);
        var vecchia = Finta.chi;
        trova(x.get().getWindow().getDecorView(), "Sblocca").performClick();
        vecchia.onAuthenticationSucceeded(null); assertTrue("una richiesta sostituita non vale", coperta(x.get()));
        si(); assertFalse(coperta(x.get()));
    }
    @Test public void unaSchermataDelSistemaInMezzoNonRipete() {
        var x = Robolectric.buildActivity(MainActivity.class).setup();
        x.pause(); x.resume(); assertEquals(1, Finta.volte);
        si(); assertFalse(coperta(x.get()));
    }
    @Test public void unMessaggioDaUnAvvisoRestaCoperto() {
        var x = Robolectric.buildActivity(MainActivity.class).setup();
        x.pause(); x.newIntent(new Intent(c, MainActivity.class).putExtra("apri", "/m/1")); x.resume();
        assertTrue(coperta(x.get()));
        x.newIntent(new Intent(c, MainActivity.class).setAction("it.posta.app.NUOVO"));
        assertTrue("anche la pagina ricreata", coperta(x.get()));
    }
    @Test public void spentoOSenzaBloccoSchermoNonChiede() {
        Dati.di(c).edit().putBoolean("blocco", false).commit();
        assertFalse(coperta(Robolectric.buildActivity(MainActivity.class).setup().get()));
        Dati.di(c).edit().putBoolean("blocco", true).commit();
        Shadows.shadowOf(c.getSystemService(KeyguardManager.class)).setIsDeviceSecure(false);
        assertFalse(coperta(Robolectric.buildActivity(MainActivity.class).setup().get()));
        assertEquals(0, Finta.volte);
    }
    @Test public void leImpostazioniSiProteggono() {
        var x = Robolectric.buildActivity(Impostazioni.class).setup();
        View t = trova(x.get().getWindow().getDecorView(), "Impostazioni di Posta");
        assertFalse(visibile(t)); assertEquals(1, Finta.volte);
        x.pause().resume(); assertFalse("attende la risposta", x.get().isFinishing());
        no(); assertTrue(x.get().isFinishing());
        passa(5);
        x = Robolectric.buildActivity(Impostazioni.class).setup();
        si(); assertTrue(visibile(trova(x.get().getWindow().getDecorView(), "Impostazioni di Posta")));
    }
    static boolean visibile(View v) { for (; ; ) { if (v.getVisibility() != View.VISIBLE) return false; if (!(v.getParent() instanceof View p)) return true; v = p; } }
    @Test public void lInterruttoreCambiaSoloDopoLaVerifica() {
        Dati.di(c).edit().putBoolean("blocco", false).commit();
        var x = Robolectric.buildActivity(Impostazioni.class).setup();
        Switch s = (Switch) trova(x.get().getWindow().getDecorView(), "Chiedi impronta o volto per aprire Posta");
        s.performClick(); assertFalse(Dati.blocco(c)); no(); assertFalse(Dati.blocco(c));
        s = (Switch) trova(x.get().getWindow().getDecorView(), "Chiedi impronta o volto per aprire Posta"); assertFalse(s.isChecked());
        s.performClick(); si(); assertTrue(Dati.blocco(c));
        s = (Switch) trova(x.get().getWindow().getDecorView(), "Chiedi impronta o volto per aprire Posta"); assertTrue(s.isChecked());
        s.performClick(); assertTrue("spegnerlo chiede", Dati.blocco(c)); no(); assertTrue(Dati.blocco(c));
        if (Build.VERSION.SDK_INT < 33) assertTrue((x.get().getWindow().getAttributes().flags & WindowManager.LayoutParams.FLAG_SECURE) != 0);
    }
    @Test public void primoAvvioSenzaServer() {
        Dati.di(c).edit().clear().commit();
        var x = Robolectric.buildActivity(MainActivity.class).create(); assertTrue(x.get().isFinishing());
        Robolectric.buildActivity(Impostazioni.class).setup();
    }
}
