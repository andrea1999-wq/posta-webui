//! The pages Google asks of whoever registers an app: what Posta is, what it does with data, on what terms.
//! Anyone can see them, without signing in: they don't say whose server it is or who uses it. If what leaves the server changes, they change too, in every language.
use crate::{
    api::App,
    language::{self, Language},
};
use axum::{
    Router,
    http::header,
    response::{Html, IntoResponse},
    routing::get,
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/informazioni", get(|| async { page("Posta", INFORMATION) }))
        .route("/privacy", get(|| async { page(&tr!("Privacy"), PRIVACY) }))
        .route("/condizioni", get(|| async { page(&tr!("Condizioni"), CONDITIONS) }))
}
/// `bodies`: Italian, English, German.
fn page(title: &str, bodies: [&str; 3]) -> impl IntoResponse + use<> {
    let l = language::current();
    let body = match l {
        Language::It => bodies[0],
        Language::En => bodies[1],
        Language::De => bodies[2],
    };
    (
        [(header::VARY, "accept-language, cookie")],
        Html(format!(
            "<!doctype html><html lang=\"{}\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><meta name=\"color-scheme\" content=\"light dark\"><meta name=\"robots\" content=\"noindex\"><title>{title}</title><body style=\"font:17px/1.55 system-ui;max-width:38em;margin:8vh auto;padding:0 1.5em\">{body}<p><a href=\"/informazioni\">Posta</a> · <a href=\"/privacy\">{}</a> · <a href=\"/condizioni\">{}</a></p></body></html>",
            l.short_code(),
            tr!("Privacy"),
            tr!("Condizioni")
        )),
    )
}

const INFORMATION: [&str; 3] = [
    r#"<h1>Posta</h1>
<p>Posta è un programma di posta elettronica che gira su un server privato. Riunisce in un solo posto le caselle di chi la usa: leggere, scrivere, cercare e mettere in ordine i messaggi.</p>
<p>Chi collega una casella Google o Microsoft entra dal loro sito. Posta non vede la password e riceve solo il permesso di leggere, inviare e spostare la posta di quella casella. Chi vuole può collegare anche i calendari di Google: è un permesso a parte, per vedere e cambiare gli eventi. Un altro ancora, sempre a scelta, serve a caricare sul proprio Google Drive o OneDrive i file troppo grandi per una mail.</p>
<p>Questo server è per uso personale: non ci si può iscrivere.</p>"#,
    r#"<h1>Posta</h1>
<p>Posta is an email client running on a private server. It brings its users' mailboxes together in one place: reading, writing, searching and organising messages.</p>
<p>Google and Microsoft mailboxes are connected through their own sign-in pages. Posta never sees the password and only receives permission to read, send and move the mail of that mailbox. Google calendars can be connected too: that is a separate permission, to see and change events. Another optional one is for uploading files too big for a message to your own Google Drive or OneDrive.</p>
<p>This server is for personal use and has no public sign-up.</p>"#,
    r#"<h1>Posta</h1>
<p>Posta ist ein E-Mail-Programm, das auf einem privaten Server läuft. Es bringt die Postfächer seiner Nutzer an einem Ort zusammen: E-Mails lesen, schreiben, suchen und ordnen.</p>
<p>Wer ein Postfach von Google oder Microsoft verbindet, meldet sich auf deren Seite an. Posta sieht das Passwort nicht und erhält nur die Erlaubnis, die E-Mails dieses Postfachs zu lesen, zu senden und zu verschieben. Auf Wunsch lassen sich auch Google-Kalender verbinden: Dafür gibt es eine eigene Erlaubnis, um Termine zu sehen und zu ändern.</p>
<p>Dieser Server ist für den persönlichen Gebrauch: Eine Registrierung ist nicht möglich.</p>"#,
];

const PRIVACY: [&str; 3] = [
    r#"<h1>Privacy</h1>
<h2>Che cosa usa</h2>
<p>I messaggi, le cartelle e l'indirizzo delle caselle che colleghi tu, solo per mostrarteli e per fare quello che chiedi: inviare, spostare, cancellare, cercare, avvisarti della posta nuova. Se colleghi un calendario, anche l'elenco dei tuoi calendari e i loro eventi, per mostrarli e per creare, cambiare o cancellare quelli che dici tu. Se colleghi Google Drive o OneDrive, Posta ci carica solo i file che scegli tu e crea un link di sola lettura per chi riceve la mail: il file passa dal server a pezzi e non ci resta. Con Google il permesso vale solo per i file creati da Posta; Microsoft non ne offre uno così stretto, ma gli altri file Posta non li legge.</p>
<h2>Che cosa conserva</h2>
<p>I messaggi ricevuti restano nella tua casella. Il server ne tiene una copia cifrata, per aprirli e trovarli subito: si aggiorna da sola, perde quello che cancelli dalla casella e sparisce quando la scolleghi. Cifrati anche l'esito del controllo di virus e truffe di ogni messaggio aperto, che può citare nomi di allegati e siti, e nomi e indirizzi delle persone con cui ti scrivi, per suggerirli mentre scrivi. Gli eventi restano nel loro calendario e su disco non ci vanno. Se importi della posta da un file, il file resta sul server solo finché serve a importarla. Su disco tiene, cifrati, i permessi d'accesso a caselle e calendari, i messaggi in attesa di partire e quelli che stai ancora scrivendo; in più i nomi dei calendari, le impostazioni e il registro degli accessi. Se per un messaggio che spedisci chiedi di sapere se viene aperto, tiene anche quando e quante volte è stato aperto, per un anno al massimo.</p>
<h2>Che cosa esce dal server</h2>
<ul>
<li>Niente viene venduto, usato per la pubblicità o per addestrare modelli di intelligenza artificiale.</li>
<li>Per la foto di un mittente il server chiede a Gravatar e Libravatar con un'impronta del suo indirizzo, oppure prende il logo pubblicato dal suo dominio o l'icona del suo sito. Se il sito non la dà, la chiede a DuckDuckGo, che vede solo il nome del sito.</li>
<li>Mentre scrivi il luogo di un evento, il server cerca quelle parole su Photon, un servizio sui dati di OpenStreetMap: vede le parole e l'indirizzo del server, non chi sei. Chi gestisce il server può spegnerlo.</li>
<li>Le immagini esterne di un messaggio le scarica il server, se lo permetti: chi le ha mandate può sapere che sono state aperte.</li>
<li>Nei messaggi che spedisci chiedendo di sapere se vengono aperti c'è un'immagine invisibile, presa da questo server quando il messaggio si apre. Di chi lo apre Posta non conserva né l'indirizzo di rete né il programma.</li>
<li>I link delle firme decise da chi gestisce il server possono passare da qui per contare quante volte vengono seguiti: si tiene solo il numero al giorno, mai chi è stato né da quale messaggio.</li>
<li>Se accendi la risposta automatica, o la accende per te chi gestisce il server, chi ti scrive la riceve una volta sola. Per non ripeterla si tiene un'impronta del suo indirizzo, cancellata quando l'assenza finisce.</li>
<li>Gli avvisi sul browser passano, cifrati, dal servizio di chi lo produce.</li>
<li>Un assistente esterno legge la posta e i calendari solo se lo colleghi tu, con i permessi che scegli e finché non li togli.</li>
</ul>
<h2>Come si toglie</h2>
<p>Quando togli una casella o un calendario da Posta il permesso salvato viene cancellato subito, e a Google si chiede di chiuderlo appena in Posta non lo usa più niente. Puoi farlo anche da te: <a href="https://myaccount.google.com/connections" rel="noreferrer">Google</a>, <a href="https://account.live.com/consent/Manage" rel="noreferrer">Microsoft</a>. Per il resto scrivi a chi ti ha dato l'accesso a questo server.</p>
<div lang="en"><p>Posta's use and transfer of information received from Google APIs adheres to the <a href="https://developers.google.com/terms/api-services-user-data-policy" rel="noreferrer">Google API Services User Data Policy</a>, including the Limited Use requirements.</p></div>"#,
    r#"<h1>Privacy</h1>
<h2>What it uses</h2>
<p>The messages, folders and address of the mailboxes you connect, only to show them to you and to do what you ask: send, move, delete, search and notify you of new mail. If you connect a calendar, also the list of your calendars and their events, to show them and to create, change or delete the ones you choose. If you connect Google Drive or OneDrive, Posta only uploads the files you choose and creates a read-only link for whoever receives the message: the file passes through the server in pieces and does not stay there. With Google the permission only covers files created by Posta; Microsoft offers nothing that narrow, but Posta does not read your other files.</p>
<h2>What it stores</h2>
<p>Received messages stay in your mailbox: the server reads them when they are needed and does not write them to disk. The exception is the sender, subject and first words of the latest 30 across all mailboxes, kept encrypted so they can be shown at once, and the outcome of the virus and fraud check of each opened message, also encrypted, which may mention attachment names and sites; and names and addresses of the people you exchange mail with, encrypted, to suggest them while you write. The same goes for events, which stay in their calendar. If you import mail from a file, the file stays on the server only for as long as the import takes. On disk it keeps, encrypted, the access tokens of mailboxes and calendars, the messages waiting to be sent and the drafts you are still writing, plus the names of your calendars, your settings and the sign-in log. If you ask to know whether a message you send is opened, it also keeps when and how many times it was opened, for one year at most.</p>
<h2>What leaves the server</h2>
<ul>
<li>Nothing is sold, used for advertising or used to train artificial intelligence models.</li>
<li>For a sender's picture the server asks Gravatar and Libravatar using a hash of the address, or fetches the logo published by the sender's domain or its website icon. If the site doesn't give it, the server asks DuckDuckGo, which only sees the name of the site.</li>
<li>While you type the place of an event, the server searches for those words on Photon, a service on OpenStreetMap data: it sees the words and the server's address, not who you are. Whoever runs the server can turn it off.</li>
<li>External images in a message are downloaded by the server, if you allow it: whoever sent them may learn that they were opened.</li>
<li>Messages you send asking to know whether they are opened contain an invisible image, fetched from this server when the message is opened. Posta looks at the network address and the program only at that moment, to leave out automatic checks, and stores neither.</li>
<li>Links in the signatures set by whoever runs the server may pass through here to count how often they are followed: only the number per day is kept, never who it was or which message it came from.</li>
<li>If you turn on the automatic reply, or whoever runs the server does it for you, each person who writes to you gets it once. To avoid repeating it a hash of their address is kept, and deleted when the absence ends.</li>
<li>Browser notifications travel, encrypted, through the service of the browser's maker.</li>
<li>An external assistant can read your mail and calendars only if you connect it yourself, with the permissions you choose and until you remove them.</li>
</ul>
<h2>How to remove it</h2>
<p>When you remove a mailbox or a calendar from Posta, the stored token is deleted at once, and Google is asked to revoke access as soon as nothing in Posta uses it any more. You can also do it yourself: <a href="https://myaccount.google.com/connections" rel="noreferrer">Google</a>, <a href="https://account.live.com/consent/Manage" rel="noreferrer">Microsoft</a>. For anything else, write to the person who gave you access to this server.</p>
<p>Posta's use and transfer of information received from Google APIs adheres to the <a href="https://developers.google.com/terms/api-services-user-data-policy" rel="noreferrer">Google API Services User Data Policy</a>, including the Limited Use requirements.</p>"#,
    r#"<h1>Datenschutz</h1>
<h2>Was verwendet wird</h2>
<p>Die Nachrichten, die Ordner und die Adresse der Postfächer, die du verbindest – nur um sie dir anzuzeigen und um zu tun, was du verlangst: senden, verschieben, löschen, suchen und dich über neue E-Mails benachrichtigen. Wenn du einen Kalender verbindest, auch die Liste deiner Kalender und ihre Termine, um sie anzuzeigen und um die Termine anzulegen, zu ändern oder zu löschen, die du auswählst.</p>
<h2>Was gespeichert wird</h2>
<p>Empfangene Nachrichten bleiben in deinem Postfach: Der Server liest sie bei Bedarf und schreibt sie nicht auf die Festplatte. Ausgenommen sind Absender, Betreff und die ersten Worte der letzten 30 aus allen Postfächern, die verschlüsselt gespeichert werden, damit sie sofort erscheinen, und das Ergebnis der Viren- und Betrugsprüfung jeder geöffneten Nachricht, ebenfalls verschlüsselt, das Namen von Anhängen und Websites enthalten kann. Dasselbe gilt für Termine, die in ihrem Kalender bleiben. Wenn du E-Mails aus einer Datei importierst, bleibt die Datei nur für die Dauer des Imports auf dem Server. Verschlüsselt gespeichert werden die Zugriffsrechte für Postfächer und Kalender, die Nachrichten, die noch gesendet werden, und die, an denen du noch schreibst; dazu kommen die Namen der Kalender, die Einstellungen und das Anmeldeprotokoll. Wenn du bei einer gesendeten Nachricht wissen möchtest, ob sie geöffnet wird, wird höchstens ein Jahr lang auch gespeichert, wann und wie oft sie geöffnet wurde.</p>
<h2>Was den Server verlässt</h2>
<ul>
<li>Nichts wird verkauft, für Werbung oder zum Trainieren von Modellen künstlicher Intelligenz verwendet.</li>
<li>Für das Bild eines Absenders fragt der Server bei Gravatar und Libravatar mit einem Hashwert der Adresse an oder holt das von der Domain veröffentlichte Logo oder das Symbol ihrer Website. Gibt die Website es nicht her, fragt er DuckDuckGo, das nur den Namen der Website sieht.</li>
<li>Während du den Ort eines Termins eingibst, sucht der Server diese Wörter bei Photon, einem Dienst mit Daten von OpenStreetMap: Er sieht die Wörter und die Adresse des Servers, nicht wer du bist. Wer den Server betreibt, kann das abschalten.</li>
<li>Externe Bilder einer Nachricht lädt der Server herunter, wenn du es erlaubst: Wer sie geschickt hat, kann erfahren, dass sie geöffnet wurden.</li>
<li>Nachrichten, bei denen du wissen möchtest, ob sie geöffnet werden, enthalten ein unsichtbares Bild, das beim Öffnen von diesem Server geladen wird. Von der Person, die sie öffnet, speichert Posta weder die Netzwerkadresse noch das Programm.</li>
<li>Links in den Signaturen, die der Betreiber des Servers festlegt, können über diesen Server laufen, um zu zählen, wie oft sie geöffnet werden: Gespeichert wird nur die Anzahl pro Tag, nie wer es war oder aus welcher Nachricht.</li>
<li>Wenn du die automatische Antwort einschaltest oder der Betreiber des Servers das für dich tut, erhält sie jeder, der dir schreibt, nur einmal. Dafür wird ein Hashwert der Adresse gespeichert und am Ende der Abwesenheit gelöscht.</li>
<li>Benachrichtigungen im Browser laufen verschlüsselt über den Dienst des Browser-Herstellers.</li>
<li>Ein externer Assistent liest deine E-Mails und Kalender nur, wenn du ihn selbst verbindest, mit den Rechten, die du auswählst, und bis du sie entziehst.</li>
</ul>
<h2>Wie man es entfernt</h2>
<p>Wenn du ein Postfach oder einen Kalender aus Posta entfernst, wird das gespeicherte Zugriffsrecht sofort gelöscht, und Google wird gebeten, den Zugriff zu widerrufen, sobald ihn in Posta nichts mehr braucht. Du kannst das auch selbst tun: <a href="https://myaccount.google.com/connections" rel="noreferrer">Google</a>, <a href="https://account.live.com/consent/Manage" rel="noreferrer">Microsoft</a>. Bei allem anderen wende dich an die Person, die dir den Zugang zu diesem Server gegeben hat.</p>
<div lang="en"><p>Posta's use and transfer of information received from Google APIs adheres to the <a href="https://developers.google.com/terms/api-services-user-data-policy" rel="noreferrer">Google API Services User Data Policy</a>, including the Limited Use requirements.</p></div>"#,
];

const CONDITIONS: [&str; 3] = [
    r#"<h1>Condizioni</h1>
<p>Questo server è per uso personale e lo usa solo chi ha ricevuto un accesso. Collega soltanto caselle tue. Il servizio è gratuito e senza garanzie: può fermarsi o cambiare, e i messaggi restano comunque nelle tue caselle.</p>
<p>Posta è software libero, con licenza <a href="https://www.gnu.org/licenses/agpl-3.0.html" rel="noreferrer">AGPL-3.0</a>.</p>"#,
    r#"<h1>Terms</h1>
<p>This server is for personal use, by invitation only. Connect only your own mailboxes. The service is free and comes with no warranty: it may stop or change, and your messages stay in your mailboxes in any case.</p>
<p>Posta is free software under the <a href="https://www.gnu.org/licenses/agpl-3.0.html" rel="noreferrer">AGPL-3.0</a> licence.</p>"#,
    r#"<h1>Nutzungsbedingungen</h1>
<p>Dieser Server ist für den persönlichen Gebrauch und nur für Personen, die einen Zugang erhalten haben. Verbinde nur deine eigenen Postfächer. Der Dienst ist kostenlos und ohne Gewähr: Er kann ausfallen oder sich ändern, deine Nachrichten bleiben in jedem Fall in deinen Postfächern.</p>
<p>Posta ist freie Software unter der Lizenz <a href="https://www.gnu.org/licenses/agpl-3.0.html" rel="noreferrer">AGPL-3.0</a>.</p>"#,
];
