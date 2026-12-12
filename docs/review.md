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

## Seconda revisione su `a98b683`

| Rilievo | Modifica e verifica |
|---|---|
| Cursore adattivo invertito | Il plasmoide converte il livello con `100 - valore` in entrambe le direzioni, come [LibrePods Android](https://github.com/librepods-org/librepods/blob/672e65ad36eebf21ff1c1a508066f9197ee56d17/android/app/src/main/java/me/kavishdevar/librepods/screens/AdaptiveStrengthScreen.kt#L71-L122). Qt Quick verifica lettura ed estremi. |
| Pausa con processi distinti | I test simulano un lettore MPRIS, un identificativo del portale, un processo figlio e uscite miste. La compatibilità dipende dai metadati disponibili. |
| Rientro in Plasma | Il servizio è legato alla sessione grafica sia in avvio sia in arresto. Verificati l'unità e il collegamento di avvio in un profilo temporaneo. |
| Conferme e messaggi | La sessione evita richieste duplicate e usa l'ultima modalità riportata dalle cuffie. Un aggiornamento estraneo non cancella un errore D-Bus. |
| Batterie | Gli aggiornamenti parziali modificano i soli componenti presenti. I test coprono anche i dati mancanti e i frame troncati. |
| L2CAP | Prima del saluto il modulo attende il canale pronto per un massimo di dieci secondi. Ritenta gli invii su ENOTCONN e interrompe l'apertura alla disconnessione. Da provare su hardware. |
| Notifiche e più coppie | Limitati gli avvisi durante riconnessioni ravvicinate. Se la scelta è ambigua, la connessione passa dalle impostazioni di Plasma. |
| Polling e test | BlueZ segnala i cambiamenti su una connessione persistente. Un bus di prova verifica gli eventi e l'identità della connessione. I test Rust coprono sincronizzazione, timeout, riconnessione e pausa. |

La pressione lunga mantiene le etichette attuali fino alla prova fisica. Il rilevamento conversazione continua a configurare le cuffie senza modificare autonomamente il volume di sistema.
