# Roadmap di VYBE

[Guida e verifiche](README.md)

## 1 · Dal telefono alla pagina

- [x] Rilevamento del brano da sei app musicali, con pausa e ripresa.
- [x] Credenziale per installazione nell'Android Keystore. Il server ne conserva solo l'hash.
- [x] Elenco anonimo degli ascolti attivi, in italiano e inglese.
- [x] Modifica di pseudonimo e avatar dall'app.
- [x] Scadenza dei brani, limite alle installazioni e pulizia di quelle inattive.
- [x] Prova nell'emulatore con un lettore finto.
- [ ] Prova su un telefono reale: accesso alle notifiche, cambio brano, pausa, USB scollegato.

## 2 · Interazione tra persone

- [x] Persone in ascolto nelle vicinanze, per celle di circa 100 metri, ordinate per affinità con il proprio brano.
- [x] Nota a chiunque sia vicino. La risposta apre la chat e mostra gli pseudonimi.
- [x] Blocco di una persona.
- [x] Notifica Android per note e messaggi ricevuti.
- [x] Segnalazione, che arriva nel terminale del server, e sblocco.
- [ ] Dati persistenti e cancellazione del profilo su richiesta.
- [ ] Prova su telefoni reali: precisione della posizione al chiuso e consumo.

## Prima di uscire da localhost

- [x] Posizione ridotta a una cella e limite agli spostamenti impossibili.
- [x] ID casuali, diversi per ogni coppia di persone.
- [x] Blocco e segnalazione solo di chi si è incontrato.
- [x] Scadenza dei profili rinnovata da ogni richiesta dell'app.
- [ ] Limite alle installazioni create in serie, che aggirano il controllo degli spostamenti.
- [ ] HTTPS, registrazione controllata delle installazioni e limiti di frequenza.
- [ ] Accesso protetto all'elenco degli ascolti.
- [ ] Gestione delle segnalazioni: archivio ed esclusione di un'installazione.
