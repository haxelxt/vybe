# VYBE · Cosa si ascolta intorno a te

[Roadmap](ROADMAP.md) · [Privacy](docs/privacy.md)

VYBE vuole far incontrare persone con gli stessi gusti musicali: rileva cosa ascolti, mostra chi ascolta le stesse cose e permette di mandargli una nota. Se l'altro risponde, si apre una chat. Non è un'app di incontri.

**Oggi funziona la prima parte.** L'app Android rileva il brano in riproduzione e lo invia a un server locale. Una pagina web mostra gli ascolti attivi con titolo, artista e avatar, senza pseudonimi. Affinità, note e chat non esistono ancora.

<img src="docs/ascolti-it.png" alt="La pagina In ascolto con due brani, ciascuno con copertina disegnata, titolo, artista e avatar" width="260">

## Stato del progetto

| Fase | Stato | Cosa c'è e cosa manca |
|---|---|---|
| 1. App Android e invio dei brani | Provata nell'emulatore, da provare su un telefono | Rilevamento, pausa, profilo, identità per installazione e Gradle wrapper |
| 2. Affinità, note e dati persistenti | Da fare | Il server tiene tutto in memoria, senza storico degli ascolti né cancellazione del profilo su richiesta |
| 3. Schermate e notifiche delle note | Da fare | Esiste solo l'elenco anonimo degli ascolti, nel browser |
| 4. Chat | Da fare | Mancano anche blocco e segnalazione |
| 5. Prova tra amici | Da fare | Il server risponde solo in locale, senza HTTPS, inviti o limiti di frequenza |

Le stanze e le note reciproche della versione precedente sono state rimosse. Restano nella cronologia fino al commit `64e2ab0`.

## Come funziona

```mermaid
flowchart LR
    subgraph phone["Telefono Android"]
        player["App musicale scelta"]
        bridge["Bridge<br/>legge il brano"]
        music["Music<br/>filtra e ripulisce"]
        device["Device<br/>aggiunge la credenziale e invia"]
        setup["Setup<br/>profilo, app e pausa"]
        player -->|sessione multimediale| bridge
        bridge <--> music
        bridge --> device
        setup -->|preferenze| bridge
    end
    subgraph computer["Computer, solo 127.0.0.1:4317"]
        api["Server Rust/Axum"]
        memory[("Memoria<br/>max 256 installazioni")]
        page["Pagina web In ascolto"]
        api <--> memory
        page -->|"GET /api/live ogni 2 s"| api
    end
    device -->|"PUT /api/me/playback<br/>via USB, adb reverse"| api
```

### Dal brano alla pagina

1. **Rilevamento.** L'accesso alle notifiche permette all'app di seguire le sessioni multimediali in background. VYBE considera solo le app selezionate e non legge il contenuto delle notifiche.
2. **Filtro.** Il brano deve essere in riproduzione e avere titolo e artista. Podcast, audiolibri e video vengono scartati se i metadati li indicano come tali. Un'app mista può comunque dichiararli come musica.
3. **Invio.** L'app invia ogni cambiamento, poi ripete l'invio ogni 45 secondi finché il brano è in riproduzione. Se il server non risponde, riprova dopo 15 secondi.
4. **Visualizzazione.** La pagina chiede l'elenco ogni 2 secondi, quando è visibile. L'ascolto iniziato più di recente sta in cima.

```mermaid
sequenceDiagram
    participant P as App musicale
    participant A as VYBE Android
    participant S as Server
    participant W as Pagina web
    P->>A: Cambia brano
    A->>A: Controlla app scelta e metadati
    A->>S: PUT profilo e brano, con credenziale
    S->>S: Valida i dati e calcola l'hash della credenziale
    S-->>A: 204
    loop Ogni 45 secondi, finché il brano suona
        A->>S: PUT dello stesso brano
        S-->>A: 204
    end
    loop Ogni 2 secondi, se la pagina è visibile
        W->>S: GET /api/live
        S-->>W: Titolo, artista e avatar
    end
    Note over A,S: Con la condivisione in pausa
    A->>S: PUT profilo senza brano
    S-->>A: 204
```

### Durata di un ascolto

```mermaid
stateDiagram-v2
    state "Visibile nell'elenco" as Visibile
    state "Solo profilo, nessun brano" as Profilo
    [*] --> Visibile: primo invio con un brano
    [*] --> Profilo: primo invio senza brano
    Visibile --> Visibile: invio ripetuto o brano nuovo
    Visibile --> Profilo: stop, pausa o 100 s senza invii
    Profilo --> Visibile: nuovo brano
    Profilo --> [*]: 24 ore senza invii
```

Ripetere lo stesso brano mantiene la posizione nell'elenco, un brano nuovo la porta in cima. L'eliminazione dopo 24 ore avviene al primo aggiornamento successivo di un telefono qualsiasi. L'arresto del server cancella subito tutto.

### Identità del telefono

Al primo invio l'app crea una chiave nell'Android Keystore e ne ricava una credenziale di 64 cifre esadecimali. Non servono email o password. Il server conserva solo l'hash SHA-256 della credenziale e accetta ogni nuova installazione, senza inviti. Disinstallare l'app o cancellarne i dati fa perdere quell'identità.

## Cosa è previsto

Questo percorso **non è ancora implementato**:

```mermaid
flowchart LR
    history["Artisti ascoltati<br/>negli ultimi 7 giorni"] --> match{"Abbastanza artisti<br/>in comune?"}
    match -->|No| hidden["Nessun suggerimento"]
    match -->|Sì| people["Persona affine<br/>nella schermata principale"]
    people --> note["Invio di una nota"]
    note --> alert["Notifica a chi la riceve"]
    alert -->|Ignora| stop["Nessuna chat"]
    alert -->|Risponde| chat["Chat di solo testo"]
```

Per la prima prova la soglia sarà configurabile, con valore iniziale di un artista in comune, e nessuno condividerà la posizione. Blocco e segnalazione saranno disponibili da profili, note e chat.

## Avvio del server

Con Rust stabile, dalla cartella del progetto:

```powershell
cargo run --locked
```

Apri [http://127.0.0.1:4317](http://127.0.0.1:4317). `VYBE_PORT` cambia la porta del server. L'app usa sempre la 4317 del telefono: con un'altra porta adatta il secondo valore di `adb reverse`.

Ctrl+C arresta il server. I file in `web` sono incorporati nel programma: riavvia con `cargo run` dopo averli modificati.

## Simulazione senza telefono

Con Node 22 o successivo:

```powershell
node tests/simula.mjs          # demo continua, Ctrl+C per uscire
node tests/simula.mjs 60       # demo di 60 secondi
node tests/simula.mjs --prova  # prova automatica con esito
```

La demo usa il server già avviato, oppure ne avvia uno sulla porta 4317 o su `VYBE_PORT`. Sei telefoni finti cambiano brano e vanno in pausa: segui i cambiamenti nella pagina web. La prova automatica usa un server isolato e verifica ordine, pausa, dati non validi, limite di 256 installazioni e riavvio.

I telefoni finti simulano solo le richieste HTTP: il codice dell'app Android non viene eseguito. Per quello serve l'emulatore.

## Emulatore Android

```powershell
node tests/emulatore.mjs          # apre l'emulatore, da usare a mano
node tests/emulatore.mjs --prova  # prova automatica senza finestra, circa 5 minuti
```

Lo script compila e installa VYBE e **Lettore finto**, una piccola app che pubblica una sessione multimediale senza audio. Per farsi riconoscere usa l'identificativo di Deezer: in VYBE seleziona Deezer e non installarla su un telefono personale.

La prova automatica usa l'app vera e controlla registrazione, permesso, cambio di brano in background, podcast, pausa, invio ripetuto, riavvio del processo, scollegamento e revoca del permesso. Il permesso viene concesso via `adb`, non dalle impostazioni. Schermate e registri finiscono in `target/emulatore`.

Servono JDK 17 e un SDK con `platform-tools`, `platforms;android-35`, `build-tools;34.0.0`, `emulator` e `system-images;android-35;default;x86_64`. Senza `ANDROID_HOME` e `JAVA_HOME` lo script li cerca in `../vybe-tools`. Il dispositivo virtuale è in `target/avd`: `cargo clean` lo elimina e lo script lo ricrea.

## Telefono Android

Servono JDK 17, SDK Android 35 con `adb` e un telefono con Android 8 o successivo. Imposta `JAVA_HOME` e `ANDROID_HOME` sulle rispettive cartelle, oppure apri `android` con Android Studio.

1. Attiva il debug USB sul telefono e collegalo. Dalla cartella `android` compila e installa l'app:

   ```powershell
   .\gradlew.bat assembleDebug
   adb install -r build/outputs/apk/debug/vybe-debug.apk
   ```

2. Con il server avviato, inoltra la porta: `adb reverse tcp:4317 tcp:4317`. Con più telefoni ripeti il comando per ciascuno con `adb -s <seriale>`.
3. Apri VYBE, conferma l'età, scegli pseudonimo, avatar e app musicali.
4. Consenti l'accesso alle notifiche dalle impostazioni Android e avvia la condivisione.

App supportate: Spotify, YouTube Music, Apple Music, Amazon Music, TIDAL e Deezer. Pseudonimo e avatar si cambiano da **Modifica profilo**.

Alla fine metti in pausa la condivisione, revoca l'accesso alle notifiche ed esegui `adb reverse --remove tcp:4317`.

## API locale

| Richiesta | Credenziale | Effetto |
|---|---|---|
| `PUT /api/me/playback` | `Bearer`, 64 cifre esadecimali minuscole | Aggiorna profilo e brano del telefono |
| `GET /api/me/playback` | La stessa | Rilegge i propri dati |
| `GET /api/live` | Nessuna | Elenca titolo, artista e avatar degli ascolti attivi, dal più recente |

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
| [src/main.rs](src/main.rs) | Avvio, controllo dell'host e intestazioni di sicurezza |
| [src/playback.rs](src/playback.rs) | API, validazione, scadenze ed elenco degli ascolti |
| [src/web.rs](src/web.rs) | File della pagina incorporati nel server |
| [web](web) | Pagina In ascolto, in italiano e inglese |
| [android/src/main](android/src/main) | App Android, in italiano e inglese |
| [android/finto](android/finto) | Lettore musicale finto per l'emulatore |
| [tests](tests) | Prova nel browser e nell'emulatore, telefoni simulati e confronto delle traduzioni |

## Verifiche

Con Node 22 o successivo e Chrome:

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
node --test tests/strings.mjs
node tests/browser.mjs
node tests/simula.mjs --prova
cd android
.\gradlew.bat testDebugUnitTest lintDebug
```

`CHROME_PATH` indica un altro eseguibile di Chrome. [GitHub Actions](.github/workflows/verifiche.yml) ripete le verifiche e compila l'APK a ogni push e pull request.

La prova nell'emulatore si esegue solo in locale. Restano da verificare su un telefono reale le app musicali vere, la concessione del permesso dalle impostazioni, le limitazioni in background dei produttori e il consumo di batteria.
