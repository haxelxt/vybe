# Privacy nelle stanze VYBE

## Chi può entrare

Il codice di otto caratteri nel link è un invito condivisibile. Chi lo riceve e può raggiungere il server locale può entrare mentre la stanza è aperta, anche se il link è stato inoltrato. Il codice può restare nella cronologia del browser o negli appunti. Condividilo solo con le persone che vuoi invitare.

Il server ascolta su 127.0.0.1. Usa nomi di prova e mantieni il servizio su localhost. Con il collegamento USB anche le app del telefono possono raggiungere la porta inoltrata.

## Chi può usare la tua sessione

Il token personale è distinto dal codice della stanza. Il browser lo invia al server nell’intestazione Authorization e lo conserva in localStorage per stanza. Le schede dello stesso profilo sulla stessa origine condividono la credenziale. Chi usa il tuo profilo o legge il token può agire come te e, se hai creato la stanza, vedere i totali.

Su un computer condiviso usa un profilo separato e premi **Esci** prima di lasciarlo. Chiudere la scheda conserva la sessione. **Esci** invalida la sessione sul server, rimuove il partecipante attivo e cancella la credenziale locale di quella stanza. Un ingresso successivo crea una nuova sessione, anche con lo stesso pseudonimo. Il ruolo di creatore non viene riassegnato.

## Cosa possono dedurre gli altri

L’elenco restituisce titolo, artista e copertina degli ascolti altrui, in ordine di inizio. Ogni ascolto ha un riferimento casuale che cambia con il brano e determina l’avatar. Può essere riconosciuto durante lo stesso ascolto. Il server omette gli identificativi delle persone e, prima della reciprocità, i loro nomi. Il server conosce lo pseudonimo e l’associazione tra sessione e ascolto.

Prima dell’invio VYBE mostra l’indizio che condividerai. Il destinatario vede titolo, artista e copertina dei due brani al momento dell’invio. Un cambio o una pausa non aggiorna queste copie. Chi riconosce un brano nell’elenco potrebbe dedurre chi ha inviato la nota. Il riferimento della nota è casuale, diverso per ciascun lato e separato dai riferimenti degli ascolti.

Ogni mittente ha cinque posti per le note in attesa, uno al massimo per ciascun ascolto. Due ascolti successivi sono trattati allo stesso modo anche quando appartengono alla stessa persona. Il limite complessivo non indica quanti siano i destinatari.

**Ricambia** rivela subito entrambi gli pseudonimi anche senza condividere un brano. Lo stesso avviene se invii una nota a chi te ne ha già mandata una ancora valida. La rivelazione risolve tutte le note della coppia. Solo le due sessioni interessate vedono i nomi, fino alla chiusura. Un nuovo ingresso non eredita la rivelazione. Se ritiro e ricambio coincidono, vale la prima azione elaborata dal server.

Con due partecipanti è facile attribuire il brano dell’altra persona. Anche in un gruppo più grande un titolo insolito, l’ordine dei cambi o un’uscita visibile possono rivelare chi sta ascoltando. Evita dati personali nei titoli, negli artisti e nel nome della stanza.

Solo la sessione del creatore riceve i cinque totali cumulativi durante la serata. Contano le sessioni entrate, quelle che hanno condiviso almeno una volta, quelle che hanno inviato almeno una nota e quelle tornate dopo almeno 30 minuti dall’ingresso. Il quinto totale conta le coppie rivelate senza elencarle. Il server usa indicatori interni per evitare doppi conteggi. Le uscite non decrementano i totali. Non vengono mostrate schede individuali, ma in gruppi piccoli anche la variazione di un totale può rendere riconoscibile un’azione.

## Le mie scoperte

Dopo un invio confermato il browser salva in localStorage il titolo, l’artista, la copertina, il nome della stanza e la data della scoperta. Se ricambi salva il brano dell’indizio originale. La copia esclude pseudonimi, avatar, riferimenti di ascolto e nota, codici d’invito e token. Il browser non invia la raccolta al server.

Chi usa lo stesso profilo sulla stessa origine può leggere la raccolta. I nomi delle stanze e le date possono suggerire dove ti trovavi. Anche dopo aver ritirato la nota, lasciato la stanza o riavviato il server, le scoperte restano finché le elimini o il browser cancella i dati del sito. La navigazione privata può perdere i dati alla chiusura. Nel laboratorio la raccolta usa sessionStorage ed è separata da quella personale.

Puoi eliminare un brano o svuotare la raccolta con conferma. Nessuna delle due azioni ritira una nota o revoca una rivelazione.

## Quanto restano i dati

- **Ascolto manuale** — Rimane visibile per 15 minuti dall’ultimo salvataggio, salvo cambio, interruzione, uscita o chiusura anticipata. Riaprire la scheda non rinnova il brano.
- **Android** — Il codice di associazione è monouso e dura due minuti. La credenziale del bridge consente solo di aggiornare l’ascolto. Il bridge può inviare anche titoli di video o podcast. Una pausa o 12 secondi senza aggiornamenti fanno scomparire il brano alla lettura successiva. La scelta manuale revoca la credenziale sul server.
- **Note** — Le copie dei brani restano consultabili per 15 minuti dall’invio, al massimo fino alla chiusura della stanza. Puoi ritirare una nota in attesa da **Note inviate**. Se una delle due persone esce, le note in attesa della coppia decadono. Una nota ritirata o scaduta non può rivelare i nomi. I nomi già rivelati restano disponibili fino alla chiusura.
- **Server** — La scadenza blocca letture e azioni. La stanza rimane in memoria fino all’arresto del processo, inclusi codice, nome, scadenza, totali e dati delle sessioni ancora presenti. Questi possono comprendere pseudonimi, credenziali, orari, indicatori di attività, note, riferimenti interni delle coppie con rivelazione e ultimo brano. Dopo l’uscita possono restare riferimenti interni nelle note e nelle coppie fino all’arresto del server. La pulizia degli ascolti e delle note scadute avviene quando viene elaborata una richiesta valida a stanza aperta. Un brano scaduto può quindi essere ancora in memoria. Riavviare il server cancella lo stato delle stanze.
- **Dispositivi** — La chiave locale può restare dopo la scadenza finché il browser non riceve la risposta di stanza chiusa o sessione invalida. Puoi cancellare i dati del sito per eliminare tutte le credenziali locali. Questo non cancella i dati già presenti sul server. Android può conservare una credenziale ormai inutilizzabile nelle preferenze dell’app. A fine prova disattiva l’invio, revoca l’accesso alle notifiche e rimuovi il collegamento USB.

[Guida alle prove locali](../README.md)
