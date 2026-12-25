# Roadmap di VYBE

[Guida e verifiche](README.md)

## 1 · Dal telefono alla pagina

- [x] Rilevamento del brano da sei app musicali, con pausa e ripresa.
- [x] Credenziale per installazione nell'Android Keystore. Il server ne conserva solo l'hash.
- [x] Elenco anonimo degli ascolti attivi, in italiano e inglese.
- [x] Modifica di pseudonimo e avatar dall'app.
- [x] Scadenza dei brani, limite ai profili e pulizia di quelli inattivi.
- [x] Prova nell'emulatore con un lettore finto.
- [ ] Prova su un telefono reale: accesso alle notifiche, cambio brano, pausa, USB scollegato.

## 2 · Interazione tra persone

- [x] Persone in ascolto nelle vicinanze, per celle di circa 100 metri, ordinate per affinità con il proprio brano.
- [x] Nota a chiunque sia vicino. La risposta apre la chat e mostra gli pseudonimi.
- [x] Blocco di una persona.
- [x] Notifica Android per note e messaggi ricevuti.
- [x] Segnalazione e sblocco.
- [x] Dati persistenti in PostgreSQL: profili, incontri, note, chat, blocchi e segnalazioni.
- [x] Cancellazione del profilo dall'app, che un invio in ritardo non può annullare.
- [ ] Prova su telefoni reali: precisione della posizione al chiuso e consumo.

## Prima di uscire da localhost

- [x] Posizione ridotta a una cella e limite agli spostamenti impossibili.
- [x] ID casuali, diversi per ogni coppia di persone.
- [x] Blocco e segnalazione solo di chi si è incontrato.
- [x] Scadenza dei profili rinnovata da ogni richiesta dell'app.
- [x] Limite alle celle consultate: 80 subito e 320 all'ora. Per 4 km² una installazione impiega oltre 45 minuti.
- [x] Passaggi di cella visibili con un ritardo casuale di 15-45 secondi.
- [x] ID che cambiano tra incontri a più di un'ora di distanza. Quelli vecchi servono solo a bloccare e segnalare, per 30 giorni.
- [x] Blocchi indipendenti dai profili: restano finché chi li ha messi non li toglie, con un tetto che non elimina quelli esistenti.
- [x] Android 16 (API 36), richiesto da Google Play. Provato negli emulatori con Android 16, 15 e 8, anche su schermi grandi e con la tastiera aperta.
- [x] Identità interna separata dalla credenziale, pronta per altri modi di accedere.
- [x] Durata definita per ogni dato e pulizia periodica: 12 mesi per i profili, 30 giorni per gli incontri, 90 per le segnalazioni chiuse.
- [x] Messaggi, pseudonimi, brani e testi delle segnalazioni cifrati nel database, con una chiave sostituibile.
- [x] Interruzioni del database: 503 e ripresa senza riavvio.
- [x] Limite di profili configurabile, 10000 al posto di 256, con avviso all'80%.
- [x] Archivio delle segnalazioni, con comandi per leggerle e chiuderle.
- [x] Strumenti di build aggiornati: Gradle 9.9.4 e plugin Android 9.5.3, con JDK 17.
- [ ] Limite alle installazioni create in serie, che aggirano il controllo degli spostamenti.
- [ ] HTTPS, registrazione controllata delle installazioni e limiti di frequenza.
- [ ] Accesso protetto all'elenco degli ascolti.
- [ ] Esclusione di un'installazione dopo una segnalazione.
- [ ] Prova di `compose.yaml` con Docker.
- [ ] Backup del database e prova di ripristino, con la chiave conservata a parte.
