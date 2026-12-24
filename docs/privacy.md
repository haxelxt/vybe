# Quanto rivela il radar

Nel laboratorio chiunque può scegliere un profilo e leggerne direttamente la posizione. Anche separando le sessioni, resterebbe un rischio se il server si fidasse delle coordinate dichiarate da chi osserva.

## Stima attraverso i confini

Supponiamo che un profilo riconoscibile rimanga fermo e visibile. Chi osserva può dichiarare una posizione fittizia e confrontare i risultati a 20, 150 e 1.000 metri. Se il profilo compare a 150 m ma non a 20 m, si trova in una corona circolare centrata sulla posizione dichiarata. Anche la fascia mostrata a 1 km comunica questa informazione.

Ripetendo l’osservazione da centri diversi si restringe l’intersezione delle zone compatibili. Il passaggio da presente ad assente rivela un confine anche con un solo raggio. Movimento, invisibilità e interruzioni dell’ascolto rendono ambigue le assenze. L’ordine per ID elimina un ulteriore indizio sulla distanza relativa tra profili nella stessa fascia.

## Misure da valutare prima di usare dati reali

- **Celle approssimate**. Calcolare la vicinanza su celle per entrambi i profili, senza usare coordinate esatte per filtri o fasce. Celle grandi riducono la precisione ma introducono errori vicino ai bordi.
- **Raggio unico**. Eliminare anche le fasce interne. Si riducono le informazioni per singola osservazione, ma resta il confine di inclusione.
- **Limiti agli spostamenti**. Limitare lato server frequenza e ampiezza degli aggiornamenti in rapporto al tempo trascorso. Valutare falsi positivi sui trasporti e aggiramenti tramite più profili.

Queste tre misure sono ipotesi da provare con dati fittizi. Nessuna è attiva nel prototipo.
