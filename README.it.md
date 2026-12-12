# ![PlasmaPods](docs/branding/banner.svg)

[English](README.md) · **Italiano** · [Demo](#prova-senza-installare) · [Installazione](#installazione-locale) · [Compatibilità](#compatibilità) · [Rimozione](#rimozione) · [Contribuisci](CONTRIBUTING.md)

[![Verifiche automatiche](https://github.com/Lucenx9/PlasmaPods/actions/workflows/check.yml/badge.svg)](https://github.com/Lucenx9/PlasmaPods/actions/workflows/check.yml)
[![KDE Plasma 6.3+](docs/branding/plasma.svg)](#requisiti)
[![AGPL-3.0-only](docs/branding/license.svg)](LICENSE)

Controlla la carica di ogni auricolare e della custodia. Cambia modalità di ascolto, regola il volume e apri le impostazioni dal **pannello di KDE Plasma 6**. Un servizio Rust collega il plasmoide nativo in QML alle AirPods.

**Sperimentale.** Le AirPods Pro 2 sono il modello di riferimento. Le immagini e i test usano dispositivi simulati. Nessun modello ha ancora superato tutte le prove su hardware reale.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/anelli.png">
    <img width="340" src="docs/images/demo-it.gif" alt="Demo AirPods Pro 2 con passaggio tra Adattiva, Riduzione e Trasparenza e regolazione del volume">
  </picture>
  <img width="330" src="docs/images/impostazioni.png" alt="Impostazioni AirPods con livelli di carica, profili di ascolto e comandi del dispositivo">
</p>

## Prova senza installare

Da una sessione grafica KDE con i [requisiti di compilazione](#requisiti), esegui

```sh
git clone https://github.com/Lucenx9/PlasmaPods.git
cd PlasmaPods
./scripts/demo
```

Seleziona **Riduzione**, poi **Adattiva** per visualizzare il cursore del rumore. Apri le impostazioni in alto a destra per cambiare lingua. La demo avvia il plasmoide e il servizio reali su un bus di sessione privato, senza usare il Bluetooth o modificare il volume di sistema. Alla chiusura della finestra le preferenze della demo vengono eliminate.

Per usare Breeze scuro come nelle immagini esegui `PLASMAPODS_DARK=1 ./scripts/demo`. Con `./scripts/demo A3048 A2096` puoi passare tra due coppie simulate dal menu del nome.

## Compatibilità

| Profilo simulato | Comando | Cosa osservare |
| --- | --- | --- |
| AirPods Pro 2 | `./scripts/demo A3048` | Tre anelli di carica e audio adattivo |
| AirPods 4 | `./scripts/demo A3053` | Carica di auricolari e custodia, senza controllo del rumore |
| AirPods Max 1 | `./scripts/demo A2096` | Un anello di carica, trasparenza e riduzione del rumore |

<details>
<summary>Confronta AirPods 4 e AirPods Max nella demo</summary>

<p align="center">
  <img width="335" src="docs/images/airpods-4-it.png" alt="AirPods 4 con tre anelli di carica, pausa automatica e volume">
  <img width="335" src="docs/images/max-it.png" alt="AirPods Max con un anello di carica e tre modalità di ascolto">
</p>

</details>

Consulta [tutti i modelli e le prove di compatibilità](docs/compatibility.md). Per [segnalare i risultati su hardware reale](https://github.com/Lucenx9/PlasmaPods/issues/new?template=hardware.yml), indica il numero del modello, le versioni di firmware, Plasma e BlueZ e cosa ha funzionato. Con il servizio installato e attivo, esegui `./scripts/diagnostics` e controlla il rapporto locale prima di condividerlo. Ometti nomi Bluetooth, indirizzi, numeri di serie e chiavi. Per i [problemi di sicurezza usa il canale privato](SECURITY.md).

## Lingua

Nelle impostazioni del widget scegli **Sistema**, **English** o **Italiano**. Con **Sistema**, PlasmaPods segue la lingua di Plasma e usa l'inglese per le lingue non supportate. Il selettore è disponibile anche quando le cuffie sono scollegate e il servizio è attivo. La modifica si applica subito. In modalità demo la scelta vale solo fino alla chiusura della finestra.

## Requisiti

La configurazione di sviluppo usa Debian 13, Plasma 6.3, Qt 6.8 e Rust 1.94.0. Servono Cargo, compilatore e linker C, pkg-config e i file di sviluppo di libdbus. La demo richiede anche `plasmawindowed`. Per le verifiche serve Python 3.11 o successivo. A runtime occorrono Plasma 6.3 o successivo con Kirigami, Qt Quick Controls, il plugin Qt SVG e il modulo QML workspace DBus, BlueZ, systemd utente e D-Bus di sessione. Per il volume occorrono PipeWire Pulse e `pactl` con supporto JSON. Gli avvisi usano `notify-send`.

Su Debian, partendo da un desktop KDE con Rust disponibile, i pacchetti aggiuntivi per sviluppo e verifica includono

```sh
sudo apt install git build-essential pkg-config libdbus-1-dev bluez pulseaudio-utils libnotify-bin \
  dbus-daemon python3 python3-dbus python3-gi qt6-declarative-dev-tools qml6-module-qttest
```

## Installazione locale

**Dai sorgenti** · Nella cartella del progetto, esegui `./scripts/doctor` per verificare le dipendenze. Associa le AirPods nelle impostazioni Bluetooth di Plasma e chiudi le altre app che usano il canale di controllo, incluso LibrePods. Per installare nel tuo profilo, esegui questi comandi come utente normale.

```sh
./scripts/install &&
systemctl --user daemon-reload &&
systemctl --user reenable plasmapods.service &&
systemctl --user restart plasmapods.service
```

Cerca **PlasmaPods** nella configurazione del vassoio di sistema o in **Aggiungi oggetti**. Scegli una sola posizione. L’icona Coppia occupa 22 pixel logici se c’è spazio. Per aggiornare ripeti i comandi dalla nuova cartella dei sorgenti. Il servizio si avvia a ogni accesso grafico. Se Plasma mostra ancora il vecchio widget, esci dalla sessione e rientra.

**Da archivio** · Puoi crearne uno con `./scripts/package`. Per un archivio scaricato da [GitHub Releases](https://github.com/Lucenx9/PlasmaPods/releases), [verifica la somma SHA-256 e la provenienza della build](CONTRIBUTING.md#releases) prima di estrarlo. Per installare senza Rust usa `./scripts/doctor --prebuilt` e `./scripts/install --prebuilt` al posto dei due script indicati sopra. I comandi di systemd restano gli stessi.

**Pacchetti di sistema** · Consulta la [guida ai pacchetti](docs/packaging.md) per Debian, Fedora e Arch. Usa un solo metodo di installazione alla volta. Se usi un pacchetto di sistema, sostituisci `~/.local/bin/plasmapods-cli` con `plasmapods-cli` negli esempi.

Per consultare il registro del servizio usa `journalctl --user -u plasmapods.service -b`. Il modulo Rust lascia la radio e i profili audio sotto il controllo di Plasma, BlueZ e WirePlumber.

## Comportamento e limiti

- Il modulo cerca dispositivi già associati che espongono l'UUID AACP sull'adattatore predefinito. Gestisce una coppia alla volta e privilegia una connessione attiva. Ascolta gli eventi di BlueZ su una sessione persistente. Se ci sono più coppie, scegli quella da controllare dal menu del nome. Un punto indica le coppie connesse. La selezione di una coppia scollegata richiede la connessione Bluetooth. PlasmaPods lascia connessa la coppia precedente e non modifica direttamente l’uscita audio predefinita. Dopo un errore di comunicazione riprova dopo cinque secondi. Limita gli avvisi di riconnessione per la stessa coppia a uno ogni 30 secondi.
- Se un aggiornamento della batteria riguarda un solo componente, per gli altri resta visibile l'ultima lettura della sessione. Una segnalazione esplicita di dato assente cancella il valore e la disconnessione azzera le letture in tempo reale. Durante la ricarica ottimizzata resta visibile la percentuale. Il comando del limite di carica appare solo sulle Pro 3 dopo una lettura valida dalle cuffie.
- La modalità di ascolto cambia sullo schermo quando le cuffie la riportano. Anche una variazione dallo stelo conclude l'attesa. Il cursore adattivo indica il rumore lasciato passare, mentre le cuffie ricevono l'intensità della riduzione. Per le altre impostazioni la dicitura «inviato» distingue un valore richiesto da una lettura delle cuffie. Il firmware può ignorare la richiesta. Un trattino indica un dato sconosciuto. Premi una voce con il trattino per scegliere se attivarla o disattivarla.
- La pressione lunga regola la durata. Il cambio di microfono può interrompere il collegamento con un altro dispositivo. Volume personalizzato e rilevamento conversazione inviano le impostazioni alle cuffie. Durante una conversazione puoi impostare un limite di volume, scegliere una percentuale del volume iniziale o mettere in pausa. Il volume predefinito è **Invariato**. Nella seconda fase scende al 60% del valore scelto. La ripresa dopo una conversazione si attiva separatamente e richiede una pausa inferiore a 30 secondi. Una variazione dello stato di riproduzione annulla la ripresa. Alcuni lettori non segnalano le azioni manuali. Torna gradualmente al livello iniziale a fine conversazione o dopo 60 secondi senza aggiornamenti. PlasmaPods esclude le uscite amplificate o sbilanciate e interrompe la regolazione se cambi uscita o volume. La perdita dell’uscita o un arresto improvviso del servizio possono impedire il ripristino.
- Volume e silenziamento agiscono solo sull'uscita Bluetooth identificata dall'indirizzo delle cuffie. La pausa automatica è disattivata inizialmente. Puoi scegliere la pausa quando togli il primo o l’ultimo auricolare. Occorrono un solo flusso attivo sulle AirPods e un unico lettore MPRIS locale corrispondente. Per i lettori multiprocesso, PlasmaPods confronta anche la voce desktop MPRIS con l'identificativo dell'app nel portale o il nome dell'eseguibile. Se i metadati mancano o sono ambigui la pausa può non funzionare, in particolare con Flatpak, Snap, Chromium ed Electron. Con la pausa attiva, **Riprendi quando le indossi di nuovo** può riavviare entro 30 secondi un singolo lettore messo in pausa da PlasmaPods. Servono lo stesso numero di auricolari indossati, lo stesso lettore in pausa e lo stesso flusso sulla stessa uscita, senza altri flussi attivi. Alcuni lettori eliminano il flusso in pausa e impediscono la ripresa.
- Su AirPods 4 ANC, 5, Pro 2 e Pro 3 puoi attivare due o tre pressioni per passare al brano successivo o precedente. La scelta vale per la connessione corrente. Usala solo se il Bluetooth non cambia già traccia. PlasmaPods inoltra i comandi quando identifica un solo lettore MPRIS attivo sulle AirPods.
- Le impostazioni mostrano il firmware se disponibile. Per rinominare le cuffie usa un nome da 1 a 255 byte UTF-8. Il nome cambia alla conferma delle cuffie. I seriali compaiono su richiesta e scompaiono uscendo dalle impostazioni. Altri processi sul bus di sessione possono richiederli esplicitamente. Lo stato ordinario e la diagnostica li escludono.
- Fai clic destro sull’icona nel pannello per le modalità di ascolto supportate e il rilevamento conversazione. Nelle preferenze puoi sostituire l’icona con la percentuale più bassa tra gli auricolari disponibili oppure con la carica delle Max. La custodia è esclusa. In assenza di letture ricompare l’icona.
- Lingua e percentuale nel pannello sono comuni a tutte le coppie. Pausa, ripresa, volume durante le conversazioni e avvisi sono salvati per indirizzo Bluetooth in `$XDG_CONFIG_HOME/plasmapods/preferences.json` (di norma sotto `~/.config`). Le impostazioni precedenti diventano i valori predefiniti. Tieni privato questo file. La prossimità e la riconnessione automatica sono opzioni separate per coppia.

## Impostazioni AirPods

- **Comandi AirPods** mostra le azioni disponibili per il modello. Seleziona almeno due modalità da alternare con una pressione lunga e premi Applica. Per includere «Spento» sulle Pro 2 e 3 serve la conferma di «Consenti modalità Spento». Puoi regolare tempi di pressione, scorrimento del volume e intervallo, toni, gesti in chiamata e rotazione della Digital Crown, a seconda del modello. I gesti in chiamata configurano le cuffie.
- In **Audio e riproduzione** puoi scegliere le cuffie come uscita predefinita. Il server audio decide quali flussi già attivi spostare. **Ripristina queste impostazioni alla riconnessione** memorizza la modalità, il livello adattivo, il volume personalizzato e il rilevamento conversazione confermati dalle cuffie. Alla connessione successiva il servizio aspetta un secondo dal riconoscimento del modello e richiede le sole modifiche supportate di cui ha ricevuto una lettura. Un comando manuale annulla il ripristino in attesa. Disattiva per cancellare la selezione e riattiva per aggiornarla.
- In **Pannello e notifiche** puoi attivare avvisi al 20% e al 10% per ciascun auricolare o per le Max in scarica. Una nuova sessione o una ricarica di oltre tre punti sopra la soglia riattiva l’avviso. La custodia è esclusa. Le cuffie distinguono auricolare principale e secondario, ruoli che possono invertirsi. Il pannello ne riassume lo stato. Le impostazioni mostrano lo stato di ciascun auricolare senza attribuire un lato incerto.
- Dopo l’installazione, esci dalla sessione e accedi di nuovo. Apri **Impostazioni di sistema → Tastiera → Scorciatoie** e cerca **PlasmaPods**. Assegna i tasti per disattivare il controllo del rumore o attivare Riduzione del rumore, Trasparenza o Adattiva. Le quattro scorciatoie sono inizialmente libere. Tramite `busctl` richiedono al servizio in esecuzione una modalità per le cuffie attive. Valgono gli stessi limiti del dispositivo. Il pannello può restare chiuso.
- Attiva **Mostra i cambi di modalità di ascolto sullo schermo** per usare l’indicatore di Plasma mentre il widget è caricato. I cambi dal pannello, da tastiera o dallo stelo compaiono dopo la conferma delle AirPods. La prima lettura alla connessione non genera avvisi.
- **Condividi il livello batteria con Plasma** è disattivato per impostazione predefinita. Per le cuffie abilitate, PlasmaPods comunica a BlueZ la percentuale più bassa tra gli auricolari con una lettura disponibile o la carica delle Max. Anche altri programmi locali possono leggerla sul bus di sistema. La visualizzazione nel monitor delle batterie di Plasma dipende dal supporto di BlueZ e UPower. PlasmaPods mantiene l’eventuale fonte già presente e interrompe la condivisione quando mancano le letture o termina la connessione. Le percentuali separate e la carica della custodia restano nel widget. La demo non registra alcuna fonte di dati.

## Profili, cronologia e comandi da terminale

**Profili di ascolto** salva per ogni coppia quattro configurazioni per musica, lavoro, viaggio e gioco. Ogni profilo comprende la modalità e i valori confermati di livello adattivo, volume personalizzato e rilevamento conversazione. Salva il profilo prima di assegnargli una regola. Scegli **Assegna l’app in riproduzione** oppure inserisci l’ID a mano. Il servizio usa in ordine di priorità l’ID del portale, l’ID dell’app nel server audio e il nome dell’eseguibile. Con le regole attive il servizio controlla circa ogni tre secondi quale applicazione riproduce sulle AirPods. Applica il profilo quando identifica un’unica app e rispetta le modifiche manuali anche dopo una pausa, finché cambia app o si riconnettono le cuffie. Rimuovere la regola conserva il profilo.

**Cronologia batteria** è disattivata inizialmente. Conserva fino a 48 campioni per coppia a distanza di almeno tre minuti in `$XDG_STATE_HOME/plasmapods/history`, di solito `~/.local/state/plasmapods/history`. Il nome del file contiene l’indirizzo Bluetooth. Puoi cancellare i dati e ricominciare o disattivare la cronologia per eliminarli. Le stime richiedono almeno tre letture nella stessa scarica su un intervallo di almeno 15 minuti e un calo di tre punti percentuali. L’autonomia presuppone che il consumo rimanga costante.

Con una coppia selezionata, `plasmapods-cli history clear` cancella i dati e `plasmapods-cli history off` interrompe anche la raccolta. Entrambi funzionano con le cuffie scollegate. Per disattivare la raccolta per tutte le coppie ed eliminare anche i dati delle cuffie non più associate, esegui `~/.local/bin/plasmapods-cli history erase-all`. Il servizio utente deve essere attivo. Gli altri processi sul bus di sessione possono leggere la cronologia attiva e le regole salvate.

**Dispositivo e diagnostica** mostra le versioni firmware ricevute e lo stato dei collegamenti. I comandi da terminale usano la coppia corrente sul bus di sessione. Il rapporto diagnostico esclude nomi, seriali, indirizzi, regole e cronologia. Questi esempi modificano anche le cuffie. Attendi la conferma della modalità prima di salvare il profilo. L’ultima riga rimuove la regola.

```sh
~/.local/bin/plasmapods-cli diagnostics
~/.local/bin/plasmapods-cli mode adaptive
~/.local/bin/plasmapods-cli profile save music
~/.local/bin/plasmapods-cli profile apply music
~/.local/bin/plasmapods-cli rule music com.spotify.Client
~/.local/bin/plasmapods-cli rule music -
```

Vedi la [prova isolata del microfono e i comandi facoltativi per KDE Connect](docs/microphone.md). La cattura dal vivo e il passaggio automatico al telefono restano sperimentali e non sono disponibili nel servizio.

## Prossimità e connessione

Attiva la prossimità separatamente per ogni coppia di auricolari mentre è connessa. Il servizio richiede le chiavi tramite AACP. Consenti l’accesso al portafoglio locale di KWallet 6 e attendi la notifica di salvataggio. Le chiavi non finiscono nelle preferenze, nei log o nell’interfaccia del widget. Prima di rimuovere l’associazione disattiva la prossimità per eliminare la voce dalla cartella PlasmaPods. Se KWallet rifiuta l’operazione o il servizio si arresta prima della conferma, eliminala manualmente. Il servizio mantiene le chiavi in memoria per i dispositivi associati con prossimità attiva.

Quando le AirPods sono disconnesse, il servizio verifica l’indirizzo privato e decifra le batterie negli annunci Apple compatibili di 27 byte. Una notifica nativa di Plasma mostra le percentuali disponibili e la ricarica. Se le letture si susseguono a meno di 90 secondi l’una dall’altra, la notifica appare una volta sola. Questi dati restano separati dalla sessione AACP. Serve un adattatore predefinito acceso con supporto per Advertisement Monitor di BlueZ. Il monitor si registra di nuovo al risveglio segnalato da logind. Senza chiavi o annunci compatibili il rilevamento non funziona.

La connessione automatica si attiva a parte per ogni dispositivo. Richiede una lettura valida e un annuncio di disponibilità. Dopo una disconnessione da KDE, il servizio attende almeno 90 secondi senza annunci validi prima di considerare un nuovo rilevamento. Il servizio si collega solo al dispositivo Bluetooth già associato e rinuncia se vede altre AirPods connesse. Attende almeno due minuti fra i tentativi e conserva in memoria gli ultimi 64 indirizzi privati già usati per ogni dispositivo. Se disconnetti le AirPods da PlasmaPods, i tentativi si fermano finché le riconnetti manualmente, disattivi la prossimità o riavvii il servizio. Il formato BLE non autentica il messaggio e non impedisce di ritrasmettere annunci registrati. Il rilevamento non garantisce la presenza fisica.

La prossimità è sperimentale e disattivata inizialmente. Aprire il coperchio può generare un annuncio, ma il rilevamento non è garantito. Le Max sono escluse. Al primo rilevamento resta la notifica di prossimità. Se attivi l’animazione, il widget caricato mostra anche un popup quando osserva la custodia passare da chiusa ad aperta entro 90 secondi. I dati in cache di BlueZ non possono attivare l’animazione o creare una lettura con orario. Una custodia già aperta può passare inosservata. A cuffie scollegate il pannello mostra per 15 minuti l’ultima lettura BLE con l’ora. Il dato resta in memoria e si cancella disattivando la prossimità. La demo simula anche il coperchio.

## Verifica

`./scripts/check` verifica la coerenza delle versioni, i comandi degli agenti su dati locali e le traduzioni. Esegue anche fmt, Clippy, test Rust, prove con BlueZ e lettori MPRIS simulati su bus privati, controlli delle risorse della demo, avvio senza radio e test Qt Quick in inglese e italiano. Per una verifica manuale su AirPods Pro 2

1. Avvia il modulo con Bluetooth spento, poi riaccendilo e collega le cuffie da Plasma.
2. Confronta le tre percentuali con una lettura recente. Controlla che l'indicatore della custodia non mostri zero quando il dato manca.
3. Cambia modalità dal pannello e dallo stelo. Verifica la risposta con uno e due auricolari e il comportamento se la modalità «Spento» è vietata.
4. Verifica volume e pausa prima con le cuffie e poi con gli altoparlanti come uscita predefinita. Non devono cambiare il codec o il profilo degli altri dispositivi.
5. Disconnetti, riconnetti e prova dopo sospensione e ripresa. Controlla che i dati precedenti spariscano e che ci sia un solo processo.
6. Confronta gli estremi del cursore adattivo e le tre durate della pressione lunga. Prova la pausa da app native e Flatpak, poi con un'altra uscita in uso.
7. Esci e rientra rapidamente in Plasma. Controlla che il servizio e l'icona tornino disponibili dopo la connessione.

La [checklist hardware completa](.scratch/plasma/issues/01-airpods-pro-2.md) include anche le prove delle scorciatoie, del ripristino e della prossimità. La [revisione dell’integrazione](.scratch/integration/review.md) riporta i problemi emersi e le correzioni.

## Rimozione

Disattiva la prossimità per ogni coppia e attendi la conferma di rimozione da KWallet. Rimuovi il widget da Plasma. Se hai installato nel tuo profilo, esegui questi comandi dalla cartella dei sorgenti o dell’archivio estratto.

```sh
systemctl --user disable --now plasmapods.service &&
./scripts/uninstall &&
systemctl --user daemon-reload
```

Lo script conserva preferenze e cronologia della batteria. Per cancellarle rimuovi anche `${XDG_CONFIG_HOME:-$HOME/.config}/plasmapods` e `${XDG_STATE_HOME:-$HOME/.local/state}/plasmapods/history`. Per i [pacchetti di sistema](docs/packaging.md) usa il gestore pacchetti della distribuzione.

## Architettura e licenza

Il modulo Rust pubblica sul bus utente il nome e l'interfaccia `io.github.Lucenx9.PlasmaPods`, percorso `/PlasmaPods`. `Wait(s)` accetta lo stato JSON precedente, o una stringa vuota per la lettura iniziale. Risponde al primo cambiamento o dopo 18 secondi. `Set(ss)` accetta una chiave e un valore numerico decimale, tranne `profileRule` (numero da 1 a 4 seguito da due punti e dall’eventuale ID applicazione), `rename` (un nome) e `select` o `forget` (un ID di `pairs` valido fino al riavvio del servizio). Passa `current` prima di chiave e valore a `SetFor(sss)` per rifiutare i comandi se nel frattempo è cambiata la coppia. `SerialNumbers()` restituisce un array JSON con i seriali di dispositivo, sinistro e destro o valori nulli. La chiave `language` accetta `0` per il sistema, `1` per l'inglese e `2` per l'italiano. Il plasmoide non invoca comandi di shell.

La [revisione iniziale](docs/review.md) riporta i problemi individuati e le correzioni. La decisione grafica è descritta in [ADR 0001](docs/adr/0001-plasma.md). I riferimenti al protocollo LibrePods sono in [NOTICE](NOTICE). Licenza [AGPL-3.0-only](LICENSE).

[Logo di PlasmaPods](docs/branding/logo.svg) · [Anteprima social](docs/branding/social-preview.png)

AirPods è un marchio di Apple Inc. PlasmaPods è un progetto indipendente da Apple e KDE.
