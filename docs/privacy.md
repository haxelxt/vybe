# Privacy in VYBE

## Cosa invia il telefono

Pseudonimo, avatar, conferma della maggiore età, stato della condivisione, titolo e artista. L'app legge solo le sessioni multimediali delle app selezionate e non legge il contenuto delle notifiche, anche se il permesso Android lo consentirebbe.

I dati partono dopo la registrazione. Con la condivisione in pausa il brano non viene inviato, ma il profilo sì.

## Cosa vedono gli altri

Chiunque possa raggiungere il server vede titolo, artista e avatar degli ascolti attivi, dal più recente. Lo pseudonimo e la credenziale non compaiono.

L'anonimato è parziale: l'avatar resta lo stesso tra un brano e l'altro, quindi con pochi partecipanti si può intuire chi ascolta.

## Cosa resta e per quanto

- **Server:** tutto è in memoria e sparisce all'arresto. Un brano non è più visibile dopo 100 secondi senza aggiornamenti. Il profilo di un'installazione inattiva da 24 ore viene eliminato al primo aggiornamento successivo di un telefono. Della credenziale resta solo l'hash SHA-256.
- **Telefono:** profilo e app scelte restano nelle preferenze dell'app, la chiave nell'Android Keystore. Disinstallare l'app li rimuove.
- **Browser:** solo la lingua scelta.

Il traffico tra telefono e computer passa dal cavo USB senza HTTPS. Le altre app del telefono possono raggiungere la porta inoltrata: usa dati di prova e mantieni il servizio su localhost.
