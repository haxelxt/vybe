# Roadmap di VYBE

[Guida e verifiche](README.md)

VYBE raccoglie la colonna sonora di una stanza temporanea. Ogni fase ha test, un commit e una pausa per la verifica.

## 1 · Stanze e sessioni

- [x] Creazione, codice e link locale, scadenza lato server.
- [x] Sessioni individuali con token casuali e uscita esplicita.
- [x] Elenco e dettaglio degli ascolti, scelta manuale e laboratorio separato.
- [x] Associazione Android monouso e test HTTP della credenziale dedicata.
- [x] Inglese e italiano, parità delle chiavi web e Android, prove Chrome da 320 px.
- [x] Conteggio aggregato di chi condivide e di chi riapre dopo 30 minuti.
- [ ] Verifica della build e prova USB su telefono Android.

## 2 · Prima la canzone, poi la persona

- [x] Avatar anonimo e riferimento casuale per singolo ascolto.
- [x] Note e rivelazione dei nomi soltanto dopo reciprocità, valida fino alla chiusura.
- [x] Test sulle risposte API per escludere nomi e identificatori stabili degli altri partecipanti.
- [x] Conteggio aggregato dei partecipanti che inviano almeno una nota.

### Note con indizio musicale

- [x] Conferma dei due brani e copie immutabili dei metadati.
- [x] Note ricevute, inviate e ricambiate in italiano e inglese. Ritiro e ricambio disponibili anche dopo il cambio del brano.
- [x] Validità di 15 minuti, massimo cinque note in attesa per mittente e una per ascolto.
- [x] Risoluzione di tutte le note della coppia e conteggio unico della rivelazione.
- [x] Confronto delle risposte HTTP per due ascolti successivi della stessa persona e di persone diverse.

## 3 · Le mie scoperte

- [x] Salvare il brano destinatario all’invio o il brano dell’indizio al ricambio, con stanza e data, senza riferimenti personali.
- [x] Conservare la scoperta dopo cambio o uscita e consentire la cancellazione singola e totale.
- [x] Raccolta locale disponibile dalla home e dalla stanza, con laboratorio separato e date localizzate.

## 4 · Riepilogo della serata

- [ ] Conservare la playlist delle condivisioni e produrre il riepilogo anonimo alla chiusura.
- [ ] Da cinque partecipanti mostrare anche brano con più note, artista condiviso da più persone e numero di partecipanti.
- [ ] Esportare un’immagine nella lingua scelta e verificare entrambe le lingue e la soglia di cinque.

Restano fuori chat, match, GPS, Spotify, pagamenti, notifiche push e pubblicazione su Internet.
