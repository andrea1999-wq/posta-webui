# Calendars

**English** · [Italiano](#calendari) · [all the components](../../README.md)

Events stay in their own calendar: none is written to disk.

| File | What it does |
|---|---|
| `format/mod.rs` | the iCalendar format: an event as Posta sees it |
| `format/expand.rs` | repeating events, day by day |
| `format/write.rs` | a new event |
| `format/edit.rs` | changes to an event, without losing what we don’t know |
| `format/received.rs` | appointments received by mail |
| `format/invitations.rs` | invitations and answers to send |
| `caldav/mod.rs` | connected calendars: CalDAV, iCal addresses, Google |
| `caldav/connect.rs` | connecting a calendar |
| `caldav/events.rs` | reading events |
| `caldav/edit.rs` | creating, changing, deleting events |
| `caldav/invitations.rs` | keeping received appointments |
| `scheduling/mod.rs` | an event with its guests, from the page or an assistant |
| `scheduling/guests.rs` | who to write to, and what |
| `scheduling/answers.rs` | answering an invitation |
| `scheduling/reminders.rs` | the round of reminders |
| `calendar_alerts.rs` | the settings of calendar notifications |
| `suggest.rs` | the event a mail talks about |
| `places.rs` | the search of places and addresses |

---

# Calendari

[English](#calendars) · **Italiano** · [tutti i componenti](../../README.md)

Gli eventi restano nel loro calendario: su disco non ne va nessuno.

| File | Che cosa fa |
|---|---|
| `format/mod.rs` | il formato iCalendar: un evento come lo vede Posta |
| `format/expand.rs` | gli eventi ripetuti, giorno per giorno |
| `format/write.rs` | un evento nuovo |
| `format/edit.rs` | le modifiche a un evento, senza perdere ciò che non conosciamo |
| `format/received.rs` | gli appuntamenti ricevuti per posta |
| `format/invitations.rs` | gli inviti e le risposte da mandare |
| `caldav/mod.rs` | calendari collegati: CalDAV, indirizzi iCal, Google |
| `caldav/connect.rs` | il collegamento di un calendario |
| `caldav/events.rs` | la lettura degli eventi |
| `caldav/edit.rs` | creare, cambiare, eliminare eventi |
| `caldav/invitations.rs` | tenere gli appuntamenti ricevuti |
| `scheduling/mod.rs` | un evento con i suoi invitati, dalla pagina o da un assistente |
| `scheduling/guests.rs` | a chi scrivere, e che cosa |
| `scheduling/answers.rs` | la risposta a un invito |
| `scheduling/reminders.rs` | il giro dei promemoria |
| `calendar_alerts.rs` | le impostazioni delle notifiche del calendario |
| `suggest.rs` | l’evento di cui parla una mail |
| `places.rs` | la ricerca di posti e indirizzi |
