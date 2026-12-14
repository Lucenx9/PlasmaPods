# Guida a PlasmaPods

[PlasmaPods](../README.it.md) · [English](guide.md)

## Demo

Esegui gli esempi dalla cartella del progetto dopo aver seguito le [istruzioni per la demo](../README.it.md#prova-senza-installare).

Per usare Breeze scuro esegui `PLASMAPODS_DARK=1 ./scripts/demo`. Con `./scripts/demo A3048 A2096` puoi passare tra due coppie simulate dal menu del nome.

| Profilo simulato | Comando | Cosa osservare |
| --- | --- | --- |
| AirPods Pro 2 | `./scripts/demo A3048` | Tre anelli di carica e audio adattivo |
| AirPods 4 | `./scripts/demo A3053` | Carica di auricolari e custodia, senza controllo del rumore |
| AirPods Max 1 | `./scripts/demo A2096` | Un anello di carica, trasparenza e riduzione del rumore |

<details>
<summary>Confronta AirPods 4 e AirPods Max nella demo</summary>

<p align="center">
  <img width="335" src="images/airpods-4-it.png" alt="AirPods 4 con tre anelli di carica, pausa automatica e volume">
  <img width="335" src="images/max-it.png" alt="AirPods Max con un anello di carica e tre modalità di ascolto">
</p>

</details>

Consulta [tutti i modelli e le prove di compatibilità](compatibility.md). Per [segnalare i risultati su hardware reale](https://github.com/Lucenx9/PlasmaPods/issues/new?template=hardware.yml), indica il numero del modello, le versioni di firmware, Plasma e BlueZ e cosa ha funzionato. Con il servizio installato e attivo, esegui `./scripts/diagnostics` e controlla il rapporto locale prima di condividerlo. Ometti nomi Bluetooth, indirizzi, numeri di serie e chiavi. Per i [problemi di sicurezza usa il canale privato](../SECURITY.md).

## Installazione

Segui la [procedura di installazione](../README.it.md#installazione-locale). L’archivio precompilato installa il widget e avvia il servizio subito e a ogni accesso grafico successivo. Se hai installato solo il vecchio `.plasmoid`, l’archivio completo sostituisce la copia locale. Evita di sovrapporre una copia locale a un pacchetto di sistema.

## Aggiornamenti

**Archivio precompilato** · Il timer utente di systemd controlla GitHub ogni giorno e recupera un controllo saltato al prossimo accesso. Usa Python 3 e `curl` senza login. Scarica solo versioni successive presenti nell’elenco approvato su `main`, controlla l’impronta SHA-256 e aggiorna widget e servizio insieme. Le beta ricevono anche le beta successive. Una volta installata una stabile, riceverai solo stabili.

| Operazione | Comando |
| --- | --- |
| Controlla e installa ora | `systemctl --user start plasmapods-update.service` |
| Prossimo controllo | `systemctl --user list-timers plasmapods-update.timer` |
| Disattiva | `systemctl --user disable --now plasmapods-update.timer` |
| Riattiva | `systemctl --user enable --now plasmapods-update.timer` |
| Ultimo esito | `journalctl --user -u plasmapods-update.service -n 25` |

La disattivazione resta valida dopo un aggiornamento manuale. Puoi anche installare un nuovo archivio verificato con `./scripts/install --prebuilt`. Preferenze e cronologia restano al loro posto. Il servizio attivo si riavvia durante l’aggiornamento. Se il pannello mostra ancora il vecchio widget, esci e rientra in Plasma. Se la verifica fallisce, l’archivio viene scartato. Controlla il registro prima di riprovare.

**Pacchetti di sistema** · Per Debian, Fedora e Arch segui la [guida ai pacchetti](packaging.md#system-installation). Il timer è riservato all’archivio personale. Negli esempi usa `plasmapods-cli` al posto di `~/.local/bin/plasmapods-cli`.

Per consultare il registro del servizio usa `journalctl --user -u plasmapods.service -b`. Il modulo Rust lascia la radio e i profili audio sotto il controllo di Plasma, BlueZ e WirePlumber.

## Lingua

Apri le impostazioni delle AirPods e scegli una lingua. **Sistema** segue Plasma e usa l’inglese se manca una traduzione. La modifica si applica subito, anche a cuffie scollegate se il servizio è attivo. Nella demo la scelta dura fino alla chiusura.

## Dispositivi connessi

Il modulo cerca dispositivi già associati che espongono l'UUID AACP sull'adattatore predefinito. Gestisce una coppia alla volta e privilegia una connessione attiva. Ascolta gli eventi di BlueZ su una sessione persistente. Se ci sono più coppie, scegli quella da controllare dal menu del nome. Un punto indica le coppie connesse. La selezione di una coppia scollegata richiede la connessione Bluetooth. PlasmaPods lascia connessa la coppia precedente e non modifica direttamente l’uscita audio predefinita. Dopo un errore di comunicazione riprova dopo cinque secondi. Limita gli avvisi di riconnessione per la stessa coppia a uno ogni 30 secondi.

Le impostazioni mostrano il firmware se disponibile. Per rinominare le cuffie usa un nome da 1 a 255 byte UTF-8. Il nome cambia alla conferma delle cuffie. I seriali compaiono su richiesta e scompaiono uscendo dalle impostazioni. Altri processi sul bus di sessione possono richiederli esplicitamente. Lo stato ordinario e la diagnostica li escludono.

## Pannello e scorciatoie

Fai clic destro sull’icona nel pannello per le modalità di ascolto supportate e il rilevamento conversazione. Nelle preferenze puoi sostituire l’icona con la percentuale più bassa tra gli auricolari disponibili oppure con la carica delle Max. La custodia è esclusa. In assenza di letture ricompare l’icona.

Dopo l’installazione, esci dalla sessione e accedi di nuovo. Apri **Impostazioni di sistema → Tastiera → Scorciatoie** e cerca **PlasmaPods**. Assegna i tasti per disattivare il controllo del rumore o attivare Riduzione del rumore, Trasparenza o Adattiva. Le quattro scorciatoie sono inizialmente libere. Tramite `busctl` richiedono al servizio in esecuzione una modalità per le cuffie attive. Valgono gli stessi limiti del dispositivo. Il pannello può restare chiuso.

Attiva **Mostra i cambi di modalità di ascolto sullo schermo** per usare l’indicatore di Plasma mentre il widget è caricato. I cambi dal pannello, da tastiera o dallo stelo compaiono dopo la conferma delle AirPods. La prima lettura alla connessione non genera avvisi.

## Modalità di ascolto

La modalità di ascolto cambia sullo schermo quando le cuffie la riportano. Anche una variazione dallo stelo conclude l'attesa. Il cursore adattivo indica il rumore lasciato passare, mentre le cuffie ricevono l'intensità della riduzione. Per le altre impostazioni la dicitura «inviato» distingue un valore richiesto da una lettura delle cuffie. Il firmware può ignorare la richiesta. Se manca la lettura di un comando supportato, «salvato» indica la scelta per questa coppia e «predefinito» il valore iniziale. Il dato delle AirPods sostituisce queste indicazioni appena arriva. Il trattino resta per le misurazioni mancanti.

PlasmaPods ricorda per ogni coppia gli interruttori, i cursori, i gesti e la modalità di ascolto confermata. Alla riconnessione richiede di nuovo le modifiche supportate. La sola visualizzazione di un valore predefinito non invia comandi. Il ciclo iniziale alterna Riduzione del rumore e Trasparenza. Una pressione silenzia il microfono, due terminano la chiamata. I tempi di pressione e l’intervallo di scorrimento partono da Standard. Il widget assume lo scorrimento del volume attivo, la rotazione normale della Digital Crown e le opzioni Riduzione con un auricolare, Consenti modalità Spento, Volume personalizzato e Rilevamento conversazione disattivate. Il cursore adattivo parte dal centro e i toni dal 75%. «Predefinito del widget» indica una stima. Il 75% dei toni e l’intervallo standard seguono [LibrePods 89356c0](https://github.com/librepods-org/librepods/blob/89356c08cea3db0b6b54792d9329d09a87cc85fa/android/app/src/main/java/me/kavishdevar/librepods/presentation/screens/AccessibilitySettingsScreen.kt). La posizione centrale e gli stati degli interruttori sono scelte di PlasmaPods. Apple documenta il [ciclo](https://support.apple.com/it-it/108764) e i [gesti in chiamata](https://support.apple.com/it-it/guide/airpods/dev57e5b7e58/27/web/27). Premi un interruttore con «predefinito del widget» per attivarlo o disattivarlo esplicitamente.

Se un comando rimane «inviato», PlasmaPods richiede un aggiornamento alle AirPods dopo una breve pausa. La richiesta non ripete la modifica. Per la riduzione del rumore con un solo auricolare e per la modalità Spento serve la conferma delle cuffie. Alcuni firmware possono rimandarla alla riconnessione.

![Attesa della conferma delle AirPods nella demo](images/listening-confirmation-it.png)

![Comandi AirPods prima delle letture nella demo](images/default-controls-it.png)

**Comandi AirPods** mostra le azioni disponibili per il modello. Seleziona almeno due modalità da alternare con una pressione lunga e premi Applica. Per includere «Spento» sulle Pro 2 e 3 serve la conferma di «Consenti modalità Spento». Puoi regolare tempi di pressione, scorrimento del volume e intervallo, toni, gesti in chiamata e rotazione della Digital Crown, a seconda del modello. I gesti in chiamata configurano le cuffie.

Se hai salvato una sequenza che include «Spento», PlasmaPods attende la conferma delle AirPods prima di ripristinarla. Se cambi manualmente «Consenti modalità Spento», annulli il ripristino in attesa. [Vedi i comandi con il testo di «Volume dei toni» ingrandito](images/controls-large-it.png).

## Profili di ascolto

**Profili di ascolto** salva per ogni coppia quattro configurazioni per musica, lavoro, viaggio e gioco. Ogni profilo comprende la modalità e i valori confermati di livello adattivo, volume personalizzato e rilevamento conversazione. Salva il profilo prima di assegnargli una regola. Scegli **Assegna l’app in riproduzione** oppure inserisci l’ID a mano. Il servizio usa in ordine di priorità l’ID del portale, l’ID dell’app nel server audio e il nome dell’eseguibile. Se mancano tutti e tre e anche il PID, icona, nome dell’app e nome del nodo devono identificare un unico lettore MPRIS locale che riproduce un solo flusso sulle AirPods. Con le regole attive il servizio controlla circa ogni tre secondi quale applicazione riproduce sulle AirPods. Applica il profilo quando identifica un’unica app e rispetta le modifiche manuali anche dopo una pausa, finché cambia app o si riconnettono le cuffie. Rimuovere la regola conserva il profilo.

In **Audio e riproduzione** puoi scegliere le cuffie come uscita predefinita. Il server audio decide quali flussi già attivi spostare. **Ripristina queste impostazioni alla riconnessione** memorizza la modalità, il livello adattivo, il volume personalizzato e il rilevamento conversazione confermati dalle cuffie. Alla connessione successiva il servizio aspetta un secondo dal riconoscimento del modello e richiede le sole modifiche supportate di cui ha ricevuto una lettura. Un comando manuale annulla il ripristino in attesa. Questa selezione ha la precedenza sulle singole voci che include. Finché è attiva, le modifiche a quelle voci sono temporanee. Disattivala per cancellarla. Alla riconnessione tornano disponibili le singole scelte precedenti.

## Riproduzione e conversazioni

Volume e silenziamento agiscono solo sull'uscita Bluetooth identificata dall'indirizzo delle cuffie.

Alla prima configurazione, **Pausa automatica** e **Riprendi quando le indossi di nuovo** sono attive. PlasmaPods mette in pausa la riproduzione quando togli il primo AirPod e può riprenderla se entro 30 secondi torni a indossare lo stesso numero di auricolari. Puoi disattivare la pausa o la ripresa oppure scegliere **Pausa solo quando togli l’ultimo AirPod**. Disattivando la pausa automatica sospendi anche la ripresa. Quando riattivi la pausa, ritrovi la scelta precedente per la ripresa.

Per la pausa occorrono un solo flusso attivo sulle AirPods e un unico lettore MPRIS locale corrispondente. PlasmaPods controlla prima l’identificativo dell’app nel portale. Per i flussi nativi verifica l’ID del processo o il nome dell’eseguibile.

Se mancano entrambi, PlasmaPods confronta `application.id` del flusso audio con la voce `DesktopEntry` del lettore MPRIS. Se manca anche questo identificativo, il nome dell’icona deve corrispondere alla voce desktop e i nomi dell’app e del nodo audio devono coincidere con l’ultima parte della voce. Il solo nome visualizzato non basta. Se i metadati mancano o sono ambigui la pausa può non funzionare, in particolare con Flatpak, Snap, Chromium ed Electron.

PlasmaPods può riavviare solo un lettore che ha messo in pausa, con lo stesso flusso sulla stessa uscita e senza altri flussi attivi. Al reinserimento, se Chromium conferma la pausa tramite MPRIS, PlasmaPods può riprendere il video anche mentre il browser mantiene attivo il flusso per alcuni secondi in silenzio. Alcuni lettori eliminano il flusso in pausa e impediscono la ripresa.

Su AirPods 4 ANC, 5, Pro 2 e Pro 3 puoi attivare due o tre pressioni per passare al brano successivo o precedente. Il widget ricorda la scelta per questa coppia. Usala solo se il Bluetooth non cambia già traccia. PlasmaPods inoltra i comandi quando identifica un solo lettore MPRIS attivo sulle AirPods.

La pressione lunga regola la durata. Il cambio di microfono può interrompere il collegamento con un altro dispositivo. Volume personalizzato e rilevamento conversazione inviano le impostazioni alle cuffie. Durante una conversazione puoi impostare un limite di volume, scegliere una percentuale del volume iniziale o mettere in pausa. Il volume predefinito è **Invariato**. Nella seconda fase scende al 60% del valore scelto. La ripresa dopo una conversazione si attiva separatamente e richiede una pausa inferiore a 30 secondi. Una variazione dello stato di riproduzione annulla la ripresa. Alcuni lettori non segnalano le azioni manuali. Torna gradualmente al livello iniziale a fine conversazione o dopo 60 secondi senza aggiornamenti. PlasmaPods esclude le uscite amplificate o sbilanciate e interrompe la regolazione se cambi uscita o volume. La perdita dell’uscita o un arresto improvviso del servizio possono impedire il ripristino.

## Batteria

Se un aggiornamento della batteria riguarda un solo componente, per gli altri resta visibile l'ultima lettura della sessione. Una segnalazione esplicita di dato assente cancella il valore e la disconnessione azzera le letture in tempo reale. Durante la ricarica ottimizzata resta visibile la percentuale. Il comando del limite di carica appare solo sulle Pro 3 dopo una lettura valida dalle cuffie.

In **Pannello e notifiche** puoi attivare avvisi al 20% e al 10% per ciascun auricolare o per le Max in scarica. Una nuova sessione o una ricarica di oltre tre punti sopra la soglia riattiva l’avviso. La custodia è esclusa. Le cuffie distinguono auricolare principale e secondario, ruoli che possono invertirsi. Il pannello ne riassume lo stato. Le impostazioni mostrano lo stato di ciascun auricolare senza attribuire un lato incerto.

**Condividi il livello batteria con Plasma** è disattivato per impostazione predefinita. Per le cuffie abilitate, PlasmaPods comunica a BlueZ la percentuale più bassa tra gli auricolari con una lettura disponibile o la carica delle Max. Anche altri programmi locali possono leggerla sul bus di sistema. La visualizzazione nel monitor delle batterie di Plasma dipende dal supporto di BlueZ e UPower. PlasmaPods mantiene l’eventuale fonte già presente e interrompe la condivisione quando mancano le letture o termina la connessione. Le percentuali separate e la carica della custodia restano nel widget. La demo non registra alcuna fonte di dati.

**Cronologia batteria** è disattivata inizialmente. Conserva fino a 48 campioni per coppia a distanza di almeno tre minuti in `$XDG_STATE_HOME/plasmapods/history`, di solito `~/.local/state/plasmapods/history`. Il nome del file contiene l’indirizzo Bluetooth. Puoi cancellare i dati e ricominciare o disattivare la cronologia per eliminarli. Le stime richiedono almeno tre letture nella stessa scarica su un intervallo di almeno 15 minuti e un calo di tre punti percentuali. L’autonomia presuppone che il consumo rimanga costante.

Con una coppia selezionata, `plasmapods-cli history clear` cancella i dati e `plasmapods-cli history off` interrompe anche la raccolta. Entrambi funzionano con le cuffie scollegate. Per disattivare la raccolta per tutte le coppie ed eliminare anche i dati delle cuffie non più associate, esegui `~/.local/bin/plasmapods-cli history erase-all`. Il servizio utente deve essere attivo. Gli altri processi sul bus di sessione possono leggere la cronologia attiva e le regole salvate.

## Prossimità e connessione

La prossimità è sperimentale e disattivata inizialmente. Aprire il coperchio può generare un annuncio, ma il rilevamento non è garantito. Le Max sono escluse. Al primo rilevamento resta la notifica di prossimità. Se attivi l’animazione, il widget mostra un popup all’apertura. Deve aver rilevato la custodia chiusa meno di 90 secondi prima. I dati in cache di BlueZ non possono attivare l’animazione o creare una lettura con orario. Una custodia già aperta può passare inosservata. A cuffie scollegate il pannello mostra per 15 minuti l’ultima lettura BLE con l’ora. Il dato resta in memoria e si cancella disattivando la prossimità. La demo simula anche il coperchio.

Attiva la prossimità separatamente per ogni coppia di auricolari mentre è connessa. Il servizio richiede le chiavi tramite AACP. Consenti l’accesso al portafoglio locale di KWallet 6 e attendi la notifica di salvataggio. Le chiavi non finiscono nelle preferenze, nei log o nell’interfaccia del widget. Prima di rimuovere l’associazione disattiva la prossimità per eliminare la voce dalla cartella PlasmaPods. Se KWallet rifiuta l’operazione o il servizio si arresta prima della conferma, eliminala manualmente. Il servizio mantiene le chiavi in memoria per i dispositivi associati con prossimità attiva.

Quando le AirPods sono disconnesse, il servizio verifica l’indirizzo privato e decifra le batterie nei record compatibili di 27 byte, anche quando il campo della lunghezza contiene flag o lo stesso annuncio Apple include altri record. Una notifica nativa di Plasma mostra le percentuali disponibili e la ricarica. Se le letture si susseguono a meno di 90 secondi l’una dall’altra, la notifica appare una volta sola. Questi dati restano separati dalla sessione AACP. Serve un adattatore predefinito acceso con supporto per Advertisement Monitor di BlueZ. Il monitor si registra di nuovo al risveglio segnalato da logind. Senza chiavi o annunci compatibili il rilevamento non funziona.

La connessione automatica si attiva a parte per ogni dispositivo. Richiede una lettura valida e un annuncio di disponibilità. Dopo una disconnessione da KDE, il servizio attende almeno 90 secondi senza annunci validi prima di considerare un nuovo rilevamento. Il servizio si collega solo al dispositivo Bluetooth già associato e rinuncia se vede altre AirPods connesse. Attende almeno due minuti fra i tentativi e conserva in memoria gli ultimi 64 indirizzi privati già usati per ogni dispositivo. Se disconnetti le AirPods da PlasmaPods, i tentativi si fermano finché le riconnetti manualmente, disattivi la prossimità o riavvii il servizio. Il formato BLE non autentica il messaggio e non impedisce di ritrasmettere annunci registrati. Il rilevamento non garantisce la presenza fisica.

## Dati salvati

Lingua e percentuale nel pannello sono comuni a tutte le coppie. Pausa, ripresa, volume durante le conversazioni e avvisi sono salvati per indirizzo Bluetooth in `$XDG_CONFIG_HOME/plasmapods/preferences.json` (di norma sotto `~/.config`). Le impostazioni precedenti diventano i valori predefiniti. Tieni privato questo file. La prossimità e la riconnessione automatica sono opzioni separate per coppia.

La [rimozione](../README.it.md#rimozione) conserva i dati. Per cancellarli, rimuovi `${XDG_CONFIG_HOME:-$HOME/.config}/plasmapods` e `${XDG_STATE_HOME:-$HOME/.local/state}/plasmapods/history`.

## CLI

**Dispositivo e diagnostica** mostra le versioni firmware ricevute e lo stato dei collegamenti. I comandi da terminale usano la coppia corrente sul bus di sessione. Il rapporto diagnostico esclude nomi, seriali, indirizzi, regole e cronologia. Esegui la diagnostica con il servizio attivo.

```sh
~/.local/bin/plasmapods-cli diagnostics
```

L’esempio seguente modifica la modalità di ascolto.

```sh
~/.local/bin/plasmapods-cli mode adaptive
```

Attendi la conferma delle AirPods. Questi comandi sovrascrivono il profilo Musica, lo applicano e lo assegnano a Spotify.

```sh
~/.local/bin/plasmapods-cli profile save music
~/.local/bin/plasmapods-cli profile apply music
~/.local/bin/plasmapods-cli rule music com.spotify.Client
```

Questo comando rimuove la regola e conserva il profilo.

```sh
~/.local/bin/plasmapods-cli rule music -
```

In **Audio e riproduzione → Microfono** puoi scegliere **Automatico**, **Destro** o **Sinistro**. PlasmaPods ricorda la scelta per queste AirPods e la invia alla riconnessione. Se manca sia la scelta sia una lettura dalle cuffie, il widget mostra **Automatico** come valore predefinito. Il lato è indipendente dall’HD.

![Lato del microfono predefinito nel widget simulato](images/mic-side-it.png)

Con cuffie riconosciute e uscita stereo A2DP puoi attivare **Microfono HD (Experimental)** dallo stesso menu. Se l’app apre prima il microfono Bluetooth, scegli **Attiva HD e mantieni lo stereo**. Il passaggio automatico al vivavoce può essere sospeso per tutte le cuffie Bluetooth fino allo spegnimento dell’HD. Per lasciare invariate le impostazioni di WirePlumber scegli **Attiva HD senza modifiche**. Seleziona **PlasmaPods HD** nell’app. L’HD resta disponibile tra le chiamate. Controlla l’indicatore quando riagganci perché un’app può tenere aperto il microfono. Per riutilizzare la stessa modalità alle prossime connessioni, seleziona **Ricorda questa scelta alla riconnessione di queste AirPods** prima di attivare l’HD. L’opzione parte attiva se la scelta è già salvata. Premi il microfono nel widget per disattivare l’HD e cancellare la preferenza. La modalità sperimentale è disattivata per impostazione predefinita. Vedi la [guida alla prova e ai comandi facoltativi per KDE Connect](microphone.md).

![Opzioni per il microfono HD nel widget simulato](images/hd-stereo-it.png)

## Verifica

La configurazione di sviluppo usa Debian 13, Plasma 6.3, Qt 6.8 e Rust 1.94.0. I test richiedono Python 3.11 o successivo.

`./scripts/check` verifica la coerenza delle versioni, i comandi degli agenti su dati locali e le traduzioni. Esegue anche fmt, Clippy, test Rust, prove con BlueZ e lettori MPRIS simulati su bus privati, controlli delle risorse della demo, avvio senza radio e test Qt Quick nelle lingue supportate. Per verificare le AirPods Pro 2, segui questi passaggi.

1. Avvia il modulo con Bluetooth spento, poi riaccendilo e collega le cuffie da Plasma.
2. Confronta le tre percentuali con una lettura recente. Controlla che l'indicatore della custodia non mostri zero quando il dato manca.
3. Cambia modalità dal pannello e dallo stelo. Verifica la risposta con uno e due auricolari e il comportamento se la modalità «Spento» è vietata.
4. Verifica volume e pausa prima con le cuffie e poi con gli altoparlanti come uscita predefinita. Non devono cambiare il codec o il profilo degli altri dispositivi.
5. Disconnetti, riconnetti e prova dopo sospensione e ripresa. Controlla che i dati precedenti spariscano e che ci sia un solo processo.
6. Confronta gli estremi del cursore adattivo e le tre durate della pressione lunga. Prova la pausa da app native e Flatpak, poi con un'altra uscita in uso.
7. Esci e rientra rapidamente in Plasma. Controlla che il servizio e l'icona tornino disponibili dopo la connessione.

La [checklist hardware completa](https://github.com/Lucenx9/PlasmaPods/blob/main/.scratch/plasma/issues/01-airpods-pro-2.md) include anche le prove delle scorciatoie, del ripristino e della prossimità. La [revisione dell’integrazione](https://github.com/Lucenx9/PlasmaPods/blob/main/.scratch/integration/review.md) riporta i problemi emersi e le correzioni.

## Architettura e licenza

Il modulo Rust pubblica sul bus utente il nome e l'interfaccia `io.github.Lucenx9.PlasmaPods`, percorso `/PlasmaPods`. `Wait(s)` accetta lo stato JSON precedente, o una stringa vuota per la lettura iniziale. Risponde al primo cambiamento o dopo 18 secondi. `Set(ss)` accetta una chiave e un valore numerico decimale, tranne `profileRule` (numero da 1 a 4 seguito da due punti e dall’eventuale ID applicazione), `rename` (un nome) e `select` o `forget` (un ID di `pairs` valido fino al riavvio del servizio). Passa `current` prima di chiave e valore a `SetFor(sss)` per rifiutare i comandi se nel frattempo è cambiata la coppia. `SerialNumbers()` restituisce un array JSON con i seriali di dispositivo, sinistro e destro o valori nulli. La chiave `language` accetta `0` per il sistema, `1` per l'inglese e `2` per l'italiano. Il widget aggiunge il prefisso `remember.` ai comandi hardware da memorizzare, ad esempio `remember.stem`. I comandi senza prefisso mantengono il comportamento precedente. Il plasmoide non invoca comandi di shell.

La [revisione iniziale](review.md) riporta i problemi individuati e le correzioni. La decisione grafica è descritta in [ADR 0001](adr/0001-plasma.md). I riferimenti al protocollo LibrePods sono in [NOTICE](../NOTICE). Licenza [AGPL-3.0-only](../LICENSE).

[Logo di PlasmaPods](branding/logo.svg) · [Anteprima social](branding/social-preview.png)
