package it.posta.app;

import android.content.*;

/** Dopo un riavvio del telefono o un aggiornamento dell'app gli avvisi ripartono da soli. */
public final class Riavvio extends BroadcastReceiver {
    @Override public void onReceive(Context c, Intent i) {
        String a = i.getAction();
        if (Intent.ACTION_BOOT_COMPLETED.equals(a) || Intent.ACTION_MY_PACKAGE_REPLACED.equals(a) || Avvisi.CONTROLLO.equals(a)) Avvisi.sveglia(c);
    }
}
