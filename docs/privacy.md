# Privacy in VYBE

## Cosa invia il telefono

Pseudonimo, avatar, conferma della maggiore età, stato della condivisione, titolo e artista. L'app legge solo le sessioni multimediali delle app selezionate e non legge il contenuto delle notifiche, anche se il permesso Android lo consentirebbe.

Con la schermata Intorno a te o una conversazione aperta partono anche la posizione precisa e le note che scrivi. In background la posizione non viene letta: mentre condividi, l'app chiede solo se ci sono note o messaggi nuovi.

I dati partono dopo la registrazione. Con la condivisione in pausa il brano non viene inviato, ma il profilo sì. Se apri l'app in pausa parte anche la posizione: il server la controlla e la scarta.

## Cosa vedono gli altri

Chi condivide nelle vicinanze vede titolo, artista e avatar, e quanto il tuo brano è affine al suo. "Vicino" significa nella stessa cella di circa 100 metri o in una adiacente: sempre entro 100 metri, di norma mai oltre 280. Non riceve la posizione né la distanza, ma sa che sei in quella zona.

Un client modificato che dichiara posizioni false può scoprire in quale cella ti trovi e quando passi a un'altra, non dove sei al suo interno. Il server ignora gli spostamenti impossibili, ma chi crea molte installazioni può aggirare questo limite: servono registrazione controllata e limiti di frequenza prima di uscire da localhost.

Ogni persona ti vede con un ID casuale diverso, che non serve a nessun altro. Avatar e brano sono però uguali per tutti: due persone che si parlano possono capire di vedere lo stesso ascoltatore.

Lo pseudonimo compare solo a chi è in chat con te, cioè dopo una nota e una risposta.

Nella pagina web, chiunque possa raggiungere il server vede titolo, artista e avatar degli ascolti attivi, dal più recente. Lo pseudonimo e la credenziale non compaiono.

L'anonimato è parziale: l'avatar resta lo stesso tra un brano e l'altro, quindi con pochi partecipanti si può intuire chi ascolta.

## Cosa resta e per quanto

- **Server:** tutto è in memoria e sparisce all'arresto. Un brano non è più visibile dopo 100 secondi senza aggiornamenti. Il profilo viene eliminato dopo 24 ore senza richieste dell'app, al primo aggiornamento successivo di un telefono. Della credenziale resta solo l'hash SHA-256.
- **Posizione:** solo l'ultima cella di circa 100 metri, in memoria. Le coordinate esatte arrivano al server, che le converte subito e non le conserva. Dopo 10 minuti senza aggiornamenti, o subito con la pausa, non compari più negli elenchi. La cella resta fino a un'ora dall'ultimo aggiornamento, solo per riconoscere gli spostamenti impossibili, e viene eliminata al primo invio successivo di un telefono.
- **Incontri:** chi è comparso nel tuo elenco o ti ha scritto, con il suo ID, senza luogo né ora. Permette di bloccare o segnalare anche chi si è allontanato. Resta in memoria finché esistono entrambi i profili o fino all'arresto del server.
- **Note e chat:** in memoria, ultimi 50 messaggi per conversazione, non cifrate end-to-end. Spariscono con il blocco, con l'eliminazione di uno dei due profili o all'arresto del server.
- **Blocchi:** in memoria, con avatar, pseudonimo se la chat era aperta e brano se era visibile in quel momento, per riconoscere chi hai bloccato. Li vedi solo tu. Spariscono con lo sblocco, con l'eliminazione di uno dei due profili o all'arresto del server.
- **Segnalazioni:** motivo, codici interni delle due persone, pseudonimo della persona segnalata e il suo ultimo messaggio compaiono nel terminale di chi gestisce il server. Il codice è l'inizio dell'hash della credenziale: è lo stesso in tutte le segnalazioni, non viene mai inviato ai telefoni e non permette di accedere al profilo. VYBE non salva questi dati, ma restano nel terminale o nel file in cui viene registrato il suo output. La persona segnalata non viene avvisata.
- **Artisti recenti:** gli ultimi 30, solo per ordinare il tuo elenco. Gli altri non li vedono.
- **Telefono:** profilo, app scelte e un codice per riconoscere l'ultimo messaggio già letto o notificato restano nelle preferenze dell'app, la chiave nell'Android Keystore. Disinstallare l'app li rimuove.
- **Notifiche:** contengono il testo della nota o del messaggio, e lo pseudonimo se la chat è aperta. Chi guarda lo schermo può leggerle: le impostazioni Android permettono di nascondere il contenuto a telefono bloccato.
- **Browser:** solo la lingua scelta.

Il traffico tra telefono e computer passa dal cavo USB senza HTTPS. Le altre app del telefono possono raggiungere la porta inoltrata: usa dati di prova e mantieni il servizio su localhost.
