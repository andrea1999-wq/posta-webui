package it.posta.app;

import android.content.Context;
import android.os.LocaleList;
import java.util.*;
import java.util.regex.*;

/** Le lingue dell'app. L'italiano sta nel codice e fa da chiave; android/prove/ProvaTesti.java controlla che non manchi niente. */
final class Testi {
    private Testi() {}
    private static final List<String> LINGUE = List.of("it", "en", "de");
    /** Italiano, inglese, tedesco. */
    static final String[][] TUTTI = {
        {"Collegamento al server", "Connection to the server", "Verbindung zum Server"},
        {"Tiene attivi gli avvisi. Si può nascondere: gli avvisi arrivano lo stesso.", "Keeps notifications working. You can hide it: notifications still arrive.", "Hält die Benachrichtigungen aktiv. Kann ausgeblendet werden: Benachrichtigungen kommen trotzdem an."},
        {"Posta nuova", "New mail", "Neue E-Mails"},
        {"Nuova posta", "New mail", "Neue E-Mail"},
        {"Mi collego…", "Connecting…", "Verbinde…"},
        {"Server non raggiungibile, riprovo da sola", "Server unreachable, trying again on my own", "Server nicht erreichbar, ich versuche es weiter"},
        {"Apri Posta ed entra per ricevere gli avvisi", "Open Posta and sign in to get notifications", "Öffne Posta und melde dich an, um Benachrichtigungen zu erhalten"},
        {"Collegata al tuo server", "Connected to your server", "Mit deinem Server verbunden"},
        {"Avvisi attivi", "Notifications on", "Benachrichtigungen aktiv"},
        {"Impostazioni", "Settings", "Einstellungen"},
        {"A questo indirizzo risponde qualcosa che non è Posta.", "Something other than Posta answers at this address.", "Unter dieser Adresse antwortet etwas, das nicht Posta ist."},
        {"Il server non accetta il collegamento cifrato.", "The server doesn’t accept the encrypted connection.", "Der Server nimmt die verschlüsselte Verbindung nicht an."},
        {"Il certificato è cambiato rispetto a quello che hai confermato. Riprova da capo e confronta l'impronta.", "The certificate is different from the one you confirmed. Start again and compare the fingerprint.", "Das Zertifikat ist nicht mehr das, das du bestätigt hast. Fang noch einmal an und vergleiche den Fingerabdruck."},
        {"Il certificato del server non è leggibile.", "The server’s certificate can’t be read.", "Das Zertifikat des Servers ist nicht lesbar."},
        {"Il server non risponde. Controlla l'indirizzo e, se serve, che la VPN sia accesa.", "The server isn’t responding. Check the address and, if you need it, that the VPN is on.", "Der Server antwortet nicht. Prüfe die Adresse und, falls nötig, ob das VPN eingeschaltet ist."},
        {"Questa versione non si aggiorna da sola.", "This version doesn’t update itself.", "Diese Version aktualisiert sich nicht von selbst."},
        {"Sto già cercando.", "Already checking.", "Ich suche schon."},
        {"Non riesco a cercare aggiornamenti: servono la rete di casa o la VPN.", "Can’t check for updates: the home network or the VPN is needed.", "Die Suche nach Updates klappt nicht: Dafür braucht es das Heimnetz oder das VPN."},
        {"Hai già la versione più recente.", "You already have the latest version.", "Du hast schon die neueste Version."},
        {"Installo la versione {0}…", "Installing version {0}…", "Installiere Version {0}…"},
        {"Aggiornamenti", "Updates", "Updates"},
        {"Aggiornamento di Posta", "Posta update", "Posta-Update"},
        {"La versione {0} è pronta: tocca per installarla.", "Version {0} is ready: tap to install it.", "Version {0} ist bereit: Tippe, um sie zu installieren."},
        {"Il server non risponde", "The server isn’t responding", "Der Server antwortet nicht"},
        {"Controlla la rete e, se serve, che la VPN sia accesa.", "Check your network and, if you need it, that the VPN is on.", "Prüfe das Netz und, falls nötig, ob das VPN eingeschaltet ist."},
        {"Riprova", "Try again", "Noch einmal versuchen"},
        {"Cambia server", "Change server", "Server ändern"},
        {"Posta è bloccata", "Posta is locked", "Posta ist gesperrt"},
        {"Sblocca", "Unlock", "Entsperren"},
        {"Apri Posta", "Open Posta", "Posta öffnen"},
        {"Cerco aggiornamenti…", "Checking for updates…", "Suche nach Updates…"},
        {"Nessuna app per aprire questo collegamento", "No app can open this link", "Keine App kann diesen Link öffnen"},
        {"Il certificato del server non è quello confermato: collegamento bloccato", "The server’s certificate isn’t the one you confirmed: connection blocked", "Das Zertifikat des Servers ist nicht das bestätigte: Verbindung blockiert"},
        {"Non posso scaricare questo file", "I can’t download this file", "Diese Datei kann ich nicht herunterladen"},
        {"Scarico {0}", "Downloading {0}", "Lade {0} herunter"},
        {"Non sono riuscita a scaricare {0}", "Couldn’t download {0}", "{0} konnte nicht heruntergeladen werden"},
        {"{0} è in Download", "{0} is in Downloads", "{0} liegt in „Downloads“"},
        {"Scaricato", "Downloaded", "Heruntergeladen"},
        {"{0} è nella cartella Download.", "{0} is in the Downloads folder.", "{0} liegt im Ordner „Downloads“."},
        {"Chiudi", "Close", "Schließen"},
        {"Apri", "Open", "Öffnen"},
        {"Nessuna app per aprire questo file", "No app can open this file", "Keine App kann diese Datei öffnen"},
        {"Collega il tuo server", "Connect your server", "Verbinde deinen Server"},
        {"Impostazioni di Posta", "Posta settings", "Posta-Einstellungen"},
        {"Indirizzo di Posta", "Posta address", "Adresse von Posta"},
        {"È lo stesso indirizzo che apriresti nel browser.", "It’s the same address you would open in the browser.", "Es ist dieselbe Adresse, die du im Browser öffnen würdest."},
        {"Riconosci questo server?", "Do you recognise this server?", "Erkennst du diesen Server?"},
        {"Il suo certificato è fatto in casa, quindi non lo garantisce nessuno. Confronta l'impronta con quella del server: se è diversa, qualcuno potrebbe essere in mezzo.", "Its certificate is home-made, so nobody vouches for it. Compare the fingerprint with the server’s: if it’s different, someone could be in the middle.", "Sein Zertifikat ist selbst erstellt, also bürgt niemand dafür. Vergleiche den Fingerabdruck mit dem des Servers: Ist er anders, könnte jemand dazwischen sitzen."},
        {"Se lo accetti, Posta si collegherà solo a chi ha questo certificato.", "If you accept it, Posta will only connect to whoever has this certificate.", "Wenn du es akzeptierst, verbindet sich Posta nur mit dem, der dieses Zertifikat hat."},
        {"Collega", "Connect", "Verbinden"},
        {"È il mio server, collega", "It’s my server, connect", "Das ist mein Server, verbinden"},
        {"Cerca aggiornamenti", "Check for updates", "Nach Updates suchen"},
        {"Cerco…", "Checking…", "Suche…"},
        {"Indirizzo non valido: deve iniziare con https://", "Invalid address: it must start with https://", "Ungültige Adresse: Sie muss mit https:// beginnen"},
        {"Per chiedere l'impronta o il volto quando si apre Posta, il telefono deve avere un blocco schermo.", "To ask for your fingerprint or face when Posta opens, the phone needs a screen lock.", "Damit Posta beim Öffnen nach Fingerabdruck oder Gesicht fragt, braucht das Handy eine Displaysperre."},
        {"Imposta il blocco schermo", "Set up a screen lock", "Displaysperre einrichten"},
        {"Chiedi impronta o volto per aprire Posta", "Ask for fingerprint or face to open Posta", "Fingerabdruck oder Gesicht zum Öffnen von Posta verlangen"},
        {"Attiva il blocco di Posta", "Turn on Posta’s lock", "Posta-Sperre einschalten"},
        {"Togli il blocco di Posta", "Turn off Posta’s lock", "Posta-Sperre ausschalten"},
        {"All'apertura e dopo un minuto che non la usi. Va bene anche il PIN del telefono. Le notifiche mostrano comunque chi scrive: cosa si vede lo scegli nelle impostazioni di Posta.", "When it opens and after a minute without using it. The phone’s PIN works too. Notifications still show who is writing: you choose what they show in Posta’s settings.", "Beim Öffnen und wenn du sie eine Minute nicht benutzt. Die PIN des Handys geht auch. Benachrichtigungen zeigen trotzdem, wer schreibt: Was zu sehen ist, wählst du in den Einstellungen von Posta."},
        {"Avvisami della posta nuova", "Notify me about new mail", "Bei neuen E-Mails benachrichtigen"},
        {"L'app resta collegata al tuo server: gli avvisi non passano da Google.", "The app stays connected to your server: notifications don’t go through Google.", "Die App bleibt mit deinem Server verbunden: Benachrichtigungen laufen nicht über Google."},
        {"Per questo Android mostra sempre la notifica “Avvisi attivi”. Puoi spegnere solo quella: la posta nuova continua ad arrivare.", "That’s why Android always shows the “Notifications on” notification. You can turn off just that one: new mail keeps arriving.", "Deshalb zeigt Android immer die Benachrichtigung „Benachrichtigungen aktiv“. Du kannst nur diese ausschalten: Neue E-Mails kommen weiter an."},
        {"Nascondi la notifica fissa", "Hide the permanent notification", "Dauerhafte Benachrichtigung ausblenden"},
        {"Permetti le notifiche", "Allow notifications", "Benachrichtigungen erlauben"},
        {"A telefono fermo Android può sospendere il collegamento e gli avvisi arriverebbero in ritardo.", "When the phone is idle, Android may suspend the connection and notifications would arrive late.", "Wenn das Handy ruht, kann Android die Verbindung anhalten, und Benachrichtigungen kämen verspätet an."},
        {"Lascia attivi gli avvisi a telefono fermo", "Keep notifications on when the phone is idle", "Benachrichtigungen auch im Ruhezustand aktiv lassen"},
    };
    private static final Map<String, String[]> PER_CHIAVE = new HashMap<>();
    static { for (String[] t : TUTTI) PER_CHIAVE.put(t[0], t); }
    private static final Pattern POSTO = Pattern.compile("\\{(\\d)\\}");

    /** Mette i valori al posto di {0}, {1}…, senza rileggere quello che contengono. */
    static String nella(String lingua, String chiave, Object... valori) {
        String[] t = PER_CHIAVE.get(chiave);
        Matcher m = POSTO.matcher(t == null ? chiave : t[Math.max(0, LINGUE.indexOf(lingua))]);
        StringBuffer o = new StringBuffer();
        while (m.find()) { int n = m.group(1).charAt(0) - '0'; m.appendReplacement(o, Matcher.quoteReplacement(n < valori.length ? String.valueOf(valori[n]) : m.group())); }
        return m.appendTail(o).toString();
    }
    static String di(Context c, String chiave, Object... valori) { return nella(lingua(c), chiave, valori); }
    /** Quella scelta in Posta, altrimenti la prima del telefono che l'app conosce, altrimenti l'inglese. */
    private static String lingua(Context c) {
        String s = Dati.di(c).getString("lingua", null);
        if (s != null) return s;
        LocaleList l = LocaleList.getDefault();
        for (int i = 0; i < l.size(); i++) if (LINGUE.contains(l.get(i).getLanguage())) return l.get(i).getLanguage();
        return "en";
    }
    static String scelta(String biscotti) {
        if (biscotti != null) for (String x : biscotti.split(";")) if (x.trim().startsWith("posta_lingua=") && LINGUE.contains(x.trim().substring(13))) return x.trim().substring(13);
        return null;
    }
    /** La lingua si sceglie nelle impostazioni di Posta, che la lascia in un biscotto. Vero se è cambiata. */
    static boolean segui(Context c, String biscotti) {
        String prima = lingua(c), s = scelta(biscotti);
        Dati.di(c).edit().putString("lingua", s).apply();
        return !lingua(c).equals(prima);
    }
}
