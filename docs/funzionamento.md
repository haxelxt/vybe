# VYBE a regime

La geolocalizzazione reale, il match e la chat sono funzionalità previste.

```mermaid
flowchart TD
 A[Apri VYBE] --> B[Profilo e autorizzazioni]
 B --> C[Rilevamento musicale o scelta manuale]
 B --> D[Posizione]
 C --> E{Visibile e con brano attivo?}
 E -->|No| F[Sospendi la condivisione]
 E -->|Sì| G[Server VYBE]
 D --> G
 G --> H[Radar dei brani vicini]
 H --> I[🎵 Invia una nota]
 H --> J[Apri il brano o il profilo]
 I --> K[Notifica al destinatario]
 K --> L{Interesse reciproco?}
 L -->|Sì| M[Match] --> N[Chat]
 L -->|No| H
```

```mermaid
sequenceDiagram
 participant P as Smartphone
 participant V as VYBE
 participant S as Server
 participant U as Utenti vicini
 P->>V: Brano in riproduzione
 V->>V: Verifica consenso e visibilità
 V->>S: Brano e posizione
 S->>U: Aggiorna radar
 U->>S: Invia una nota
 S->>V: Nota ricevuta
 P->>V: Cambio brano
 V->>S: Nuovo ascolto
 S->>U: Aggiorna brano e azzera le note
 P->>V: Pausa
 V->>S: Sospendi condivisione
 S->>U: Rimuovi ascolto dal radar
```
