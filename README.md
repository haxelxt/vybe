# VYBE · La colonna sonora del posto in cui sei

[Roadmap](ROADMAP.md) · [Privacy nelle stanze](docs/privacy.md) · [Anteprima italiana](docs/stanza-it.png) · [English preview](docs/stanza-en.png) · [Dopo la reciprocità](docs/reciprocita-it.png)

## Avvio locale

Con Rust stabile esegui `cargo run --locked` dalla cartella vybe. Puoi aggiungere `--offline` se le dipendenze sono in cache. Apri [VYBE](http://127.0.0.1:4317/). Il server Axum ascolta solo su 127.0.0.1. La variabile VYBE_PORT cambia la porta. Ctrl+C arresta il server e cancella le stanze in memoria. Riavvia dopo le modifiche ai file web incorporati.

## Prova con due utenti sullo stesso computer

1. Inserisci uno pseudonimo, scegli **Crea una stanza**, scrivi il nome e indica la durata in minuti (15–1440). Chi crea entra subito.
2. Copia il link di invito e incollalo in una finestra privata o in un secondo profilo del browser. In alternativa, nello stesso secondo profilo apri la home e inserisci il codice di otto caratteri. Scegli un altro pseudonimo. Il link funziona solo dove è raggiungibile lo stesso localhost.
3. Nella barra inferiore scegli **Condividi un brano**, inserisci titolo e artista e scegli una copertina. Nell’altra finestra tocca il brano per il dettaglio. I nuovi ascolti compaiono in fondo. Il rinnovo dello stesso brano mantiene la posizione. La condivisione riguarda i metadati, senza riproduzione audio.
4. Per ritirare il brano usa **Interrompi condivisione**. **Esci** invalida la sessione e il collegamento al telefono. Alla scadenza il server rifiuta ingressi e azioni. La scheda visibile aggiorna la vista ogni 1,25 secondi con timeout di 8 secondi.

Il [laboratorio](http://127.0.0.1:4317/lab) crea una stanza di prova isolata con sette profili simulati. I vecchi documenti su radar e distanze descrivono il prototipo precedente.

## Prima la canzone, poi la persona

1. Condividi un brano in ciascuna delle due finestre. Ogni riga mostra copertina, titolo, artista e un avatar anonimo scelto per quell’ascolto.
2. Invia una nota dalla riga o dal dettaglio. Il pulsante rosa pieno indica una nota inviata. Nell’altra finestra aumenta il conteggio sul brano personale. Il nome resta nascosto.
3. Dall’altra finestra invia una nota al primo partecipante. Solo voi due vedrete i rispettivi pseudonimi accanto agli ascolti. Una terza finestra con un profilo diverso continuerà a vedere gli avatar anonimi.
4. Tocca nuovamente la nota per ritirarla. Prima della reciprocità il ritiro annulla quel gesto. Dopo lo scambio, i nomi restano visibili tra le due sessioni fino alla chiusura, anche cambiando brano o ritirando le note. Uscire esplicitamente termina la sessione.

Ogni ascolto riceve al massimo una nota da ogni mittente. Al cambio di brano il contatore riparte da zero e il vecchio pulsante non può agire sul nuovo ascolto. Una nota vale per la reciprocità solo mentre è attivo l’ascolto a cui è stata inviata. Se il destinatario cambia brano, interrompe la condivisione o lascia scadere l’ascolto, una nota non ricambiata decade. Condividere di nuovo lo stesso brano non la riattiva. La raccolta personale arriverà nella fase 3.

## Sessione e dati

Il server emette un token casuale di 256 bit. Il browser lo conserva in localStorage, separatamente per ogni codice stanza (sessionStorage nel laboratorio) e lo invia nell’intestazione Authorization. Il link contiene solo il codice della stanza. Chiunque abbia il codice e accesso al server locale può entrare. Usa dati di prova e mantieni il servizio su localhost.

Riapri il link o reinserisci il codice nello stesso profilo e sulla stessa origine per riprendere la sessione dopo la chiusura della scheda. Le schede dello stesso profilo condividono la sessione della stanza. **Esci** cancella solo la credenziale di quella stanza. La chiusura di tutte le finestre private può cancellare i dati della navigazione privata. Un brano manuale resta visibile per 15 minuti dall’ultimo salvataggio, al massimo fino alla chiusura della stanza. Salvare di nuovo rinnova la durata. Le letture automatiche e le riaperture non la prolungano. Le stanze scadute restano in memoria fino al riavvio.

Durante la serata solo la sessione che ha creato la stanza può aprire **Totali della stanza**. Il totale dei partecipanti include il creatore e chi è uscito. Un nuovo ingresso dopo **Esci** conta di nuovo e non restituisce il ruolo di creatore. Le riaperture con la stessa sessione non duplicano i partecipanti. Gli altri tre contatori registrano una volta per sessione la prima condivisione, la prima nota inviata e il ritorno dopo almeno 30 minuti dall’ingresso (ricarica o ritorno in primo piano). Le letture periodiche non contano come ritorni. Nessuna esportazione di dati personali.

## Android via USB

1. Compila la cartella android con JDK 17, Gradle 8.9 e SDK 35. Esegui `gradle assembleDebug` e `adb install -r build/outputs/apk/debug/android-debug.apk` dalla cartella android.
2. Abilita il debug USB sul dispositivo di prova Android 8 o successivo e autorizza il PC. Con il server locale avviato esegui `adb reverse tcp:4317 tcp:4317`.
3. Apri VYBE Bridge e concedi accesso alle notifiche. Il permesso è ampio. Il bridge legge titolo e artista della prima sessione multimediale in riproduzione, anche video o podcast.
4. Nella stanza apri la barra inferiore e scegli **Collega Android via USB**. Inserisci nel bridge il codice monouso di 12 caratteri entro due minuti, premi **Collega** e attiva la condivisione.
5. Il bridge aggiorna il brano ogni 3 secondi. Una pausa o 12 secondi senza dati rimuovono l’ascolto alla lettura successiva. Salvare manualmente o interrompere la condivisione revoca la credenziale. Per ricollegare genera un nuovo codice.
6. Alla fine disattiva l’invio, revoca il permesso, esegui `adb reverse --remove tcp:4317` e disabilita il debug USB.

## Lingue e verifiche

Il web segue la lingua del browser (italiano o inglese predefinito). La scelta manuale è salvata in localStorage. I testi sono in web/locales e le date usano Intl. Android usa values e values-it.

Con Node 22 o successivo e Chrome installati, esegui

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
node --test tests/polling.mjs
node tests/browser.mjs
```

CHROME_PATH consente di specificare l’eseguibile. Le prove Chrome usano un profilo temporaneo e server isolati su porte locali dinamiche. Verificano due volte entrambe le lingue a 320 × 568, 390 × 844 e 430 × 932. Le prove HTTP simulano il protocollo Android. Per verificare la lettura delle sessioni multimediali serve il dispositivo.
