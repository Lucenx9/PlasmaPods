# ![PlasmaPods](docs/branding/banner.svg)

[English](README.md) · **Italiano** · [Installazione](#installazione-locale) · [Demo](#prova-senza-installare) · [Guida](docs/guide.it.md) · [Compatibilità](docs/compatibility.md)

[![Scarica PlasmaPods per Linux](docs/branding/download-it.svg)](https://github.com/Lucenx9/PlasmaPods/releases)
[![Verifiche automatiche](https://github.com/Lucenx9/PlasmaPods/actions/workflows/check.yml/badge.svg)](https://github.com/Lucenx9/PlasmaPods/actions/workflows/check.yml)
[![KDE Plasma 6.3+](docs/branding/plasma.svg)](#requisiti)
[![AGPL-3.0-only](docs/branding/license.svg)](LICENSE)

Controlla la carica di auricolari e custodia, cambia modalità di ascolto e regola il volume dal **pannello di KDE Plasma 6**. I pacchetti completi per Linux x86-64 includono il plasmoide e il servizio Rust.

**Beta pubblica.** Le AirPods Pro 2 sono il modello di riferimento. Le immagini mostrano dispositivi simulati. Nessun modello ha ancora superato tutte le prove su hardware reale.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/anelli.png">
    <img width="340" src="docs/images/demo-it.gif" alt="Demo AirPods Pro 2 con passaggio tra Adattiva, Riduzione e Trasparenza e regolazione del volume">
  </picture>
  <img width="330" src="docs/images/impostazioni.png" alt="Impostazioni AirPods con livelli di carica, profili di ascolto e comandi del dispositivo">
</p>

## Installazione locale

**Consigliata per Linux x86-64** · Installa insieme widget e servizio Rust nella tua home. Il controllo giornaliero degli aggiornamenti è attivo di default. Se hai già installato un pacchetto di sistema, continua a usare [quel metodo](docs/packaging.md#system-installation).

Verifica i [requisiti](#requisiti). Servono `curl` e Python 3. Esegui il comando come utente normale, senza `sudo`. Non serve un account GitHub.

```sh
curl -fsSL https://raw.githubusercontent.com/Lucenx9/PlasmaPods/main/scripts/get | bash
```

Lo [script](scripts/get) scarica l’archivio e confronta la sua impronta SHA-256 con [quella approvata su main](https://github.com/Lucenx9/PlasmaPods/blob/main/packaging/releases.sha256) prima di estrarlo. Se usi la beta 2, esegui il comando una volta per passare agli aggiornamenti senza login. Dalla beta 3 in poi lo stesso comando controlla se ci sono aggiornamenti.

<details>
<summary>Installazione manuale o senza aggiornamenti automatici</summary>

Scarica `plasmapods-linux-x86_64.tar.gz` dalla [release](https://github.com/Lucenx9/PlasmaPods/releases) indicata nella [prima riga delle impronte approvate](https://github.com/Lucenx9/PlasmaPods/blob/main/packaging/releases.sha256). In una cartella vuota con il solo archivio, esegui `sha256sum plasmapods-linux-x86_64.tar.gz`. Prosegui solo se il risultato coincide con l’impronta pubblicata per quella versione.

```sh
tar -xzf plasmapods-linux-x86_64.tar.gz &&
cd plasmapods &&
./scripts/install --prebuilt
```

Per installare senza aggiornamenti automatici, aggiungi `--no-auto-update` all’ultimo comando.

</details>

[Controlla subito, disattiva o riattiva gli aggiornamenti](docs/guide.it.md#aggiornamenti).

Associa le AirPods in Plasma e chiudi LibrePods o altre app che usano il canale di controllo. Aggiungi **PlasmaPods** una sola volta dal vassoio di sistema oppure da **Aggiungi oggetti**.

**Debian 13, Fedora e Arch** · I [pacchetti di sistema](docs/packaging.md#system-installation) includono anche il widget. Aggiornali con il gestore pacchetti. I file scaricati da GitHub non configurano un repository.

## Requisiti

Servono Plasma 6.3 o successivo, Kirigami, Qt Quick Controls, Qt SVG, il modulo QML D-Bus di Plasma, BlueZ e una sessione utente systemd.

Il volume richiede PipeWire Pulse e `pactl` con supporto JSON. Le notifiche usano `notify-send`.

<details>
<summary>Compilazione dai sorgenti e dipendenze per la demo</summary>

Per compilare usa Git, Rust con Cargo, compilatore e linker C, pkg-config e i file di sviluppo di libdbus. La demo richiede anche `plasmawindowed`.

Dai sorgenti esegui `./scripts/install` come utente normale e segui le istruzioni stampate per avviare il servizio. Per aggiornare, ripeti la compilazione dai nuovi sorgenti.

Debian 13 con KDE e Rust

```sh
sudo apt install git build-essential pkg-config libdbus-1-dev bluez pulseaudio-utils libnotify-bin \
  dbus-daemon python3 python3-dbus python3-gi qt6-declarative-dev-tools qml6-module-qttest
```

</details>

## Prova senza installare

Installa le [dipendenze per la compilazione e la demo](#requisiti), poi esegui questi comandi in una sessione Plasma.

```sh
git clone --depth 1 https://github.com/Lucenx9/PlasmaPods.git
cd PlasmaPods
./scripts/demo
```

Passa da **Riduzione** ad **Adattiva** per vedere il cursore del rumore. La demo usa un bus privato e preferenze temporanee. Bluetooth e volume restano invariati. [Prova altri modelli](docs/guide.it.md#demo).

## Uso di PlasmaPods

- [Configura i profili di ascolto e la riproduzione](docs/guide.it.md#profili-di-ascolto)
- [Gestisci avvisi e cronologia della batteria](docs/guide.it.md#batteria)
- [Attiva la prossimità e il popup della custodia](docs/guide.it.md#prossimità-e-connessione)
- [Esegui la diagnostica](docs/guide.it.md#cli) o [segnala una prova su hardware reale](https://github.com/Lucenx9/PlasmaPods/issues/new?template=hardware.yml)

## Rimozione

Disattiva la prossimità per ogni coppia e attendi la conferma di KWallet. Rimuovi il widget da Plasma. Per la versione locale, esegui questi comandi dai sorgenti o dall’archivio estratto.

```sh
systemctl --user disable --now plasmapods.service &&
./scripts/uninstall &&
systemctl --user daemon-reload
```

Lo script conserva [preferenze e cronologia](docs/guide.it.md#dati-salvati). Per i pacchetti di sistema usa il [gestore pacchetti](docs/packaging.md#system-installation).

---

[Contribuisci](CONTRIBUTING.md) · [Segnala un problema di sicurezza in privato](SECURITY.md) · [Crediti del protocollo](NOTICE) · [Licenza](LICENSE)

AirPods è un marchio di Apple Inc. PlasmaPods è un progetto indipendente da Apple e KDE.
