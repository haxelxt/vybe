# Privacy in VYBE

## Cosa invia il telefono

Pseudonimo, avatar, conferma della maggiore età, stato della condivisione, titolo e artista. L'app legge solo le sessioni multimediali delle app selezionate e non legge il contenuto delle notifiche, anche se il permesso Android lo consentirebbe.

Con la schermata Intorno a te o una conversazione aperta partono anche la posizione precisa e le note che scrivi. In background la posizione non viene letta: mentre condividi, l'app chiede solo se ci sono note o messaggi nuovi.

I dati partono dopo la registrazione. Con la condivisione in pausa il brano non viene inviato, ma il profilo sì. Se apri l'app in pausa parte anche la posizione: il server la controlla e la scarta.

## Cosa vedono gli altri

Chi condivide nelle vicinanze vede titolo, artista e avatar, e quanto il tuo brano è affine al suo. "Vicino" significa nella stessa cella di circa 100 metri o in una adiacente: sempre entro 100 metri, di norma mai oltre 280. Non riceve la posizione né la distanza, ma sa che sei in quella zona.

Un client modificato che dichiara posizioni false può scoprire in quale cella ti trovi, non dove sei al suo interno. Quando passi a un'altra cella con VYBE aperta gli altri lo vedono dopo 15-45 secondi, con un ritardo casuale: non possono ricavare il momento esatto. La pausa ti nasconde invece subito.

Con VYBE chiusa la posizione non si aggiorna: se continui ad ascoltare e ti allontani, puoi restare visibile fino a 30 minuti nel posto precedente, a chi si trova lì. Per sparire subito metti in pausa la condivisione.

Il server ignora gli spostamenti impossibili e limita le zone che un'installazione può guardare: per esplorare 4 km² serve più di un'ora. Tornare nelle zone già viste è però gratuito, quindi chi le ha esplorate può continuare a osservarle. Chi crea molte installazioni moltiplica entrambi i limiti: serve la registrazione controllata prima di uscire da localhost.

Ogni persona ti vede con un ID casuale diverso, che non serve a nessun altro. Se non vi incontrate per almeno un'ora, la volta dopo ne riceve uno nuovo, salvo che tra voi ci sia una nota, una chat o un blocco. Con un vecchio ID può solo bloccarti o segnalarti e non scopre nulla su dove sei o cosa ascolti ora. Avatar e brano sono però uguali per tutti: due persone che si parlano, o una sola che ti ritrova, possono capire di vedere lo stesso ascoltatore.

Lo pseudonimo compare solo a chi è in chat con te, cioè dopo una nota e una risposta.

La pagina web è spenta, salvo quando chi gestisce il server la attiva per una dimostrazione. In quel caso chiunque possa raggiungere il server vede titolo, artista e avatar degli ascolti attivi, dal più recente. Lo pseudonimo e la credenziale non compaiono.

L'anonimato è parziale: l'avatar resta lo stesso tra un brano e l'altro, quindi con pochi partecipanti si può intuire chi ascolta.

## Cosa resta e per quanto

Nel database:

- **Profilo:** pseudonimo, avatar, stato della condivisione e ora dell'ultimo uso, precisa a un'ora. Della credenziale resta solo l'hash SHA-256. Finché non lo cancelli, o fino a 12 mesi senza richieste dell'app.
- **Incontri:** chi è comparso nel tuo elenco o ti ha scritto, con il suo ID, l'ora dell'ultima comparsa, l'avatar e l'ultimo brano che hai visto, senza luogo. Permette di bloccare o segnalare anche chi si è allontanato. 30 giorni dall'ultima comparsa, e più a lungo solo con una nota, una chat o un tuo blocco.
- **Note e chat:** ultimi 50 messaggi per conversazione, senza orario. Con il blocco o con l'eliminazione di uno dei due profili spariscono per entrambi, salvo la copia qui sotto. Se avevi scritto una nota rimasta senza risposta e poi blocchi la persona, il server ricorda che non puoi mandarne un'altra.
- **Conversazioni chiuse:** quando un blocco o la cancellazione di un profilo chiude una conversazione, resta per 7 giorni una copia cifrata degli ultimi 50 messaggi di entrambi, con pseudonimo e avatar dell'altra persona. Serve solo ad allegarla a una segnalazione di uno dei due. I messaggi non vengono più inviati a nessun telefono, nemmeno a chi li ha scritti: l'app mostra solo avatar, pseudonimo se la chat era aperta e **Segnala**, senza dire perché la conversazione è finita. I comandi di chi gestisce il server la mostrano solo dopo una segnalazione. La tua copia sparisce anche prima, se cancelli il profilo; quella dell'altra persona no. Un profilo eliminato dopo 12 mesi senza richieste non ne lascia.
- **Blocchi:** le due persone, l'avatar, lo pseudonimo se la chat era aperta e l'ultimo brano che avevi visto, per riconoscere chi hai bloccato. Li vedi solo tu. Restano finché non li togli o non cancelli il profilo, anche se uno o entrambi i profili scadono. Fino ad allora resta anche l'hash delle due credenziali, che serve a farli valere.
- **Segnalazioni:** motivo, data, ID interni delle due persone, pseudonimo della persona segnalata e gli ultimi 50 messaggi tra le due, anche di chi segnala, con chi ha scritto ciascuno. Si aggiungono le conversazioni chiuse da meno di 7 giorni, fino a 100 messaggi in tutto. Ci sono poi i numeri interni di chat e messaggio, che servono a riconoscere un messaggio già segnalato. Le legge chi gestisce il server; nel terminale del server compare solo che ne è arrivata una, con il suo numero. Restano finché sono aperte, poi 90 giorni dalla chiusura. La persona segnalata non viene avvisata. Si può segnalare anche chi ha cancellato il profilo, nei 7 giorni dopo la chiusura della conversazione. Una segnalazione ripetuta con lo stesso motivo e senza un messaggio nuovo, o oltre le 20 in 24 ore, blocca la persona ma non viene salvata. L'ID interno non viene mai inviato ai telefoni.

- **Codice dei messaggi:** casuale, scelto dal telefono per ogni messaggio, serve a non scriverlo due volte. Sparisce con il messaggio.
- **Esclusione:** se chi gestisce il server ti esclude, il tuo numero interno e l'hash della credenziale restano finché non ti riammette, anche dopo la cancellazione del profilo. Non resta altro, nemmeno il motivo o la data.

Solo in memoria, quindi mai nei backup e mai dopo un riavvio:

- **Brano attuale:** non è più visibile dopo 100 secondi senza aggiornamenti.
- **Posizione:** solo l'ultima cella di circa 100 metri. Le coordinate esatte arrivano al server, che le converte subito e non le conserva. Dopo 30 minuti senza aggiornamenti, o subito con la pausa, non compari più negli elenchi. La cella resta fino a circa un'ora dall'ultimo aggiornamento, solo per riconoscere gli spostamenti impossibili.
- **Zone guardate:** le celle che il tuo telefono ha potuto vedere nell'ultima ora, solo per limitare l'esplorazione. Fino a 45 secondi dopo un passaggio resta anche la cella precedente.
- **Chat già ricevute:** quali chat ha il tuo telefono, con avatar, pseudonimo e numero di messaggi ma senza testi, per inviargli solo le novità. Dell'elenco dei blocchi e di quello delle conversazioni chiuse solo un hash. Al massimo 24 ore dopo l'ultima richiesta.
- **Artisti recenti:** gli ultimi 30, solo per ordinare il tuo elenco. Gli altri non li vedono. Spariscono dopo 24 ore senza usare l'app.

Sul telefono e nel browser:

- **Telefono:** profilo, app scelte e un codice per riconoscere l'ultimo messaggio già letto o notificato restano nelle preferenze dell'app, la chiave nell'Android Keystore. Cancellare il profilo li rimuove, tranne la chiave: serve a far valere i blocchi e l'eventuale esclusione se ti registri di nuovo. Disinstallare l'app rimuove anche quella. L'app chiede ad Android di non copiare nulla nei backup né nel passaggio a un telefono nuovo.
- **Bozze:** il testo scritto e non ancora inviato, o non ancora confermato dal server, resta solo nella memoria del telefono, uno per persona. L'app non lo scrive su disco. Sparisce dopo l'invio confermato, quando la conversazione non esiste più, se blocchi la persona, se cancelli il profilo o quando l'app viene chiusa del tutto. Se è Android a chiuderla mentre la chat è aperta, il sistema può conservare quella bozza per ripristinare la schermata.
- **Notifiche:** contengono il testo della nota o del messaggio, e lo pseudonimo se la chat è aperta. Chi guarda lo schermo può leggerle: le impostazioni Android permettono di nascondere il contenuto a telefono bloccato.
- **Browser:** solo la lingua scelta.

La pulizia di ciò che è scaduto avviene ogni ora. Una copia scaduta non è più utilizzabile nemmeno prima della pulizia.

## Cancellare il profilo

Da **Profilo e app**, poi **Cancella profilo**. Il server elimina subito profilo, credenziale, incontri, note, chat, i tuoi blocchi e i dati in memoria. Le conversazioni spariscono anche per gli altri.

Restano solo:

- i blocchi che altri hanno messo su di te, con l'hash della tua credenziale, che serve a farli valere. L'hash sparisce quando l'ultimo viene tolto. Se ti registri di nuovo senza reinstallare l'app, valgono ancora;
- l'eventuale esclusione, con lo stesso hash;
- le segnalazioni, fatte da te o su di te, con la durata indicata sopra;
- per 7 giorni, a chi aveva una conversazione con te, una copia cifrata del tuo pseudonimo, del tuo avatar e degli ultimi 50 messaggi, utilizzabile solo per una segnalazione.

Disinstallare l'app non cancella il profilo dal server: resta fino a 12 mesi. I backup fatti prima della cancellazione contengono ancora i dati, finché chi gestisce il server non li elimina.

## Cifratura

Nel database sono cifrati messaggi, comprese le copie delle conversazioni chiuse, pseudonimi, testi delle segnalazioni e brani salvati in incontri e blocchi. Chi ottiene una copia del database senza la chiave non può leggerli, né modificarli o spostarli senza che il server se ne accorga.

**Non è cifratura end-to-end.** La chiave è sul server: chi lo gestisce può leggere tutto, comprese le chat.

Restano in chiaro, e una copia del database li mostra:

- avatar, stato della condivisione e ora dell'ultimo uso;
- hash delle credenziali, da cui non si ricava la credenziale;
- chi ha incontrato chi e quando, con gli ID casuali;
- chi si è scritto con chi, quanti messaggi, chi ha scritto ciascuno e se una nota è stata ignorata;
- quali conversazioni sono state chiuse, tra chi e quando, se la chat era aperta e se è stata segnalata;
- chi ha bloccato chi, e chi è escluso;
- motivo e date delle segnalazioni, le due persone coinvolte e i numeri interni di chat e messaggio;
- la lunghezza dei testi cifrati.

Le persone vi compaiono con un numero interno, non con lo pseudonimo. Nessuna posizione è nel database.

Il traffico tra telefono e computer passa dal cavo USB senza HTTPS. Le altre app del telefono possono raggiungere la porta inoltrata: usa dati di prova e mantieni il servizio su localhost.
