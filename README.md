# VYBE · La colonna sonora del posto in cui sei

[Roadmap](ROADMAP.md) · [Privacy nelle stanze](docs/privacy.md) · [Anteprima italiana](docs/stanza-it.png) · [English preview](docs/stanza-en.png) · [Conferma di invio](docs/invio-it.png) · [Note ricevute](docs/note-it.png) · [Dopo la reciprocità](docs/reciprocita-it.png)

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
2. Tocca la nota accanto a un brano o apri il dettaglio. Prima di confermare controlla l’indizio. Chi riceve la nota vedrà titolo, artista e copertina del tuo brano. Senza una condivisione attiva l’invio è disabilitato. Se nel frattempo cambia uno dei due ascolti, ripeti la conferma sui brani aggiornati.
3. Dalla barra inferiore apri **Note ricevute**. Le due copertine e i dati dei brani restano quelli dell’invio anche dopo una pausa o un cambio. **Ricambia** rivela subito entrambi gli pseudonimi, anche senza un ascolto attivo. Anche due invii indipendenti in direzioni opposte producono la rivelazione.
4. In **Note inviate** puoi ritirare una nota ancora in attesa, anche se il destinatario ha cambiato brano. Il pulsante rosa sulla riga apre lo stesso elenco.
5. In **Note ricambiate** ritrovi i nomi rivelati fino alla chiusura. Gli altri partecipanti continuano a vedere gli avatar anonimi.

Ogni nota dura 15 minuti dall’invio, al massimo fino alla chiusura della stanza. Ritiro, scadenza o uscita di uno dei due annullano una nota in attesa. Ogni mittente può avere fino a cinque note in attesa nella stanza, una per singolo ascolto. Puoi quindi inviarne una anche al brano successivo della stessa persona. Alla rivelazione si risolvono tutte le note della coppia e si liberano i relativi posti. Tra persone già rivelate i nuovi invii compaiono direttamente nelle note ricambiate.

## Le mie scoperte

Apri **Scoperte** dalla barra della stanza o **Le mie scoperte** dalla home. [Anteprima italiana](docs/scoperte-it.png) · [English preview](docs/scoperte-en.png)

- Quando il server conferma l’invio di una nota, il browser salva il brano a cui l’hai mandata. Se premi **Ricambia**, salva il brano che il mittente ascoltava all’invio. Ricevere una nota non salva nulla.
- La raccolta mostra prima le scoperte più recenti. A parità di titolo, artista e nome della stanza conserva la prima copertina e la prima data. Due stanze omonime condividono questo criterio.
- Cambi di ascolto, ritiro e scadenza della nota, uscita e chiusura della stanza lasciano intatta la raccolta. Dopo un’eliminazione puoi salvare di nuovo il brano con una nuova nota.
- Usa **Elimina** per un singolo brano o **Svuota la raccolta** e conferma per cancellare tutto. La cancellazione non modifica le note o le sessioni.
- La raccolta è locale al profilo del browser e all’origine, inclusa la porta. Nel laboratorio rimane separata e dura solo per la sessione della scheda.

## Sessione e dati

Il server emette un token casuale di 256 bit. Il browser lo conserva in localStorage, separatamente per ogni codice stanza (sessionStorage nel laboratorio) e lo invia nell’intestazione Authorization. Il link contiene solo il codice della stanza. Chiunque abbia il codice e accesso al server locale può entrare. Usa dati di prova e mantieni il servizio su localhost.

Riapri il link o reinserisci il codice nello stesso profilo e sulla stessa origine per riprendere la sessione dopo la chiusura della scheda. Le schede dello stesso profilo condividono la sessione della stanza. **Esci** cancella solo la credenziale di quella stanza. La chiusura di tutte le finestre private può cancellare i dati della navigazione privata. Un brano manuale resta visibile per 15 minuti dall’ultimo salvataggio, al massimo fino alla chiusura della stanza. Salvare di nuovo rinnova la durata. Le letture automatiche e le riaperture non la prolungano. Le stanze scadute restano in memoria fino al riavvio.

Durante la serata solo la sessione che ha creato la stanza può aprire **Totali della stanza**. Il totale dei partecipanti include il creatore e chi è uscito. Un nuovo ingresso dopo **Esci** conta di nuovo e non restituisce il ruolo di creatore. Le riaperture con la stessa sessione non duplicano i partecipanti. Tre contatori registrano una volta per sessione la prima condivisione, la prima nota inviata e il ritorno dopo almeno 30 minuti dall’ingresso (ricarica o ritorno in primo piano). Ricambiare conta come invio. Le letture periodiche non contano come ritorni. Il quinto totale conta ogni coppia rivelata una sola volta. Nessuna esportazione di dati personali.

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
