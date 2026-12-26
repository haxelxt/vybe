# VYBE · Cosa si ascolta intorno a te

[Roadmap](ROADMAP.md) · [Privacy](docs/privacy.md)

VYBE vuole far incontrare persone con gli stessi gusti musicali: rileva cosa ascolti, mostra chi ascolta musica vicino a te e permette di mandargli una nota. Se l'altro risponde, si apre una chat. Non è un'app di incontri.

**Oggi funziona in locale.** L'app Android rileva il brano in riproduzione e mostra chi ascolta musica nelle vicinanze, con i gusti più affini in cima e tutti gli altri comunque visibili. A chiunque si può mandare una nota: se risponde, si apre la chat. Per le dimostrazioni, una pagina web mostra gli ascolti attivi, senza pseudonimi. Profili, chat e blocchi stanno in PostgreSQL, con i testi cifrati; brani e posizioni attuali solo in memoria. Il server accetta solo connessioni dallo stesso computer.

<p>
<img src="docs/vicini.png" alt="Schermata Intorno a te: in alto la scheda grande di chi ascolta lo stesso artista, sotto un altro ascoltatore, in fondo il proprio brano" width="240">
<img src="docs/chat.png" alt="Chat aperta dopo la risposta a una nota, con pseudonimo, brano e due messaggi" width="240">
<img src="docs/ascolti-it.png" alt="La pagina web In ascolto con due brani, ciascuno con copertina disegnata, titolo, artista e avatar" width="240">
</p>

Da sinistra: **Intorno a te** e la chat nell'app Android, qui in inglese, e la pagina web **In ascolto**.

## Stato del progetto

| Fase | Stato | Cosa c'è e cosa manca |
|---|---|---|
| 1. App Android e invio dei brani | Provata nell'emulatore e su un tablet, da provare su un telefono | Rilevamento, pausa, profilo, identità per installazione e Gradle wrapper |
| 2. Persone vicine, affinità e note | Provata nell'emulatore e su un tablet, da provare su un telefono | Celle di circa 100 metri, limite all'esplorazione, ordine per affinità, note, dati persistenti e cancellazione del profilo |
| 3. Notifiche delle note | Provata nell'emulatore e su un tablet, da provare su un telefono | Avviso per note e messaggi mentre condividi, entro circa 30 secondi a telefono attivo |
| 4. Chat | Provata nell'emulatore e su un tablet, da provare su un telefono | Chat di testo, blocco, sblocco, segnalazione e conversazioni chiuse, queste ultime provate solo nell'emulatore |
| 5. Moderazione e traffico | Provata nell'emulatore e su un tablet, da provare su un telefono | Comandi per segnalazioni ed esclusioni, aggiornamenti leggeri, invii senza doppioni |
| 6. Prova tra amici | Da fare | Il server risponde solo in locale, senza HTTPS, inviti o limiti di frequenza |

Le stanze e le note reciproche della versione precedente sono state rimosse. Restano nella cronologia fino al commit `64e2ab0`.

## Come funziona

```mermaid
flowchart TD
    subgraph phone["Telefono Android"]
        player["App musicale scelta"]
        gps["Posizione precisa<br/>solo da Intorno a te e dalle chat"]
        bridge["Bridge + Music<br/>legge e filtra il brano"]
        setup["Setup<br/>profilo, app, pausa e stato dell'invio"]
        screens["Nearby, Talk, Blocked e Closed<br/>persone vicine, chat, blocchi<br/>e conversazioni chiuse"]
        drafts["Drafts<br/>testi non ancora inviati, in memoria"]
        around["Around<br/>ogni 3 s, in background ogni 30 s"]
        notices["Notices<br/>notifiche e messaggi letti"]
        device["Device + Net<br/>credenziale e richieste"]
        player -->|sessione multimediale| bridge
        setup <-->|preferenze e stato| bridge
        bridge -->|brano attuale| screens
        bridge <-->|"controllo in background,<br/>server di nuovo raggiungibile"| around
        gps --> around
        around <--> screens
        screens <--> drafts
        around -->|toglie quelle superate| drafts
        around --> notices
        bridge --> device
        around <--> device
    end
    subgraph computer["Computer, solo 127.0.0.1:4317"]
        profile["profile.rs<br/>registrazione e cancellazione"]
        playback["playback.rs<br/>ascolti"]
        nearby["nearby.rs, grid.rs e updates.rs<br/>vicinanza, affinità e sole novità"]
        actions["contacts, chats, blocks,<br/>reports e closed<br/>incontri, chat e segnalazioni"]
        memory[("Memoria<br/>brani, celle e versioni inviate")]
        database[("PostgreSQL<br/>profili, incontri, chat, blocchi,<br/>segnalazioni e conversazioni chiuse")]
        cleanup["Pulizie periodiche<br/>memoria ogni minuto, database ogni ora,<br/>esclusi ogni 2 s"]
        admin["Comandi di moderazione"]
        profile <--> database
        profile --> memory
        playback <--> memory
        playback <--> database
        nearby <--> memory
        nearby <--> actions
        nearby <--> database
        actions <--> database
        cleanup --> memory
        cleanup <--> database
        admin <--> database
    end
    device -->|"POST e DELETE /api/me"| profile
    device -->|"PUT /api/me/playback"| playback
    device <-->|"POST /api/me/nearby<br/>POST /api/people/…"| nearby
    page["Pagina web In ascolto<br/>solo con VYBE_DEMO=1"] -->|"GET /api/live ogni 2 s"| playback
```

Il telefono raggiunge il server via USB, con `adb reverse`.

### Dal brano alla pagina

1. **Rilevamento.** L'accesso alle notifiche permette all'app di seguire le sessioni multimediali in background. VYBE considera solo le app selezionate e non legge il contenuto delle notifiche.
2. **Filtro.** Il brano deve essere in riproduzione e avere titolo e artista. Podcast, audiolibri e video vengono scartati se i metadati li indicano come tali. Un'app mista può comunque dichiararli come musica.
3. **Invio.** L'app invia ogni cambiamento, poi ripete l'invio ogni 45 secondi finché il brano è in riproduzione. Se il server non risponde, riprova dopo 15 secondi e poi sempre più di rado, fino a circa 2 minuti.
4. **Visualizzazione.** Con `VYBE_DEMO=1`, la pagina chiede l'elenco ogni 2 secondi, quando è visibile. L'ascolto iniziato più di recente sta in cima.

```mermaid
sequenceDiagram
    participant P as App musicale
    participant A as VYBE Android
    participant S as Server
    participant W as Pagina web
    P->>A: Cambia brano
    A->>A: Controlla app scelta e metadati
    A->>S: PUT profilo e brano, con credenziale
    S->>S: Calcola l'hash della credenziale e valida i dati
    alt Profilo mai registrato
        S-->>A: 404
        A->>S: POST del profilo, poi di nuovo il PUT
    end
    S-->>A: 204
    loop Ogni 45 secondi, finché il brano suona
        A->>S: PUT dello stesso brano
        S-->>A: 204
    end
    loop Ogni 2 secondi, con la demo e la pagina visibile
        W->>S: GET /api/live
        S-->>W: Titolo, artista e avatar
    end
    Note over A,S: Con la condivisione in pausa
    A->>S: PUT profilo senza brano
    S-->>A: 204
    loop Ogni 10 secondi, con il profilo aperto
        A->>S: PUT senza brano, solo per controllo
        S-->>A: 204
    end
```

### Durata di un ascolto

```mermaid
stateDiagram-v2
    state "Visibile nell'elenco" as Visibile
    state "Solo profilo, nessun brano" as Profilo
    state "Escluso, fuori da ogni elenco" as Escluso
    [*] --> Visibile: primo invio con un brano
    [*] --> Profilo: primo invio senza brano
    Visibile --> Visibile: invio ripetuto o brano nuovo
    Visibile --> Profilo: stop, pausa, 100 s senza invii o riavvio del server
    Profilo --> Visibile: nuovo brano
    Visibile --> Escluso: esclusione
    Profilo --> Escluso: esclusione
    Escluso --> Profilo: riammissione
    Visibile --> [*]: cancellazione del profilo
    Profilo --> [*]: cancellazione, o 12 mesi senza richieste
    Escluso --> [*]: cancellazione o 12 mesi, ma l'esclusione resta
```

Ripetere lo stesso brano mantiene la posizione nell'elenco, un brano nuovo la porta in cima. I 12 mesi ripartono a ogni richiesta valida, anche in pausa: basta aprire l'app. Quelle di chi è escluso non li rinnovano. Contano invece solo gli invii del brano per i 100 secondi. Dopo un riavvio del server nessuno risulta in ascolto: ogni brano torna con il primo invio, entro 45 secondi.

### Identità del telefono

Al primo invio l'app crea una chiave nell'Android Keystore e ne ricava una credenziale di 64 cifre esadecimali. Non servono email o password. Il server conserva solo l'hash SHA-256 della credenziale e accetta ogni nuova installazione, senza inviti, fino al limite di profili. La chiave non passa a un telefono nuovo, e l'app chiede ad Android di non copiare nemmeno le preferenze. Disinstallare l'app o cancellarne i dati fa perdere quell'identità, ma il profilo resta sul server fino a 12 mesi: per eliminarlo serve **Cancella profilo**.

Nel database il profilo ha un ID interno, separato dalla credenziale: un altro modo di accedere si potrà aggiungere accanto a questo.

## Intorno a te

È la schermata iniziale dell'app. Mentre è aperta, il telefono invia la posizione e chiede l'elenco ogni 3 secondi. L'ordine dipende da quello che ascolti tu:

1. chi ascolta lo stesso brano, anche in versione dal vivo o rimasterizzata;
2. chi ascolta lo stesso artista, collaborazioni comprese;
3. chi ascolta un artista che hai ascoltato da poco (gli ultimi 30, dimenticati dopo 24 ore senza usare l'app o con un riavvio del server);
4. tutti gli altri.

```mermaid
flowchart TD
    start["Altro telefono"] --> sharing{"Condividete entrambi<br/>e ha un brano attivo?"}
    sharing -->|No| hidden["Non compare"]
    sharing -->|Sì| range{"Stessa cella o adiacente,<br/>con posizioni recenti ed entrambi<br/>entro il limite all'esplorazione?"}
    range -->|No| hidden
    range -->|Sì| blocked{"Uno dei due<br/>ha bloccato l'altro?"}
    blocked -->|Sì| hidden
    blocked -->|No| excluded{"L'altro è escluso<br/>dal server?"}
    excluded -->|Sì| hidden
    excluded -->|No| artist{"Stesso artista<br/>del tuo brano?"}
    artist -->|Sì| song{"Anche stesso titolo?"}
    song -->|Sì| first["1 · Stesso brano"]
    song -->|No| second["2 · Stesso artista"]
    artist -->|No| recent{"Artista che hai<br/>ascoltato da poco?"}
    recent -->|Sì| third["3 · Ascoltato da poco"]
    recent -->|No| fourth["4 · Altri gusti,<br/>comunque visibile"]
    first & second & third & fourth --> shown["Elenco, al massimo 60 persone"]
```

A parità di affinità viene prima l'ascolto più recente. Il genere non conta: le app musicali di solito non lo comunicano.

L'elenco mostra al massimo 60 persone, le prime in quest'ordine.

- **Reciprocità.** Vedi gli altri solo mentre condividi anche tu.
- **Celle.** Il server converte subito la posizione in una cella di circa 100 metri di lato e non conserva le coordinate. Vedi chi sta nella tua cella o in una delle otto intorno: sempre entro 100 metri, mai oltre circa 280. In mezzo dipende da dove cadono i confini. Lungo rare linee est-ovest, dove cambia il numero di colonne, si arriva a circa 365.
- **Confini.** Quando una persona passa in un'altra cella, gli elenchi cambiano dopo 15-45 secondi. Il ritardo è casuale, estratto una volta per passaggio e uguale per tutti: ripetere la richiesta o usare più telefoni non rivela il momento esatto. La prima posizione, la pausa e il blocco hanno effetto subito.
- **Limite all'esplorazione.** Ogni posizione mostra nove celle. Un'installazione può vederne 80 subito, poi altre 320 all'ora; quelle viste nell'ultima ora non contano. A piedi non si raggiunge mai, in auto o in treno sì: l'elenco si svuota, gli altri non ti vedono e l'app lo spiega finché il limite non si ricarica. Le chat continuano. La pausa non lo azzera.
- **ID.** Dopo un'ora in cui una persona non compare nel tuo elenco, al nuovo incontro ha un ID diverso. L'ora dell'ultima comparsa è precisa a 30 secondi. Resta lo stesso se tra voi c'è una nota, una chat o un blocco. I vecchi ID servono solo a bloccare e segnalare, per 30 giorni.
- **Spostamenti.** Sono ammessi fino a 300 km/h, più 300 metri per gli errori del GPS. Uno spostamento più rapido viene ignorato: resta valida la cella precedente, senza rinnovarne la scadenza.
- **Posizione.** Serve quella precisa. L'app la legge e la invia solo da **Intorno a te** e dalle conversazioni, non da **Persone bloccate** o **Conversazioni chiuse**. Resta valida 30 minuti dopo aver chiuso VYBE, così ti vedono anche mentre usi l'app musicale. In background non viene letta: chi si allontana può quindi restare visibile fino a 30 minuti nel posto precedente. Se riapre VYBE altrove prima della scadenza, lo lascia dopo i soliti 15-45 secondi. La pausa ti toglie subito dagli elenchi. L'ultima cella resta al server fino a un'ora dall'ultimo aggiornamento, solo per riconoscere gli spostamenti impossibili.

### Dalla nota alla chat

```mermaid
sequenceDiagram
    participant A as Telefono di Ada
    participant S as Server
    participant L as Telefono di Leo
    loop Ogni 3 secondi, con Intorno a te o una chat aperta
        A->>S: Posizione
        S-->>A: Persone vicine e conversazioni
        L->>S: Posizione
        S-->>L: Persone vicine e conversazioni
    end
    A->>S: Nota per l'ascoltatore vicino
    S->>S: Controlla che sia vicino e senza blocchi
    S-->>A: 204
    S-->>L: Al prossimo aggiornamento, nota senza pseudonimo
    alt Leo risponde
        L->>S: Risposta
        S-->>A: Chat aperta, pseudonimo di Leo
        S-->>L: Chat aperta, pseudonimo di Ada
    else Leo ignora
        L->>S: Ignora
        Note over A: Vede solo "Nota inviata"
    else Leo blocca
        L->>S: Blocca
        Note over A,L: Non si vedono più
    end
```

```mermaid
stateDiagram-v2
    state "Nessun contatto" as Nessuno
    state "Nota in attesa" as Attesa
    state "Nota ignorata" as Ignorata
    state "Chat aperta" as Chat
    state "Bloccati" as Bloccati
    [*] --> Nessuno
    Nessuno --> Attesa: nota, nelle vicinanze
    Attesa --> Chat: risposta
    Attesa --> Ignorata: chi la riceve la ignora
    Ignorata --> Chat: chi l'ha ignorata scrive
    Chat --> Chat: messaggi, a qualsiasi distanza
    Nessuno --> Bloccati: blocco o segnalazione
    Attesa --> Bloccati: blocco o segnalazione
    Ignorata --> Bloccati: blocco o segnalazione
    Chat --> Bloccati: blocco o segnalazione
    Bloccati --> Nessuno: sblocco, di entrambi se reciproco
    note right of Bloccati
        La conversazione sparisce, come quando
        si cancella un profilo.
        Per 7 giorni si può ancora segnalare
    end note
```

- **Nota.** Una sola per persona, di 280 caratteri al massimo, finché non risponde. Chi la riceve può rispondere, ignorarla o bloccare. Chi l'ha scritta non viene avvisato se è ignorata.
- **Chat.** Si apre con la risposta, mostra gli pseudonimi e continua anche a distanza. Restano gli ultimi 50 messaggi.
- **Blocco.** Nasconde le due persone l'una all'altra e chiude la conversazione, che sparisce per entrambe. Si può bloccare o segnalare solo chi è comparso nel proprio elenco o ha scritto una nota, fino a 30 giorni dopo. Un blocco dura finché chi l'ha messo non lo toglie, anche se i profili scadono o chi è bloccato cancella il suo e si registra di nuovo: l'app conserva la chiave. Reinstallare l'app però lo aggira. Il limite è di 200 blocchi a persona: oltre, quelli nuovi vengono rifiutati e l'app lo dice.
- **Sblocco.** Da **Profilo e app**, poi **Persone bloccate**. Può farlo solo chi ha bloccato; se il blocco è reciproco devono farlo entrambi. Chi è stato bloccato in due incontri con ID diversi compare due volte e va sbloccato due volte: unire le voci rivelerebbe che è la stessa persona. La conversazione non torna, e chi aveva già mandato una nota senza risposta non può usare blocco e sblocco per mandarne un'altra.
- **Segnalazione.** Si sceglie un motivo e la persona viene anche bloccata, senza essere avvisata. Con il limite di blocchi raggiunto la segnalazione parte lo stesso. Il server la salva, cifrata, con motivo, ID interni delle due persone, pseudonimo della persona segnalata e gli ultimi 50 messaggi tra le due, con chi li ha scritti. Sono tutti quelli che il server conserva di una chat. Nel terminale compare solo il numero. Non esclude nessuno da sola: decide chi gestisce il server, con i comandi in [Moderazione](#moderazione).
- **Segnalazioni ripetute.** Finché ne resta una aperta della stessa persona contro la stessa persona, il server ne aggiunge un'altra solo se il motivo non è ancora tra quelle aperte o se c'è un messaggio non ancora allegato; quelle già salvate non cambiano. Ognuno può farne al massimo 20 nuove in 24 ore, contando anche quelle chiuse: oltre, la persona viene solo bloccata e la segnalazione va persa. L'app riceve sempre la stessa risposta. Chi cancella il profilo e si registra di nuovo riparte da zero: per impedirlo servono i limiti alle iscrizioni.
- **Conversazioni chiuse.** Un blocco o la cancellazione di un profilo chiude la conversazione, ma per 7 giorni una copia cifrata degli ultimi 50 messaggi resta sul server: chi viene minacciato e subito bloccato può ancora segnalare. In **Profilo e app**, poi **Conversazioni chiuse**, ognuno dei due trova avatar, pseudonimo se la chat era aperta e **Segnala**, senza i messaggi e senza sapere perché la conversazione è finita. Segnalare allega anche i messaggi delle altre conversazioni chiuse con la stessa persona negli ultimi 7 giorni, così bloccare, sbloccare e ricominciare non li nasconde. In tutto i messaggi sono al massimo 100. Se sono di più restano, nell'ordine: la prima conversazione intera, un messaggio della persona segnalata per ciascuna delle altre, poi gli ultimi di ognuna in parti uguali. C'è sempre posto per altre 50 conversazioni: oltre, restano fuori le più vecchie dopo la prima. Se il profilo non c'è più la segnalazione vale lo stesso, senza un blocco. Dopo la segnalazione la voce sparisce, anche oltre il limite delle 20.
- **Cancellazione del profilo.** Da **Profilo e app**, in fondo. Vedi [Dati e cifratura](#cancellazione-del-profilo).

### Segnalare dopo la chiusura

```mermaid
sequenceDiagram
    participant A as Telefono di Ada
    participant S as Server
    participant L as Telefono di Leo
    Note over A,L: Chat aperta
    L->>S: Blocca Ada
    S->>S: Copia cifrata della conversazione, per 7 giorni
    S-->>A: Conversazione chiusa: avatar e pseudonimo, senza messaggi
    A->>S: Segnala, con un motivo
    S->>S: Salva la segnalazione con i messaggi e blocca Leo
    S-->>A: 204
    Note over S: Si legge con il comando segnalazioni mostra
```

Vale anche se Leo, invece di bloccare, cancella il profilo: la segnalazione parte lo stesso, senza un blocco.

### Traffico e rete

- **Solo le novità.** Ogni risposta di `/api/me/nearby` ha una versione, che l'app rimanda alla richiesta successiva. Il server invia solo le chat cambiate da allora, intere, e l'ordine di tutte: quelle che non ci sono più vanno tolte. Con 20 chat piene e nessuna novità la risposta passa da circa 125 KB a 142 byte.
- **Blocchi e conversazioni chiuse.** I due elenchi viaggiano interi, ma solo quando cambiano rispetto a quella versione: se sono uguali valgono `null` e l'app tiene i suoi. Con 200 blocchi e nessuna novità la risposta passa da circa 31 KB a 142 byte. L'app dichiara di accettare i `null` con l'intestazione `Vybe-Partial`: alle app precedenti, che non la inviano, gli elenchi arrivano sempre. Un server precedente la ignora, mentre rifiuterebbe un campo nuovo nella richiesta.
- **Risposte perse.** Il server tiene in memoria l'ultima versione confermata dal telefono e l'ultima inviata. Se una risposta si perde, l'app chiede di nuovo a partire da quella che ha. Se una delle due parti riparte, si torna a un invio completo.
- **Tre file separate.** Brano e profilo, aggiornamenti, messaggi: ognuna in ordine, nessuna aspetta le altre. Blocchi e segnalazioni stanno nella fila dei messaggi.
- **Niente doppioni.** Ogni messaggio ha un codice casuale. Se la risposta non arriva, il testo resta da inviare: riprovare usa lo stesso codice e il server non lo scrive due volte. Il codice vale finché il messaggio è tra gli ultimi 50 della chat.
- **Bozze.** Il testo non inviato, o non ancora confermato, resta anche uscendo dalla chat: una bozza per persona, solo nella memoria del telefono. Sparisce con la conferma, con la fine della conversazione o con un blocco.
- **Server muto.** Con una schermata aperta l'app riprova dopo 3 secondi, poi raddoppia l'attesa fino a circa un minuto; in background parte da 30 secondi e arriva a circa 5 minuti. Aprire una schermata riprova subito. Senza un brano non c'è niente da ripetere: solo mentre **Profilo e app** è aperta l'app controlla ogni 10 secondi che il server risponda, e altrimenti lo segnala. Dopo un errore, riaprirla fa ricontrollare subito.

### Notifiche

Mentre condividi, con VYBE chiusa o in background, l'app chiede ogni 30 secondi se ci sono note o messaggi nuovi, senza inviare la posizione. La notifica mostra il testo, e lo pseudonimo solo se la chat è già aperta. Toccandola si apre la conversazione.

- **Permesso.** Da Android 13 VYBE lo chiede una volta in **Intorno a te**, dopo la posizione. Poi si cambia dalle impostazioni Android.
- **Ritardi.** Il controllo non risveglia il telefono: a schermo spento e senza musica l'avviso può arrivare alla riattivazione.
- **Pausa.** Con la condivisione in pausa non arrivano avvisi.

## Avvio del server

Servono Rust stabile e Docker. Dalla cartella del progetto, la prima volta:

```powershell
$env:DATABASE_URL="postgres://vybe:vybe@127.0.0.1:5432/vybe"
$env:VYBE_KEY_FILE="$HOME\.vybe\chiave"
docker compose up -d --wait
cargo run --locked -- chiave nuova
cargo run --locked
```

Le volte successive salta `chiave nuova`. Le due variabili valgono per il terminale in cui le imposti. Le tabelle vengono create e aggiornate all'avvio.

La pagina **In ascolto** e `/api/live` di norma rispondono 404, perché chiunque raggiunga il server vedrebbe gli ascolti. Per una dimostrazione imposta `$env:VYBE_DEMO="1"` prima dell'avvio e apri [http://127.0.0.1:4317](http://127.0.0.1:4317).

Ctrl+C arresta il server, `docker compose stop` il database. I file in `web` sono incorporati nel programma: riavvia con `cargo run` dopo averli modificati.

| Variabile | Significato |
|---|---|
| `DATABASE_URL` | Indirizzo di PostgreSQL. Obbligatoria |
| `VYBE_KEY_FILE` | File della chiave di cifratura. Obbligatoria |
| `VYBE_PORT` | Porta del server, predefinita 4317. L'app usa sempre la 4317 del telefono: con un'altra adatta il secondo valore di `adb reverse` |
| `VYBE_MAX_PROFILES` | Numero massimo di profili, predefinito 10000 |
| `VYBE_DEMO` | Con `1` attiva la pagina web e `/api/live` |

[compose.yaml](compose.yaml) espone il database solo su 127.0.0.1, con una password nota: va bene in locale, non in rete. Va bene anche un PostgreSQL 17 già installato.

Senza una chiave valida, o con quella di un altro database, il server non parte. Se il database non è ancora pronto, lo aspetta. Se si interrompe dopo, le richieste ricevono 503 entro circa 2 secondi e tutto riprende da solo quando torna; la pagina web (nella demo) continua a mostrare i brani in memoria, che scadono dopo 100 secondi.

Al limite di profili le nuove iscrizioni ricevono 503, quelli esistenti continuano a funzionare. Quando i profili raggiungono l'80% del limite, il server lo scrive nel terminale. È una protezione temporanea: i limiti alle iscrizioni arriveranno con la messa online.

## Dati e cifratura

| Dato | Durata |
|---|---|
| Brano, cella e zone viste | In memoria, al massimo un giorno. Spariscono al riavvio |
| Profilo, note e chat | Finché la persona non cancella il profilo, o 12 mesi senza richieste |
| Incontri | 30 giorni dall'ultima comparsa, salvo nota, chat o blocco |
| Blocchi | Finché chi li ha messi non li toglie o non cancella il proprio profilo |
| Conversazioni chiuse da un blocco o da una cancellazione | Copia degli ultimi 50 messaggi per 7 giorni, solo per una segnalazione |
| Segnalazioni | Finché sono aperte, poi 90 giorni dalla chiusura |
| Esclusioni | Finché chi gestisce il server non riammette la persona, anche senza più un profilo |

La pulizia avviene ogni ora, separata dalle richieste.

### Cancellazione del profilo

Elimina subito profilo, credenziale, incontri, note, chat, blocchi messi dalla persona e dati in memoria. Restano i blocchi messi da altri, con l'hash della credenziale che serve a farli valere, e le segnalazioni. Tolto l'ultimo blocco sparisce anche l'hash, a meno che la persona sia esclusa.

Per 7 giorni resta anche, per ogni persona con cui c'era una conversazione, una copia cifrata di pseudonimo, avatar e ultimi 50 messaggi. Serve solo se quella persona fa una segnalazione. Un profilo eliminato dopo 12 mesi senza richieste non lascia copie.

L'app cancella preferenze e notifiche solo dopo la conferma del server. La chiave resta fino alla disinstallazione, o chi è bloccato o escluso tornerebbe come un'altra persona registrandosi di nuovo. Senza blocchi né esclusione il server non riconosce chi torna. Se la risposta si perde lo scopre al primo invio successivo, e completa la cancellazione. Un profilo nasce solo con `POST /api/me`: un brano inviato in ritardo riceve 404 e non lo ricrea.

### Chiave

Messaggi, comprese le copie delle conversazioni chiuse, pseudonimi, testi delle segnalazioni e brani salvati in incontri e blocchi sono cifrati con XChaCha20-Poly1305, con un nonce casuale per ogni valore. Ogni valore è legato alla sua tabella, colonna e riga: modificato o spostato, viene rifiutato e la richiesta riceve 500. Cosa resta in chiaro è in [Privacy](docs/privacy.md#cifratura).

> **Senza la chiave i dati cifrati sono persi per sempre.** Conservane una copia, ma non insieme ai backup del database: chi ha entrambi legge tutto.

Per sostituirla, con il server spento:

```powershell
cargo run --locked -- chiave sostituisci
```

Il comando aggiunge una chiave nuova al file, cifra di nuovo tutto e toglie la vecchia, che finisce in un file accanto con il suffisso `.vecchia-` e il numero di versione. Serve solo per leggere i backup fatti fino a quel momento: spostala altrove o eliminala. Se il comando si interrompe, ripetilo: riprende da dove era arrivato. Poi aggiorna la copia della chiave.

### Moderazione

I comandi funzionano anche con il server acceso, da un altro terminale con le stesse `DATABASE_URL` e `VYBE_KEY_FILE`:

```powershell
cargo run --locked -- segnalazioni           # quelle aperte, con il numero della persona. Prima "sembra minorenne"
cargo run --locked -- segnalazioni mostra 3  # tutto, compresa la conversazione, e le altre sulla stessa persona
cargo run --locked -- segnalazioni chiudi 3  # solo questa. Verrà eliminata dopo 90 giorni
cargo run --locked -- escludi 12             # la persona 12
cargo run --locked -- riammetti 12
cargo run --locked -- esclusi
```

`mostra` riporta i messaggi tra le due persone, al massimo 100, con chi li ha scritti; le segnalazioni salvate prima di questa versione hanno solo l'ultimo della persona segnalata. Le copie delle conversazioni chiuse non compaiono in nessun comando finché nessuno le segnala. In fondo `mostra` aggiunge le altre segnalazioni sulla stessa persona, di chiunque, aperte e chiuse: numero, data, motivo, stato e ultimo messaggio. Parte dalla più recente, si ferma a 20 e dice quante altre ce ne sono. `chiudi` elenca quelle sulla stessa persona ancora aperte, che vanno chiuse una per una. Chi cancella il profilo e si registra di nuovo di solito ha un altro numero: le segnalazioni di prima non compaiono tra le sue.

Chi è escluso sparisce dagli elenchi e dalle chat degli altri al loro aggiornamento successivo, e dalla memoria del server entro circa 2 secondi. Ogni sua richiesta riceve 403 con `EXCLUDED`, tranne la cancellazione del profilo. L'app lo spiega e smette di chiedere: ricontrolla solo quando si apre una schermata. Chat e blocchi non vengono eliminati, e tornano con la riammissione.

L'esclusione resta anche se la persona cancella il profilo: il server conserva solo il numero interno e l'hash della credenziale, e l'app non elimina la chiave. Chi reinstalla l'app ottiene però un'altra credenziale: per fermarlo servono i limiti alle iscrizioni. Se una persona segnalata cancella il profilo prima di essere esclusa e nessuno la blocca più, il server non ne ha più l'hash e non può escluderla.

## Simulazione senza telefono

Con Node 22 o successivo:

```powershell
node tests/simula.mjs          # demo continua, Ctrl+C per uscire
node tests/simula.mjs 60       # demo di 60 secondi
node tests/simula.mjs --prova  # prova automatica con esito
```

La demo usa il server già avviato con `VYBE_DEMO=1`, oppure ne avvia uno sulla porta 4317 o su `VYBE_PORT`, con `DATABASE_URL` e `VYBE_KEY_FILE` come sopra. Sei telefoni finti cambiano brano e vanno in pausa: segui i cambiamenti nella pagina web. Cinque stanno entro 60 metri dalla posizione degli emulatori e rispondono alle note, il sesto è a 300 metri. Alla fine cancellano i loro profili.

La prova automatica dura circa due minuti. Le basta `DATABASE_URL`: usa un server, un database e una chiave propri, che elimina alla fine. Verifica ordine, pausa, vicinanza, ritardo ai confini, spostamenti impossibili, ID opachi, note, risposta persa, invio ripetuto, segnalazione, sblocco, esclusione a server acceso, dati non validi, riavvio, cancellazione del profilo, segnalazione di chi si è cancellato, limite di profili e pagina disattivata.

I telefoni finti simulano solo le richieste HTTP: il codice dell'app Android non viene eseguito. Per quello serve l'emulatore.

## Prova di carico

```powershell
node tests/carico.mjs                # 1000 telefoni per 60 secondi, in gruppi da 20
node tests/carico.mjs 200 30         # 200 telefoni per 30 secondi
node tests/carico.mjs 200 30 50      # in gruppi da 50
node tests/carico.mjs 3000 60 tutti  # tutti nello stesso posto
```

Compila il server ottimizzato, usa un database proprio e riporta tempi di risposta ed errori. Ogni telefono chiede un aggiornamento ogni 3 secondi, ripete il brano ogni 45 e scrive un messaggio ogni 30. Si vedono tra loro solo i telefoni dello stesso gruppo.

Risultato su un Ryzen 7 9800X3D con PostgreSQL 17 sullo stesso computer: 23.307 richieste in 60 secondi, 388 al secondo, nessun errore.

| Richiesta | Mediana | 95% | 99% | Massimo |
|---|---|---|---|---|
| Aggiornamento | 2 ms | 3 ms | 4 ms | 11 ms |
| Messaggio | 2 ms | 3 ms | 5 ms | 21 ms |
| Brano | 1 ms | 1 ms | 1 ms | 3 ms |

Con più telefoni e gruppi più grandi, su tutte le richieste e con due giri da 60 secondi per riga:

| Telefoni | Gruppi | Mediana | 99% | Errori |
|---|---|---|---|---|
| 1000 | da 20 | 2-3 ms | 6 ms | 0 |
| 1000 | tutti insieme | 3 ms | 7-8 ms | 0 |
| 3000 | da 20 | 3-4 ms | 8-13 ms | 0 |
| 3000 | tutti insieme | 5-7 ms | 20-37 ms | 0 |

I tempi non comprendono rete e HTTPS, e ogni telefono finto riusa la stessa connessione. Su un VPS vanno misurati di nuovo.

## Emulatore Android

```powershell
node tests/emulatore.mjs          # apre l'emulatore, da usare a mano
node tests/emulatore.mjs --altro  # secondo telefono, con il primo già aperto
node tests/emulatore.mjs --breve  # prova automatica breve, senza finestra
node tests/emulatore.mjs --prova  # prova automatica completa, circa 20 minuti
```

Lo script compila e installa VYBE e **Lettore finto**, una piccola app che pubblica una sessione multimediale senza audio. Per farsi riconoscere usa l'identificativo di Deezer: in VYBE seleziona Deezer e non installarla su un telefono personale.

Con due telefoni, o con `node tests/simula.mjs` in un altro terminale, puoi provare note e chat. Chiudi per ultimo il primo: tiene acceso il server.

Le prove automatiche sono due. Dopo una modifica basta la breve: si ferma dopo registrazione, persone vicine, note, chat e bozze. Per arrivare a un altro passaggio indica una parte del suo nome, per esempio `--breve "podcast"`; con un testo che non esiste li elenca tutti. I passaggi precedenti vengono comunque eseguiti, perché ognuno parte da dove finisce l'altro. Quella completa serve solo se la breve trova un problema, per capirne la causa.

La prova completa usa l'app vera e controlla registrazione, permesso, persone vicine, nota e chat, segnalazione e sblocco, cambio di brano in background, notifica di un messaggio, podcast, pausa, invio ripetuto, riavvio del processo, scollegamento, server irraggiungibile visto dal profilo, nuovo controllo quando lo si riapre, limite all'esplorazione, riavvio del server, messaggi durante un aggiornamento lento, risposta persa, bozze, attese crescenti, esclusione, segnalazione delle conversazioni chiuse in italiano e inglese, cancellazione del profilo e revoca del permesso. L'accesso alle notifiche viene concesso via `adb`, non dalle impostazioni; la posizione dalla finestra di Android. Come la simulazione, usa un database e una chiave propri. Schermate e registri finiscono in `target/emulatore`.

Servono JDK 17 e un SDK con `platform-tools`, `platforms;android-36`, `build-tools;36.0.0`, `emulator` e `system-images;android-36;default;x86_64`. Senza `ANDROID_HOME` e `JAVA_HOME` lo script li cerca in `../vybe-tools`. I dispositivi virtuali sono in `target/avd`: `cargo clean` li elimina e lo script li ricrea.

Gli emulatori usano Android 16. Per provare Android 15, con la sua immagine installata:

```powershell
$env:VYBE_API=35; node tests/emulatore.mjs --prova; Remove-Item Env:VYBE_API
```

## Telefono Android

Servono JDK 17, SDK Android 36 con `adb` e `build-tools;36.0.0`, e un telefono con Android 8 o successivo. Imposta `JAVA_HOME` e `ANDROID_HOME` sulle rispettive cartelle, oppure apri `android` con Android Studio.

1. Attiva il debug USB sul telefono e collegalo. Dalla cartella `android` compila e installa l'app:

   ```powershell
   .\gradlew.bat assembleDebug
   adb install -r build/outputs/apk/debug/vybe-debug.apk
   ```

2. Con il server avviato, inoltra la porta: `adb reverse tcp:4317 tcp:4317`. Con più telefoni ripeti il comando per ciascuno con `adb -s <seriale>`.
   L'indirizzo del server si decide compilando e vale `http://127.0.0.1:4317` se non lo indichi: `.\gradlew.bat assembleDebug "-PvybeServer=https://esempio.it"`. Senza HTTPS è ammesso solo 127.0.0.1. Per ora il server accetta comunque solo richieste locali.
3. Apri VYBE, conferma l'età, scegli pseudonimo, avatar e app musicali.
4. Consenti l'accesso alle notifiche dalle impostazioni Android e avvia la condivisione.
5. Si apre **Intorno a te**: consenti la posizione precisa.

App supportate: Spotify, YouTube Music, Apple Music, Amazon Music, TIDAL e Deezer. Pseudonimo e avatar si cambiano toccando il tuo avatar, poi **Modifica profilo**.

Alla fine metti in pausa la condivisione, revoca l'accesso alle notifiche ed esegui `adb reverse --remove tcp:4317`.

## API locale

| Richiesta | Credenziale | Effetto |
|---|---|---|
| `POST /api/me` | `Bearer`, 64 cifre esadecimali minuscole | Registra il profilo: `{"name":"Echo","avatar":2,"adult":true}`. 503 al limite di profili |
| `DELETE /api/me` | La stessa | Cancella il profilo |
| `PUT /api/me/playback` | La stessa | Aggiorna profilo e brano del telefono |
| `GET /api/me/playback` | La stessa | Rilegge i propri dati |
| `POST /api/me/nearby` | La stessa | Aggiorna la posizione (`{"place":{"lat":45.46,"lon":9.19}}` o `null`) e restituisce persone vicine, conversazioni, persone bloccate e, in `closed`, le conversazioni chiuse ancora da segnalare, senza messaggi. `visible` è `false` senza una posizione recente, in pausa o oltre il limite all'esplorazione. Con `"since"` uguale all'ultima `version` ricevuta, `chats` contiene solo le chat cambiate e `order` tutte quelle rimaste, o `null` se non ne è cambiata nessuna. Se c'è anche l'intestazione `Vybe-Partial`, `blocked` e `closed` sono `null` quando non sono cambiati. `limited` è `true` oltre il limite all'esplorazione |
| `POST /api/people/{id}/note` | La stessa | Scrive una nota o un messaggio: `{"text":"Ciao","code":"…"}`. `code` sono 32 cifre esadecimali casuali, nuove per ogni messaggio e uguali se lo si ripete. 409 per una seconda nota senza risposta, 404 per una prima nota a chi non è più vicino |
| `POST /api/people/{id}/ignore` | La stessa | Ignora la nota ricevuta |
| `POST /api/people/{id}/block` | La stessa | Blocca la persona. 507 se è stato raggiunto il limite di blocchi |
| `POST /api/people/{id}/unblock` | La stessa | Toglie il proprio blocco |
| `POST /api/people/{id}/report` | La stessa | Segnala e blocca: `{"reason":"spam"}`, oppure `harassment`, `minor`, `other`. Con 507 il blocco non è riuscito, la segnalazione vale lo stesso. Per 7 giorni dalla chiusura di una conversazione funziona anche se la persona ha cancellato il profilo, senza bloccare nessuno. La risposta non dice se ne è stata creata una nuova |
| `GET /api/live` | Nessuna | Solo con `VYBE_DEMO=1`. Elenca titolo, artista e avatar degli ascolti attivi, dal più recente |

Senza un profilo registrato ogni altra richiesta con credenziale riceve 404. Chi è escluso riceve 403 con `EXCLUDED`, tranne che per `DELETE /api/me`. Con il database non disponibile riceve 503.

`{id}` è una stringa casuale di 32 cifre esadecimali, diversa per ogni coppia: due telefoni vedono la stessa persona con ID differenti. Arriva dal campo `person` di `/api/me/nearby`. Dopo un'ora senza comparire vale solo per `block`, `unblock` e `report`, fino a 30 giorni dall'ultima comparsa: le risposte sono identiche che la persona sia vicina, lontana o in pausa, e il blocco mostra avatar e brano di allora. Il server ricorda fino a 2.000 incontri per telefono; oltre elimina i più vecchi. Con un ID inesistente, scaduto, ricevuto da un altro telefono o di chi ha cancellato il profilo, la risposta è 404, tranne che per `report` nei 7 giorni dopo la chiusura di una conversazione.

Esempio di corpo per il `PUT`. Senza un brano, `song` è `null`:

```json
{
  "name": "Echo",
  "avatar": 2,
  "adult": true,
  "sharing": true,
  "song": { "title": "Midnight City", "artist": "M83" }
}
```

Il server rifiuta campi sconosciuti, corpi oltre 2 KB e richieste con un `Host` diverso da `localhost` o `127.0.0.1`.

## Struttura

| Percorso | Contenuto |
|---|---|
| [src/main.rs](src/main.rs) | Avvio, comandi, controllo dell'host e intestazioni di sicurezza |
| [src/app.rs](src/app.rs) | Stato condiviso dalle richieste, una alla volta per telefono |
| [src/now.rs](src/now.rs) | Istante di una richiesta, per la memoria e per il database |
| [src/database.rs](src/database.rs) | Connessioni, errori, attese e pulizia periodica |
| [src/seal.rs](src/seal.rs) | Cifratura e file della chiave |
| [src/rotate.rs](src/rotate.rs) | Sostituzione della chiave |
| [src/profile.rs](src/profile.rs) | Identità, registrazione, scadenza, cancellazione ed esclusione |
| [src/playback.rs](src/playback.rs) | Brani attuali, in memoria, ed elenco degli ascolti |
| [src/grid.rs](src/grid.rs) | Celle, vicinanza, ritardo ai confini, controllo degli spostamenti e limite all'esplorazione |
| [src/nearby.rs](src/nearby.rs) | Persone vicine, affinità e richieste sulle persone |
| [src/contacts.rs](src/contacts.rs) | Incontri e ID temporanei |
| [src/chats.rs](src/chats.rs) | Note e chat |
| [src/updates.rs](src/updates.rs) | Che cosa ha già ogni telefono |
| [src/blocks.rs](src/blocks.rs) | Blocchi, indipendenti dai profili |
| [src/reports.rs](src/reports.rs) | Blocco, sblocco e segnalazioni |
| [src/closed.rs](src/closed.rs) | Copie delle conversazioni chiuse, per 7 giorni, e messaggi allegati alle segnalazioni |
| [src/tests.rs](src/tests.rs) | Prove con il database |
| [migrations](migrations) | Schema del database |
| [examples/database.rs](examples/database.rs) | Database usa e getta per le prove con Node |
| [src/web.rs](src/web.rs) | File della pagina incorporati nel server |
| [web](web) | Pagina In ascolto, in italiano e inglese |
| [android/src/main](android/src/main) | App Android, in italiano e inglese |
| [android/src/test](android/src/test) | Prove dell'app senza emulatore: brani, rete, bozze e messaggi di errore |
| [android/finto](android/finto) | Lettore musicale finto per l'emulatore |
| [web/BRICOLAGE-LICENSE.txt](web/BRICOLAGE-LICENSE.txt) | Licenza del carattere Bricolage Grotesque, usato da pagina e app |
| [tests](tests) | Prova nel browser e nell'emulatore, telefoni simulati, prova di carico e confronto delle traduzioni |

## Verifiche

Con Node 22 o successivo, Chrome e `DATABASE_URL` impostata. Ogni prova crea ed elimina il proprio database, senza toccare quello indicato: serve un utente che possa crearne.

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
node --test tests/strings.mjs
node tests/browser.mjs
node tests/simula.mjs --prova
cd android
.\gradlew.bat testDebugUnitTest lintDebug
```

`cargo test nothing_new -- --nocapture` mostra i byte inviati con 20 chat piene e nessuna novità, prima e dopo. `cargo test two_hundred -- --nocapture` fa lo stesso con 200 blocchi.

`CHROME_PATH` indica un altro eseguibile di Chrome. [GitHub Actions](.github/workflows/verifiche.yml) ripete le verifiche e compila l'APK a ogni push e pull request.

Con `--warning-mode all` Gradle segnala `Configuration.setVisible`: la chiamata è nel plugin Kotlin incluso in quello Android, non nei file di VYBE.

La prova nell'emulatore si esegue solo in locale. Spotify, la concessione del permesso dalle impostazioni e le notifiche a schermo spento sono stati provati anche su un tablet Samsung con Android 14, collegato via USB. Lo stesso tablet è stato provato insieme a due emulatori. Restano da verificare su un telefono reale, senza cavo e in Wi-Fi, le altre app musicali, le notifiche a schermo spento, le limitazioni in background degli altri produttori e il consumo di batteria.
