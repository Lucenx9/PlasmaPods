# PlasmaPods

[English](README.md) · Italiano

Controlli per AirPods nel pannello di KDE Plasma 6. Prima versione sperimentale in Rust e QML. Il plasmoide e D-Bus sono stati provati con un dispositivo simulato. La compatibilità radio resta da verificare. Le AirPods Pro 2 sono il modello di riferimento.

![Pannello con anelli di carica in modalità demo](docs/images/anelli.png)
![Impostazioni in modalità demo](docs/images/impostazioni.png)

## Prova senza installare

Apri il progetto in T3 Code e scegli **Demo isolata** oppure esegui `./scripts/demo` da una sessione grafica KDE. Per Breeze scuro usa `PLASMAPODS_DARK=1 ./scripts/demo`. Il comando avvia il binario Rust e il plasmoide reale con dati simulati su un bus D-Bus temporaneo. Alla chiusura della finestra termina la demo. Non comunica con le cuffie né modifica il volume del computer.

La demo predefinita usa le AirPods Pro 2. Esegui `./scripts/demo A3048 A2096` per passare tra due coppie simulate. Prova `./scripts/demo A3053` per le AirPods 4 oppure `./scripts/demo A2096` per le AirPods Max. I [profili dei modelli](docs/compatibility.md) sono sperimentali e verificati in simulazione. Senza un modello riconosciuto restano disponibili le letture ricevute e i comandi audio del computer. Usa `./scripts/diagnostics` per un resoconto locale privo di nome Bluetooth, indirizzo e numeri di serie.

## Lingua

Nelle impostazioni del widget scegli **Sistema**, **English** o **Italiano**. Con **Sistema**, PlasmaPods segue la lingua di Plasma e usa l'inglese per le lingue non supportate. Il selettore è disponibile anche quando le cuffie sono scollegate e il servizio è attivo. La modifica si applica subito. In modalità demo la scelta vale solo fino alla chiusura della finestra.

## Requisiti

La configurazione di sviluppo usa Debian 13, Plasma 6.3, Qt 6.8 e Rust 1.94. Servono Cargo, un linker C, pkg-config e i file di sviluppo di libdbus. A runtime occorrono Plasma 6.3 o successivo con Kirigami, Qt Quick Controls e il modulo QML workspace DBus, BlueZ, systemd utente e D-Bus di sessione. Per il volume occorrono PipeWire Pulse e `pactl` con supporto JSON. Gli avvisi usano `notify-send`.

Su Debian, partendo da un desktop KDE con Rust disponibile, i pacchetti aggiuntivi per sviluppo e verifica includono

```sh
sudo apt install build-essential pkg-config libdbus-1-dev bluez pulseaudio-utils libnotify-bin \
  dbus-daemon python3 python3-dbus python3-gi qt6-declarative-dev-tools qml6-module-qttest
```

## Installazione locale

Per preparare un archivio esegui `./scripts/package`. Il workflow GitHub Actions lo genera dopo le verifiche su Debian 13 x86-64. Estrai l’archivio di una build attendibile e usa `./scripts/install --prebuilt` al posto di `./scripts/install` per installare senza Rust. Il pacchetto contiene anche i sorgenti. Restano necessari i componenti KDE e audio indicati sopra.

Associa le cuffie nelle impostazioni Bluetooth di Plasma. Chiudi gli altri programmi che gestiscono il canale di controllo delle AirPods, incluso LibrePods. L'installazione aggiorna solo i file di PlasmaPods nel profilo utente.

```sh
./scripts/install
systemctl --user daemon-reload
systemctl --user reenable plasmapods.service
systemctl --user restart plasmapods.service
```

Cerca **PlasmaPods** nella configurazione del vassoio di sistema o in **Aggiungi oggetti**. Scegli una sola posizione. L'icona Coppia occupa 22 pixel logici se c'è spazio. Per aggiornare ripeti i quattro comandi. Il passaggio `reenable` sostituisce anche il vecchio collegamento a `default.target` con quello a `graphical-session.target` per riavviare il servizio a ogni accesso grafico. Dopo modifiche QML può essere necessario rientrare nella sessione.

Per esaminare gli eventi usa `journalctl --user -u plasmapods.service -b`. Il modulo Rust lascia la radio e i profili audio sotto il controllo di Plasma, BlueZ e WirePlumber.

## Comportamento e limiti

- Il modulo cerca dispositivi già associati che espongono l'UUID AACP sull'adattatore predefinito. Gestisce una coppia alla volta e privilegia una connessione attiva. Ascolta gli eventi di BlueZ su una sessione persistente. Se ci sono più coppie, scegli quella da controllare dal menu del nome. Un punto indica le coppie connesse. La selezione di una coppia scollegata richiede la connessione Bluetooth. PlasmaPods lascia connessa la coppia precedente e non modifica direttamente l’uscita audio predefinita. Dopo un errore di comunicazione riprova dopo cinque secondi. Limita gli avvisi di riconnessione per la stessa coppia a uno ogni 30 secondi.
- Se un aggiornamento della batteria riguarda un solo componente, per gli altri resta visibile l'ultima lettura della sessione. Una segnalazione esplicita di dato assente cancella il valore e la disconnessione azzera tutte le letture.
- La modalità di ascolto cambia sullo schermo quando le cuffie la riportano. Anche una variazione dallo stelo conclude l'attesa. Il cursore adattivo indica il rumore lasciato passare, mentre le cuffie ricevono l'intensità della riduzione. Per le altre impostazioni la dicitura «inviato» distingue un valore richiesto da una lettura delle cuffie. Il firmware può ignorare la richiesta. Un trattino indica un dato sconosciuto. Premi una voce con il trattino per scegliere se attivarla o disattivarla.
- La pressione lunga regola la durata. Il cambio di microfono può interrompere il collegamento con un altro dispositivo. Volume personalizzato e rilevamento conversazione inviano le impostazioni alle cuffie. Per abbassare anche l’audio del computer, scegli un limite in **Volume durante le conversazioni**. Il valore iniziale è **Invariato**. Nella seconda fase il volume scende al 60% del limite. Torna gradualmente al livello iniziale a fine conversazione o dopo 60 secondi senza aggiornamenti. PlasmaPods esclude le uscite amplificate o sbilanciate e interrompe la regolazione se cambi uscita o volume. La perdita dell’uscita o un arresto improvviso del servizio possono impedire il ripristino.
- Volume e silenziamento agiscono solo sull'uscita Bluetooth identificata dall'indirizzo delle cuffie. La pausa automatica è disattivata inizialmente. Se abilitata, alla rimozione di un auricolare chiede la pausa ai lettori MPRIS in riproduzione che hanno flussi attivi solo sulle AirPods. Per i lettori multiprocesso, PlasmaPods confronta anche la voce desktop MPRIS con l'identificativo dell'app nel portale o il nome dell'eseguibile. Se i metadati mancano o sono ambigui la pausa può non funzionare, in particolare con Flatpak, Snap, Chromium ed Electron. Con la pausa attiva, **Riprendi quando le indossi di nuovo** può riavviare entro 30 secondi un singolo lettore messo in pausa da PlasmaPods. Servono lo stesso numero di auricolari indossati, lo stesso lettore in pausa e lo stesso flusso sulla stessa uscita, senza altri flussi attivi. Alcuni lettori eliminano il flusso in pausa e impediscono la ripresa.
- Su AirPods 4 ANC, 5, Pro 2 e Pro 3 puoi attivare due o tre pressioni per passare al brano successivo o precedente. La scelta vale per la connessione corrente. Usala solo se il Bluetooth non cambia già traccia. PlasmaPods inoltra i comandi quando identifica un solo lettore MPRIS attivo sulle AirPods.
- Le impostazioni mostrano il firmware se disponibile. Per rinominare le cuffie usa un nome da 1 a 255 byte UTF-8. Il nome cambia alla conferma delle cuffie. I seriali compaiono su richiesta e scompaiono uscendo dalle impostazioni. Altri processi sul bus di sessione possono richiederli esplicitamente. Lo stato ordinario e la diagnostica li escludono.
- Fai clic destro sull’icona nel pannello per le modalità di ascolto supportate e il rilevamento conversazione. Nelle preferenze puoi sostituire l’icona con la percentuale più bassa tra gli auricolari disponibili oppure con la carica delle Max. La custodia è esclusa. In assenza di letture ricompare l’icona.
- Lingua e percentuale nel pannello sono comuni a tutte le coppie. Pausa, ripresa, volume durante le conversazioni e avvisi sono salvati per indirizzo Bluetooth in `$XDG_CONFIG_HOME/plasmapods/preferences.json` (di norma sotto `~/.config`). Le impostazioni precedenti diventano i valori predefiniti. Tieni privato questo file. Niente raccolta di chiavi di prossimità, passaggio automatico tra dispositivi o rilevamento della custodia via BLE.

## Verifica

`./scripts/check` esegue fmt, Clippy, test del protocollo, della sessione e dell'uscita audio, prove con BlueZ e lettori MPRIS simulati su bus privati, avvio senza radio e test Qt Quick in inglese e italiano. Per una verifica manuale su AirPods Pro 2

1. Avvia il modulo con Bluetooth spento, poi riaccendilo e collega le cuffie da Plasma.
2. Confronta le tre percentuali con una lettura recente. Controlla che l'indicatore della custodia non mostri zero quando il dato manca.
3. Cambia modalità dal pannello e dallo stelo. Verifica la risposta con uno e due auricolari e il comportamento se la modalità Off è vietata.
4. Verifica volume e pausa prima con le cuffie e poi con gli altoparlanti come uscita predefinita. Non devono cambiare il codec o il profilo degli altri dispositivi.
5. Disconnetti, riconnetti e prova dopo sospensione e ripresa. Controlla che i dati precedenti spariscano e che ci sia un solo processo.
6. Confronta gli estremi del cursore adattivo e le tre durate della pressione lunga. Prova la pausa da app native e Flatpak, poi con un'altra uscita in uso.
7. Esci e rientra rapidamente in Plasma. Controlla che il servizio e l'icona tornino disponibili dopo la connessione.

## Rimozione

Rimuovi l'oggetto dal pannello e interrompi il modulo con `systemctl --user disable --now plasmapods.service`. I file installati sono `~/.local/bin/plasmapods`, `${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user/plasmapods.service` e la directory `${XDG_DATA_HOME:-$HOME/.local/share}/plasma/plasmoids/io.github.Lucenx9.PlasmaPods`. Dopo averli rimossi esegui `systemctl --user daemon-reload`.

## Architettura e licenza

Il modulo Rust pubblica sul bus utente il nome e l'interfaccia `io.github.Lucenx9.PlasmaPods`, percorso `/PlasmaPods`. `Wait(s)` accetta lo stato JSON precedente, o una stringa vuota per la lettura iniziale. Risponde al primo cambiamento o dopo 18 secondi. `Set(ss)` accetta una chiave e un valore numerico decimale, tranne `rename` (un nome) e `select` (un ID di `pairs` valido fino al riavvio del servizio). Passa `current` prima di chiave e valore a `SetFor(sss)` per rifiutare i comandi se nel frattempo è cambiata la coppia. `SerialNumbers()` restituisce un array JSON con i seriali di dispositivo, sinistro e destro o valori nulli. La chiave `language` accetta `0` per il sistema, `1` per l'inglese e `2` per l'italiano. Il plasmoide non invoca comandi di shell.

La [revisione iniziale](docs/review.md) riporta i problemi individuati e le correzioni. La decisione grafica è descritta in [ADR 0001](docs/adr/0001-plasma.md). I riferimenti al protocollo LibrePods sono in [NOTICE](NOTICE). Licenza [AGPL-3.0-only](LICENSE).
