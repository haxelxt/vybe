# VYBE Lab 0.1.0

[Roadmap](ROADMAP.md) · [Anteprima su smartphone simulato](docs/qui-vicino.png)

VYBE mostra i brani condivisi dalle persone vicine. Tocca una copertina per aprire il dettaglio oppure invia una nota direttamente dall’elenco. Il pulsante **Radar** apre la vista illustrativa. La barra inferiore contiene il tuo brano e le note ricevute.

Prototipo locale di un radar musicale. Axum e Tokio eseguono il server Rust. HTML, CSS e JavaScript sono incorporati nell'eseguibile. Non servono database, servizi musicali o telefoni.

## Avvio

Da PowerShell, nella cartella del progetto, esegui `cargo run --locked` con Rust stabile. Se le dipendenze sono già in cache, puoi usare anche `cargo run --locked --offline`. Apri [VYBE Lab](http://127.0.0.1:4317/). Il server ascolta solo su localhost. Arrestalo con Ctrl+C nella console di avvio.

Se il server è già in esecuzione puoi aprire direttamente la pagina. Per fermare un'istanza avviata senza console, dalla cartella vybe usa PowerShell e verifica che il percorso corrisponda al progetto.

```powershell
Get-Process -Name vybe | Select-Object Id,Path
```

Per interrompere solo il processo di questa build locale usa

```powershell
$exe = (Resolve-Path .\target\debug\vybe.exe).Path
Get-Process -Name vybe | Where-Object { $_.Path -eq $exe } | Stop-Process
```

Riavvia con Cargo dopo modifiche ai file web. Lo stato è in memoria e il riavvio ripristina la simulazione.

## Prova in due schede

1. Apri [Alex](http://127.0.0.1:4317/?user=0), tocca l’avatar in alto a destra e scegli **Apri ↗** accanto a Giulia.
2. Nella scheda di Alex premi la nota accanto al brano di Giulia. Nella scheda di Giulia premi il contatore in basso per vedere il mittente. Un secondo clic di Alex annulla la nota.
3. Come Giulia tocca il tuo brano nella barra inferiore per modificare titolo, artista e copertina. Le note appartengono alla singola condivisione e si azzerano quando cambia. La simulazione non riproduce audio.
4. Nel simulatore di Giulia imposta Est a 200, Nord a 0 e premi **Sposta**. Con Alex alla posizione iniziale Giulia esce dai 150 m e compare a 1 km. Usa **Ripristina** per annullare lo spostamento.
5. Premendo **Visibile** sospendi la scoperta in entrambe le direzioni per quel profilo e ritiri tutte le note inviate.

## Limiti

I sette profili sono attori di prova sempre presenti, anche quando chiudi la scheda. Chi ha accesso al simulatore può controllarli tutti. Nessuna autenticazione. Non esporre il servizio su Internet e usa solo dati fittizi.

Le coordinate sono metri su un piano locale. Il server include le persone sul bordo del cerchio. Il raggio è un filtro di chi guarda. Le icone sul radar hanno posizioni illustrative senza direzione geografica. L’elenco segue l’ID dei profili. Raggi e fasce possono comunque rivelare la posizione, come spiega l’[analisi della privacy](docs/privacy.md). La pagina attiva tenta una lettura ogni 1,25 secondi se libera. Le richieste scadono dopo 8 secondi. Nessun accesso a GPS, geofencing nativo, Bluetooth o API musicali. Nessun match o messaggio.

## Verifiche

```powershell
cargo test --locked --offline
cargo clippy --locked --offline --all-targets -- -D warnings
```

### Prove del client

Con Rust stabile, Node.js 22 o successivo e Google Chrome installati, esegui `node tests/browser.mjs` dalla radice del repository. Su Windows lo script cerca Chrome in Program Files, sugli altri sistemi cerca `google-chrome` nel PATH. Per indicare un eseguibile diverso imposta `CHROME_PATH`.

Il comando compila in `target/browser`, usa un profilo temporaneo di Chrome e ripete due volte le tre dimensioni. Ogni scenario avvia una nuova simulazione su 127.0.0.1 con porta libera assegnata dal sistema e la arresta per provare la disconnessione. Il riavvio ripristina i dati iniziali senza intervenire sulla sessione normale.

Per verificare separatamente il polling esegui `node --test tests/polling.mjs`. GitHub Actions esegue entrambe le suite, i test Rust e Clippy a ogni push e pull request.

## Prova Android via USB (sperimentale)

1. Avvia la versione aggiornata con cargo run --locked --offline sulla porta 4317 dopo aver chiuso eventuali versioni precedenti. Per tenere aperta una vecchia sessione usa $env:VYBE_PORT='14317' e cargo run --locked --offline --target-dir target/phone, poi apri la porta 14317 nel browser e usa adb reverse tcp:4317 tcp:14317.
2. Apri android in Android Studio (JDK 17, Gradle 8.9, SDK 35). In alternativa dalla cartella android con Gradle installato esegui gradle assembleDebug e adb install -r build/outputs/apk/debug/android-debug.apk. Il progetto non include il wrapper.
3. Su Android 8 o successivo abilita il debug USB e autorizza il PC fidato. Con il server standard esegui adb reverse tcp:4317 tcp:4317. Durante la prova le app sul telefono possono raggiungere il simulatore senza autenticazione. Usa un dispositivo di prova.
4. In VYBE Bridge concedi accesso alle notifiche e spunta l'invio. Il permesso Android e' ampio. Il codice legge solo le sessioni multimediali. Nel browser apri Alex (?user=0), tocca il tuo brano e scegli Sincronizza con Android via USB.
5. Avvia, cambia e metti in pausa un brano. Verifica da Giulia (?user=1) che Alex compaia, cambi titolo e sparisca. Ogni 3 secondi il bridge cerca la prima sessione in riproduzione con titolo e artista disponibili, anche video o podcast. Copertina generica, campi limitati a 64 caratteri. Dopo 12 secondi senza dati il radar rimuove il brano al prossimo aggiornamento. Il modulo manuale mantiene gli ultimi valori in memoria.
6. Per tornare alla scelta manuale salva il brano nel modulo. Per terminare disattiva la spunta sul telefono (rimane memorizzata), revoca accesso alle notifiche, esegui adb reverse --remove tcp:4317 e disattiva il debug USB.

