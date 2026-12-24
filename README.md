# VYBE · Cosa si ascolta intorno a te

[Roadmap](ROADMAP.md) · [Privacy](docs/privacy.md) · [Anteprima](docs/ascolti-it.png)

L'app Android rileva il brano in riproduzione e lo invia a un server locale. La pagina web mostra gli ascolti attivi con titolo, artista e avatar, senza pseudonimi.

È un prototipo da usare sul proprio computer: il server risponde solo su `127.0.0.1` e i telefoni si collegano via USB. La versione precedente, con stanze temporanee e note reciproche, resta nella cronologia fino al commit `64e2ab0`.

## Avvio del server

Con Rust stabile, dalla cartella del progetto:

```powershell
cargo run --locked
```

Apri [http://127.0.0.1:4317](http://127.0.0.1:4317). `VYBE_PORT` cambia la porta, ma l'app Android usa sempre la 4317 del telefono. Ctrl+C arresta il server e cancella tutti i dati, che stanno solo in memoria. I file in `web` sono incorporati nel programma: riavvia con `cargo run` dopo averli modificati.

## Telefono Android

Servono JDK 17, SDK Android 35 e un telefono con Android 8 o successivo.

1. Dalla cartella `android` compila e installa l'app:

   ```powershell
   .\gradlew.bat assembleDebug
   adb install -r build/outputs/apk/debug/vybe-debug.apk
   ```

2. Con il debug USB attivo e il server avviato, collega la porta: `adb reverse tcp:4317 tcp:4317`. Con più telefoni ripeti il comando per ciascuno con `adb -s <seriale>`.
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

Senza aggiornamenti un brano sparisce dopo 100 secondi e l'intera installazione viene dimenticata dopo 24 ore, al primo aggiornamento successivo di un telefono. Il server accetta al massimo 256 installazioni.

## Verifiche

Con Node 22 o successivo e Chrome:

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
node --test tests/strings.mjs
node tests/browser.mjs
cd android
.\gradlew.bat testDebugUnitTest lintDebug
```

`CHROME_PATH` indica un altro eseguibile di Chrome. La prova nel browser simula i telefoni via HTTP. Il rilevamento reale dei brani richiede un telefono.
