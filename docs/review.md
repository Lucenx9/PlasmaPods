# Revisione della prima versione

Rilievi su `6846a3b` e interventi successivi. La verifica radio con AirPods Pro 2 resta aperta.

## Standards

- **Regola violata.** Il glossario consente i controlli dopo una risposta AACP valida. In `src/session.rs`, durante la sincronizzazione, i comandi D-Bus per volume e silenziamento potevano già raggiungere il dispositivo. Ora la sessione rifiuta i comandi prima di essere pronta, salvo la disconnessione.
- **Valutazione sul codice.** La gestione separata dei comandi nella demo permetteva di regolare il volume dopo una disconnessione. Aggiunti il controllo dello stato e una prova D-Bus che riproduce il problema.
- **Valutazione sul codice.** Il messaggio in `Listening.qml` duplicava la regola per l'utilizzo con un solo auricolare. Ora segue l'elenco delle modalità pubblicato dal servizio.

## Spec

- **Priorità alta.** Lanciando direttamente gli script di test si poteva raggiungere un'istanza reale su D-Bus. Ogni script apre adesso una sessione privata e il test QML verifica che il servizio sia in modalità demo.
- **Priorità media.** Durante la prima lettura l'interfaccia poteva mostrare interruttori spenti o un livello adattivo del 50% senza dati. Ora i valori ignoti hanno uno stato dedicato coperto da un test Qt Quick.
- **Priorità media.** Il servizio interpretava i comandi inviati come risposte delle cuffie per le impostazioni diverse dalla modalità. Ora conserva separatamente i valori inviati fino a una lettura effettiva. Un test copre una risposta diversa dalla richiesta.
- **Priorità media.** La pausa dipendeva dall'uscita predefinita e poteva coinvolgere lettori sugli altoparlanti. Ora confronta il processo MPRIS con i flussi attivi sull'uscita delle AirPods. Il test copre anche uscite miste e flussi sospesi.

Tre rilievi Standards, il principale sui comandi durante la sincronizzazione. Quattro rilievi Spec, il principale sull'isolamento dei test.
