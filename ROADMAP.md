# Roadmap di VYBE

[Guida e verifiche](README.md)

## 1 · Dal telefono alla pagina

- [x] Rilevamento del brano da sei app musicali, con pausa e ripresa.
- [x] Credenziale per installazione nell'Android Keystore. Il server ne conserva solo l'hash.
- [x] Elenco anonimo degli ascolti attivi, in italiano e inglese.
- [x] Titoli e artisti oltre 128 caratteri tagliati senza lasciare uno spazio finale, che il server rifiutava.
- [x] Modifica di pseudonimo e avatar dall'app.
- [x] Scadenza dei brani, limite ai profili e pulizia di quelli inattivi.
- [x] Prova nell'emulatore con un lettore finto.
- [x] Prova su un tablet vero (Samsung, Android 14) con Spotify: accesso alle notifiche dalle impostazioni, cambio brano, pausa, due ore a schermo spento, riavvio e collegamento interrotto.
- [ ] Prova su un telefono vero, senza cavo e in Wi-Fi, con altre app musicali e altri produttori.

## 2 · Interazione tra persone

- [x] Persone in ascolto nelle vicinanze, per celle di circa 100 metri, ordinate per affinità con il proprio brano.
- [x] Nota a chiunque sia vicino. La risposta apre la chat e mostra gli pseudonimi.
- [x] Blocco di una persona.
- [x] Notifica Android per note e messaggi ricevuti.
- [x] Segnalazione e sblocco.
- [x] Dati persistenti in PostgreSQL: profili, incontri, note, chat, blocchi e segnalazioni.
- [x] Cancellazione del profilo dall'app, che un invio in ritardo non può annullare.
- [x] Prova tra un tablet vero e l'emulatore: nota, risposta, chat, notifiche a schermo spento, blocco, segnalazione, esclusione e cancellazione del profilo.
- [x] Prova con tre dispositivi insieme, il tablet vero con Spotify e due emulatori: ordine per affinità, note scritte nello stesso istante, chat separate, notifica a schermo spento, collegamento perso da uno solo, conferma persa, riavvio del server, pausa, blocco, segnalazione, esclusione e cancellazione. Nessun crash, nessun messaggio perso o doppio.
- [ ] Prova tra due telefoni veri: precisione della posizione al chiuso e consumo.

## Difetti noti

Emersi nelle prove. Quelli senza spunta sono ancora presenti.

- [x] Chi ascolta con VYBE chiusa spariva dagli elenchi dopo 10 minuti: ora dopo 30, senza posizione in background. Chi si allontana può quindi restare visibile fino a 30 minuti nel posto precedente; la pausa nasconde subito. Provato sul server.
- [x] Il messaggio non inviato si perdeva uscendo dalla chat: ora resta una bozza per persona, solo in memoria, e riprovare dopo il rientro non crea doppioni. Provato con i test unitari e nell'emulatore.
- [x] Con la condivisione in pausa o il profilo escluso, in basso restava "Fai partire un brano per farti vedere": ora dice "Condivisione in pausa" o "Profilo escluso". Provato nell'emulatore.
- [x] Senza server e senza un brano in ascolto, il profilo diceva "In attesa del prossimo brano" e non segnalava il problema: ora lo segnala entro circa 15 secondi e l'avviso sparisce da solo. A schermata chiusa nessuna richiesta in più. Provato nell'emulatore.
- [x] Con il server di nuovo acceso, riaprire **Profilo e app** mostrava ancora l'errore fino al tentativo successivo, anche oltre un minuto: ora ricontrolla subito. La prova nell'emulatore ha un passaggio dedicato.

## Prima di uscire da localhost

- [x] Posizione ridotta a una cella e limite agli spostamenti impossibili.
- [x] Posizione letta e inviata solo da **Intorno a te** e dalle conversazioni, non da **Persone bloccate** e **Conversazioni chiuse**. Provato nell'emulatore.
- [x] ID casuali, diversi per ogni coppia di persone.
- [x] Blocco e segnalazione solo di chi si è incontrato.
- [x] Scadenza dei profili rinnovata da ogni richiesta dell'app.
- [x] Limite alle celle consultate: 80 subito e 320 all'ora. Per 4 km² una installazione impiega oltre 45 minuti.
- [x] Passaggi di cella visibili con un ritardo casuale di 15-45 secondi.
- [x] ID che cambiano tra incontri a più di un'ora di distanza. Quelli vecchi servono solo a bloccare e segnalare, per 30 giorni.
- [x] Blocchi indipendenti dai profili: restano finché chi li ha messi non li toglie, con un tetto che non elimina quelli esistenti.
- [x] Blocchi che reggono anche se chi è bloccato cancella il profilo e si registra di nuovo: l'app conserva la chiave, prima la eliminava e tornava come un'altra persona. Reinstallare l'app li aggira ancora. Provato nell'emulatore.
- [x] Pseudonimi senza caratteri invisibili o che invertono il testo, tolti dall'app e rifiutati dal server. Provato con i test unitari.
- [x] Preferenze escluse dai backup e dal passaggio a un telefono nuovo, da Android 12 con regole dedicate. Controllato solo con lint.
- [ ] Prova di un passaggio vero a un telefono nuovo: VYBE deve ripartire dalla registrazione.
- [x] Controllo di sicurezza del 26 dicembre 2026 su server, app, dipendenze e cronologia git: nessun avviso RustSec noto e nessun segreto pubblicato.
- [x] Android 16 (API 36), richiesto da Google Play. Provato negli emulatori con Android 16, 15 e 8, anche su schermi grandi e con la tastiera aperta.
- [x] Identità interna separata dalla credenziale, pronta per altri modi di accedere.
- [x] Durata definita per ogni dato e pulizia periodica: 12 mesi per i profili, 30 giorni per gli incontri, 90 per le segnalazioni chiuse.
- [x] Messaggi, pseudonimi, brani e testi delle segnalazioni cifrati nel database, con una chiave sostituibile.
- [x] Interruzioni del database: 503 e ripresa senza riavvio.
- [x] Limite di profili configurabile, 10000 al posto di 256, con avviso all'80%.
- [x] Archivio delle segnalazioni, con comandi per leggerle e chiuderle. Ognuna mostra anche le altre sulla stessa persona.
- [x] Segnalazioni senza doppioni, salvo un motivo o un messaggio nuovo, e al massimo 20 al giorno per persona. Nell'elenco prima quelle su possibili minorenni. Provato con 1000 richieste, 10 alla volta.
- [x] Segnalazioni con gli ultimi 50 messaggi di entrambi, tutti quelli che il server conserva. Se la chat si chiude per un blocco o una cancellazione, una copia cifrata resta 7 giorni e l'altra persona può ancora segnalare, da **Conversazioni chiuse**. Provato sul server, con la simulazione e nell'emulatore, in italiano e inglese.
- [x] Una segnalazione contiene al massimo 100 messaggi: la prima conversazione intera e almeno uno della persona segnalata per ciascuna delle altre, finché c'è posto. Una minaccia seguita da 49 messaggi resta, e blocchi e sblocchi ripetuti non nascondono la minaccia iniziale. Provato sul server.
- [x] App della versione 3d25811 con il server nuovo e app nuova con quel server, nell'emulatore: registrazione, nota, risposta, blocco e segnalazione. Con il server vecchio **Conversazioni chiuse** resta vuota.
- [ ] Prova della schermata **Conversazioni chiuse** su un telefono vero.
- [ ] Segnalare un messaggio preciso.
- [x] Esclusione e riammissione di un profilo con il server acceso. Resta anche dopo la cancellazione del profilo.
- [x] Aggiornamenti leggeri: solo le chat cambiate. Con 20 chat piene e nessuna novità, da circa 125 KB a 142 byte.
- [x] Persone bloccate e conversazioni chiuse inviate solo quando cambiano, anche con risposte perse, riavvio del server e scadenza dopo 7 giorni. Con 200 blocchi e nessuna novità, da circa 31 KB a 142 byte. Le app già installate continuano a riceverle sempre.
- [x] Messaggi che non aspettano il polling, in ordine e senza doppioni se si ripete l'invio.
- [x] Tentativi sempre più radi quando il server non risponde.
- [x] Indirizzo del server scelto quando si compila l'app.
- [x] Pagina web ed elenco degli ascolti spenti, salvo `VYBE_DEMO=1`.
- [x] Prova di carico locale con 1000 telefoni: 388 richieste al secondo, 99% entro 5 ms, nessun errore.
- [x] Elenco dei vicini più leggero quando molti sono nello stesso posto: artisti e titolo calcolati una volta per brano, copiati solo i primi 60. Stesso ordine e stessa visibilità, confrontati con il vecchio algoritmo su dati casuali.
- [x] Prova di carico con 1000 e 3000 telefoni, in gruppi da 20 e tutti nello stesso posto: nessun errore, 99% entro 37 ms nel caso peggiore. Prima dell'elenco più leggero, con 3000 nello stesso posto falliva il 67% delle richieste.
- [x] Strumenti di build aggiornati: Gradle 9.9.4 e plugin Android 9.5.3, con JDK 17.
- [x] Due prove automatiche nell'emulatore: una breve dopo ogni modifica, che si ferma al passaggio indicato, e una completa solo se la breve trova un problema.
- [x] Prova di `compose.yaml` con Docker: avviene nella CI su Linux, a ogni push.
- [ ] Backup del database e prova di ripristino, con la chiave conservata a parte.

## Messa online

- [ ] VPS, con PostgreSQL sulla stessa macchina e non esposto, perché il server gli si collega senza TLS, avvio automatico e avvisi se il server si ferma. La prova di carico va ripetuta lì.
- [ ] Dominio. Il server oggi rifiuta ogni `Host` diverso da `localhost` e `127.0.0.1`: va reso configurabile.
- [ ] HTTPS, con certificato rinnovato da solo.
- [ ] Reverse proxy con un tempo massimo per le intestazioni: il server da solo aspetta senza limite chi le invia lentamente.
- [ ] App di release che non si compila senza `vybeServer`: oggi userebbe `http://127.0.0.1`.
- [ ] CI con `cargo audit` e action fissate a un commit preciso.
- [ ] Accesso con Google, accanto alla credenziale per installazione. L'identità interna è già separata.
- [ ] Limiti alle iscrizioni e di frequenza: oggi chi crea installazioni in serie aggira esclusione, blocchi e limiti a esplorazione e segnalazioni, e può esaurire i profili disponibili. Cancellare il profilo e registrarsi di nuovo azzera il limite all'esplorazione. Note a persone diverse e messaggi in chat non hanno limiti.
- [ ] Notifiche push, al posto del controllo ogni 30 secondi in background.
- [ ] Termini d'uso, da accettare alla registrazione, e informativa privacy per gli utenti.
- [ ] Controllo legale: maggiore età, dati di posizione, conservazione delle segnalazioni, contenuti e moderazione.
