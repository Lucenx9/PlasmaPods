# ![PlasmaPods](docs/branding/banner.svg)

[English](README.md) · **Italiano** · [Demo](#prova-senza-installare) · [Installazione](#installazione-locale) · [Guida](docs/guide.it.md) · [Compatibilità](docs/compatibility.md)

[![Verifiche automatiche](https://github.com/Lucenx9/PlasmaPods/actions/workflows/check.yml/badge.svg)](https://github.com/Lucenx9/PlasmaPods/actions/workflows/check.yml)
[![KDE Plasma 6.3+](docs/branding/plasma.svg)](#requisiti)
[![AGPL-3.0-only](docs/branding/license.svg)](LICENSE)

Controlla la carica di auricolari e custodia, cambia modalità di ascolto e regola il volume dal **pannello di KDE Plasma 6**. Un servizio Rust collega il plasmoide QML alle AirPods.

**Sperimentale.** Le AirPods Pro 2 sono il modello di riferimento. Le immagini mostrano dispositivi simulati. Nessun modello ha ancora superato tutte le prove su hardware reale.

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/anelli.png">
    <img width="340" src="docs/images/demo-it.gif" alt="Demo AirPods Pro 2 con passaggio tra Adattiva, Riduzione e Trasparenza e regolazione del volume">
  </picture>
  <img width="330" src="docs/images/impostazioni.png" alt="Impostazioni AirPods con livelli di carica, profili di ascolto e comandi del dispositivo">
</p>

## Prova senza installare

Installa i [requisiti](#requisiti), poi esegui questi comandi in una sessione Plasma.

```sh
git clone https://github.com/Lucenx9/PlasmaPods.git
cd PlasmaPods
./scripts/demo
```

Passa da **Riduzione** ad **Adattiva** per vedere il cursore del rumore. La demo usa un bus privato e preferenze temporanee. Bluetooth e volume restano invariati. [Prova altri modelli](docs/guide.it.md#demo).

## Requisiti

Servono Plasma 6.3 o successivo, Kirigami, Qt Quick Controls, Qt SVG, il modulo QML D-Bus di Plasma, BlueZ e una sessione utente systemd.

Per compilare usa Git, Rust con Cargo, compilatore e linker C, pkg-config e i file di sviluppo di libdbus. La demo richiede anche `plasmawindowed`.

Il volume richiede PipeWire Pulse e `pactl` con supporto JSON. Le notifiche usano `notify-send`.

<details>
<summary>Dipendenze per Debian 13 con KDE e Rust</summary>

```sh
sudo apt install git build-essential pkg-config libdbus-1-dev bluez pulseaudio-utils libnotify-bin \
  dbus-daemon python3 python3-dbus python3-gi qt6-declarative-dev-tools qml6-module-qttest
```

</details>

## Installazione locale

Usa un solo metodo. Per [archivi precompilati](docs/guide.it.md#installazione) o [pacchetti di sistema](docs/packaging.md) segui le guide dedicate.

**Dai sorgenti** · Associa le AirPods nelle impostazioni Bluetooth di Plasma. Chiudi LibrePods e le altre app che usano il canale di controllo. Nella cartella dei sorgenti, esegui questi comandi come utente normale.

```sh
./scripts/install &&
systemctl --user daemon-reload &&
systemctl --user reenable plasmapods.service &&
systemctl --user restart plasmapods.service
```

Aggiungi **PlasmaPods** dal vassoio di sistema oppure da **Aggiungi oggetti**. Ripeti i comandi dai nuovi sorgenti per aggiornare. Se vedi ancora la versione precedente, esci e rientra in Plasma.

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
