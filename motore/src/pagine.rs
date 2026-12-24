//! Le pagine che Google chiede a chi registra un'app: che cos'è Posta, che cosa fa con i dati, a che condizioni.
//! Le vede chiunque, senza entrare: non dicono di chi è il server né chi lo usa. Se cambia che cosa esce dal server, cambiano anche loro.
use crate::api::App;
use axum::{Router, response::{Html, IntoResponse}, routing::get};

pub fn rotte() -> Router<App> {
    Router::new().route("/informazioni", get(|| async { pagina("Posta", INFORMAZIONI) })).route("/privacy", get(|| async { pagina("Privacy", PRIVACY) })).route("/condizioni", get(|| async { pagina("Condizioni", CONDIZIONI) }))
}
fn pagina(titolo: &str, corpo: &str) -> impl IntoResponse + use<> {
    Html(format!("<!doctype html><html lang=\"it\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><meta name=\"color-scheme\" content=\"light dark\"><meta name=\"robots\" content=\"noindex\"><title>{titolo}</title><body style=\"font:17px/1.55 system-ui;max-width:38em;margin:8vh auto;padding:0 1.5em\">{corpo}<p><a href=\"/informazioni\">Posta</a> · <a href=\"/privacy\">Privacy</a> · <a href=\"/condizioni\">Condizioni</a></p></body></html>"))
}

const INFORMAZIONI: &str = r#"<h1>Posta</h1>
<p>Posta è un programma di posta elettronica che gira su un server privato. Riunisce in un solo posto le caselle di chi la usa: leggere, scrivere, cercare e mettere in ordine i messaggi.</p>
<p>Chi collega una casella Google o Microsoft entra dal loro sito. Posta non vede la password e riceve solo il permesso di leggere, inviare e spostare la posta di quella casella.</p>
<p>Questo server è per uso personale: non ci si può iscrivere.</p>
<div lang="en"><h2>In English</h2>
<p>Posta is an email client running on a private server. It lets its users read, write, search and organise the mail of their own mailboxes. Google and Microsoft mailboxes are connected through their own sign-in pages, so Posta never sees the password. This server is for personal use and has no public sign-up.</p></div>"#;

const PRIVACY: &str = r#"<h1>Privacy</h1>
<h2>Che cosa usa</h2>
<p>I messaggi, le cartelle e l'indirizzo delle caselle che colleghi tu, solo per mostrarteli e per fare quello che chiedi: inviare, spostare, cancellare, cercare, avvisarti della posta nuova.</p>
<h2>Che cosa conserva</h2>
<p>I messaggi ricevuti restano nella tua casella: il server li legge quando servono e non li scrive su disco. Su disco tiene, cifrati, i permessi d'accesso alle caselle, i messaggi in attesa di partire e quelli che stai ancora scrivendo; in più le impostazioni e il registro degli accessi.</p>
<h2>Che cosa esce dal server</h2>
<ul>
<li>Niente viene venduto, usato per la pubblicità o per addestrare modelli di intelligenza artificiale.</li>
<li>Per la foto di un mittente il server chiede a Gravatar e Libravatar con un'impronta del suo indirizzo, oppure l'icona al sito del suo dominio.</li>
<li>Le immagini esterne di un messaggio le scarica il server, se lo permetti: chi le ha mandate può sapere che sono state aperte.</li>
<li>Gli avvisi sul browser passano, cifrati, dal servizio di chi lo produce.</li>
<li>Un assistente esterno legge la posta solo se lo colleghi tu, con i permessi che scegli e finché non li togli.</li>
</ul>
<h2>Come si toglie</h2>
<p>Quando togli una casella da Posta il permesso salvato viene cancellato subito, e a Google si chiede di chiuderlo. Puoi farlo anche da te: <a href="https://myaccount.google.com/connections" rel="noreferrer">Google</a>, <a href="https://account.live.com/consent/Manage" rel="noreferrer">Microsoft</a>. Per il resto scrivi a chi ti ha dato l'accesso a questo server.</p>
<div lang="en"><h2>In English</h2>
<p>Posta uses the mail of the mailboxes you connect only to show it to you and to do what you ask. Received messages stay in your mailbox and are not written to the server's disk; access tokens, outgoing messages and unfinished drafts are stored encrypted. Nothing is sold, used for advertising or used to train AI models. An external assistant can read your mail only if you connect it yourself. Removing a mailbox deletes its token and revokes it at Google.</p>
<p>Posta's use and transfer of information received from Google APIs adheres to the <a href="https://developers.google.com/terms/api-services-user-data-policy" rel="noreferrer">Google API Services User Data Policy</a>, including the Limited Use requirements.</p></div>"#;

const CONDIZIONI: &str = r#"<h1>Condizioni</h1>
<p>Questo server è per uso personale e lo usa solo chi ha ricevuto un accesso. Collega soltanto caselle tue. Il servizio è gratuito e senza garanzie: può fermarsi o cambiare, e i messaggi restano comunque nelle tue caselle.</p>
<p>Posta è software libero, con licenza <a href="https://www.gnu.org/licenses/agpl-3.0.html" rel="noreferrer">AGPL-3.0</a>.</p>
<div lang="en"><h2>In English</h2>
<p>This server is for personal use, by invitation only. Connect only your own mailboxes. The service is free and comes with no warranty. Posta is free software under the AGPL-3.0 licence.</p></div>"#;
