# Roadmap di VYBE

[Avvio e guida al simulatore](README.md) · [Anteprima mobile](docs/qui-vicino.png)

**Obiettivo della prima beta** — Aprire VYBE, vedere cosa ascolta chi è vicino e inviare una nota al brano giusto. La condivisione deve poter essere interrotta in qualsiasi momento.

Le versioni successive alla 0.1.0 sono proposte in ordine di priorità. Si procede in locale con utenti fittizi fino alla decisione di compilare per smartphone. Match, chat, suggerimenti di affinità e cronologia degli incontri restano fuori dalla prima beta.

## 0.1.0 · Prototipo locale completato

- [x] Server Rust con Axum, sette profili simulati e stato in memoria.
- [x] Interfaccia web per smartphone con elenco degli ascolti, radar su richiesta e barra personale fissa.
- [x] Raggi di 20, 150 e 1.000 metri, spostamento manuale e modalità invisibile.
- [x] Condivisione manuale di titolo, artista e copertina.
- [x] Una nota revocabile per mittente e ascolto. Il server respinge le reazioni arrivate dopo un cambio di brano.
- [x] Test Rust e prove in Chrome a 320 × 568, 390 × 844 e 430 × 932.

Il simulatore calcola le distanze su un piano. Il geofencing del sistema operativo e il funzionamento a schermo bloccato restano da verificare.

## 0.2 · Rendere ripetibili le prove su smartphone

Le [istruzioni di prova](README.md#prove-del-client) descrivono come eseguire due volte la suite Chrome con dati iniziali ripristinati.

- [x] Eseguire i test su un server isolato per preservare la sessione dell’utente.
- [x] Verificare elenco, dettaglio, radar e cambio brano alle tre dimensioni già provate.
- [x] Provare titoli lunghi, risposta lenta, elenco vuoto, connessione interrotta e ritorno in primo piano.
- [x] Controllare che la barra inferiore non copra l’ultima riga e aprire il radar e il dettaglio con tastiera e tocco simulati.
- [ ] Verificare la tastiera virtuale su dispositivo e completare le prove di accessibilità degli altri comandi.

**Criterio di completamento** — Da una copia pulita del progetto, un solo comando esegue le prove due volte con gli stessi risultati. Alex invia e ritira una nota, Giulia vede il conteggio aggiornato tornando alla scheda.

## 0.3 · Simulare spostamenti e presenza

- [ ] Aggiungere un orologio virtuale e percorsi riproducibili con pausa, avanzamento e ripristino.
- [ ] Simulare posizione imprecisa, ritardi, perdita del segnale e aggiornamenti fuori ordine.
- [ ] Definire una scadenza configurabile della presenza e una regola per evitare ingressi e uscite ripetuti sul confine.

| Scenario | Prova | Risultato atteso |
|---|---|---|
| Bar | Spostare Giulia da 149 a 150 e poi a 151 m con precisione ideale | A 150 m è inclusa. Dopo l’uscita confermata scompare dal filtro di 150 m. |
| Metropolitana | Muovere due profili insieme e interrompere gli aggiornamenti di uno | Alla scadenza il profilo scompare. La vicinanza non viene presentata come prova dello stesso vagone. |
| Centro città | Posizionare utenti a 20, 150, 1.000 e 1.001 m | I tre filtri mostrano rispettivamente 1, 2 e 3 persone, in ordine di ID. |

**Criterio di completamento** — Ogni scenario ha un test automatico. Un aggiornamento vecchio non riattiva una presenza scaduta o disattivata.

Prima di usare posizioni reali, valutare le [contromisure per la privacy](docs/privacy.md).

## 0.4 · Separare il simulatore dalle sessioni personali

- [ ] Separare le azioni di laboratorio dalle API usate dal client mobile.
- [ ] Associare ogni sessione al proprio profilo. Impedire di agire come un altro utente cambiando l’ID nell’URL.
- [ ] Richiedere l’attivazione esplicita della visibilità, permettere lo stop immediato e limitare la durata della sessione.
- [ ] Restituire solo fasce di distanza per gli altri profili. Aggiungere blocco, segnalazione e limiti alle richieste prima delle prove con altre persone.

**Criterio di completamento** — Due sessioni indipendenti possono reagire, ma non modificarsi a vicenda. Un profilo bloccato o invisibile non può ricevere nuove note dalla sessione esclusa.

## 0.5 · Provare l’app installabile quando servirà

- [ ] Confrontare il riuso dell’interfaccia web in un contenitore mobile con un client nativo. Verificare prima accesso ai sensori, gestione dei permessi e riuso del codice Rust.
- [ ] Preparare una build Android e una iOS, con un ambiente macOS e Xcode per iOS.
- [ ] Provare sugli emulatori il cambio di posizione, il rifiuto dei permessi, la riapertura e il ritorno dal background.
- [ ] Usare gli eventi di ingresso e uscita dalle aree per richiedere aggiornamenti. Calcolare separatamente quali utenti rientrano nel raggio.

**Criterio di completamento** — Entrambi i client completano il percorso di condivisione e reazione con coordinate simulate. Se la posizione manca o è scaduta, l’interfaccia lo segnala.

## 0.6 · Collegare un servizio musicale

- [ ] Verificare accesso, condizioni d’uso e disponibilità del brano corrente per Spotify e Apple Music prima di scegliere il primo servizio.
- [ ] Gestire pausa, cambio traccia, revoca del consenso e servizio indisponibile. Mantenere la scelta manuale.

**Criterio di completamento** — Il cambio traccia crea una nuova condivisione senza trasferire note. Un errore del servizio lascia disponibile la modalità manuale.

## Prima della beta esterna

Le prove locali non misurano il consumo reale della batteria o la precisione dei sensori. Quando saranno disponibili dispositivi fisici, registrare per ogni piattaforma ritardi di scoperta, presenze obsolete, falsi positivi e consumo a schermo acceso e bloccato. Ripetere i tre scenari e decidere quali raggi offrire sulla base dei risultati. Valutare il Bluetooth facoltativo solo se la prova a corto raggio lo giustifica.

Prima di aprire il servizio a persone esterne, verificare anche la gestione dei dati e dei consensi, la cancellazione dei profili e il flusso di segnalazione. Se l’aggiornamento in background risulta inaffidabile, limitare la prima beta alla scoperta con app aperta.
