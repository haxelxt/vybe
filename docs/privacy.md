# Privacy nelle stanze VYBE

## Chi può entrare

Il codice di otto caratteri nel link è un invito condivisibile. Chi lo riceve e può raggiungere il server locale può entrare mentre la stanza è aperta, anche se il link è stato inoltrato. Il codice può restare nella cronologia del browser o negli appunti. Condividilo solo con le persone che vuoi invitare.

Il server ascolta su 127.0.0.1. Usa nomi di prova e mantieni il servizio su localhost. Con il collegamento USB anche le app del telefono possono raggiungere la porta inoltrata.

## Chi può usare la tua sessione

Il token personale è distinto dal codice della stanza. Il browser lo invia al server nell’intestazione Authorization e lo conserva in localStorage per stanza. Le schede dello stesso profilo sulla stessa origine condividono la credenziale. Chi usa il tuo profilo o legge il token può agire come te e, se hai creato la stanza, vedere i totali.

Su un computer condiviso usa un profilo separato e premi **Esci** prima di lasciarlo. Chiudere la scheda conserva la sessione. **Esci** invalida la sessione sul server, rimuove il partecipante attivo e cancella la credenziale locale di quella stanza. Un ingresso successivo crea una nuova sessione, anche con lo stesso pseudonimo. Il ruolo di creatore non viene riassegnato.

## Cosa possono dedurre gli altri

L’elenco restituisce titolo, artista e copertina degli ascolti altrui, in ordine di inizio. Ogni ascolto ha un riferimento casuale che cambia con il brano e determina l’avatar. Può essere riconosciuto durante lo stesso ascolto. Il server omette gli identificativi delle persone e, prima della reciprocità, i loro nomi. Il server conosce lo pseudonimo e l’associazione tra sessione e ascolto.

Una nota ricevuta aumenta il conteggio sul brano. Per rivelare i nomi, entrambe le note devono riferirsi ad ascolti ancora attivi al momento dello scambio. Se il destinatario cambia brano, interrompe la condivisione o lascia scadere l’ascolto, il server scarta le note su quell’ascolto. Una risposta tardiva non può più rivelare il nome del mittente. Solo quella coppia ottiene questa rivelazione, anche se una delle due persone è il creatore. Una volta rivelati, i nomi restano visibili alla coppia anche dopo il ritiro di una nota o la fine dell’ascolto. La rivelazione vale nella stanza fino alla chiusura e non passa a una nuova sessione.

Con due partecipanti è facile attribuire il brano dell’altra persona. Anche in un gruppo più grande un titolo insolito, l’ordine dei cambi o un’uscita visibile possono rivelare chi sta ascoltando. Evita dati personali nei titoli, negli artisti e nel nome della stanza.

Solo la sessione del creatore riceve i quattro totali cumulativi durante la serata. Contano le sessioni entrate, quelle che hanno condiviso almeno una volta, quelle che hanno inviato almeno una nota e quelle tornate dopo almeno 30 minuti dall’ingresso. Il server usa indicatori interni per evitare doppi conteggi. Le uscite non decrementano i totali. Non vengono mostrate schede individuali, ma in gruppi piccoli anche la variazione di un totale può rendere riconoscibile un’azione.

## Quanto restano i dati

- **Ascolto manuale** — Rimane visibile per 15 minuti dall’ultimo salvataggio, salvo cambio, interruzione, uscita o chiusura anticipata. Riaprire la scheda non rinnova il brano.
- **Android** — Il codice di associazione è monouso e dura due minuti. La credenziale del bridge consente solo di aggiornare l’ascolto. Il bridge può inviare anche titoli di video o podcast. Una pausa o 12 secondi senza aggiornamenti fanno scomparire il brano alla lettura successiva. La scelta manuale revoca la credenziale sul server.
- **Server** — La scadenza blocca letture e azioni. La stanza rimane in memoria fino all’arresto del processo, inclusi codice, nome, scadenza, totali e dati delle sessioni ancora presenti. Questi possono comprendere pseudonimi, credenziali, orari, indicatori di attività, note, riferimenti interni delle coppie con rivelazione e ultimo brano. Dopo l’uscita possono restare riferimenti interni nelle note e nelle coppie fino all’arresto del server. La pulizia degli ascolti avviene quando viene elaborata una richiesta valida a stanza aperta. Un brano scaduto può quindi essere ancora in memoria. Riavviare il server cancella lo stato delle stanze.
- **Dispositivi** — La chiave locale può restare dopo la scadenza finché il browser non riceve la risposta di stanza chiusa o sessione invalida. Puoi cancellare i dati del sito per eliminare tutte le credenziali locali. Questo non cancella i dati già presenti sul server. Android può conservare una credenziale ormai inutilizzabile nelle preferenze dell’app. A fine prova disattiva l’invio, revoca l’accesso alle notifiche e rimuovi il collegamento USB.

[Guida alle prove locali](../README.md)
