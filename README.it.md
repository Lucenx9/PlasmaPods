# ![PlasmaPods](docs/branding/banner.svg)

[English](README.md) · **Italiano** · [Installazione](#installazione-locale) · [Demo](#prova-senza-installare) · [Guida](docs/guide.it.md) · [Compatibilità](docs/compatibility.md)

[![Scarica PlasmaPods 0.1.0-beta.1](docs/branding/download-it.svg)](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.1)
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

**Senza compilare** · Controlla i [requisiti](#requisiti) e scarica [plasmapods-linux-x86_64.tar.gz](https://github.com/Lucenx9/PlasmaPods/releases/download/v0.1.0-beta.1/plasmapods-linux-x86_64.tar.gz) e [SHA256SUMS](https://github.com/Lucenx9/PlasmaPods/releases/download/v0.1.0-beta.1/SHA256SUMS) in una cartella vuota. [Verifica la provenienza](CONTRIBUTING.md#verify-a-download), poi controlla la somma SHA-256 e installa la beta da quella cartella come utente normale.

```sh
sha256sum --check --ignore-missing SHA256SUMS &&
tar -xzf plasmapods-linux-x86_64.tar.gz &&
cd plasmapods &&
./scripts/install --prebuilt &&
systemctl --user daemon-reload &&
systemctl --user reenable plasmapods.service &&
systemctl --user restart plasmapods.service
```

**Pacchetti di sistema** · In alternativa, usa il [pacchetto Debian 13 (`.deb`) o Fedora (`.rpm`)](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.1). [Verifica il pacchetto](CONTRIBUTING.md#verify-a-download) prima di installarlo. Su Arch il `PKGBUILD` segue il ramo di sviluppo. Consulta la [guida ai pacchetti](docs/packaging.md#system-installation) per scegliere la beta e avviare il servizio.

**Solo plasmoide** · Usa [PlasmaPods-0.1.0-beta.1.plasmoid](https://github.com/Lucenx9/PlasmaPods/releases/download/v0.1.0-beta.1/PlasmaPods-0.1.0-beta.1.plasmoid) solo se hai già il servizio Rust di PlasmaPods 0.1.0-beta.1 e ti manca il widget. [Verifica la somma SHA-256 nella sezione «Widget only» della release](https://github.com/Lucenx9/PlasmaPods/releases/tag/v0.1.0-beta.1), poi esegui `kpackagetool6 -t Plasma/Applet -i PlasmaPods-0.1.0-beta.1.plasmoid` dalla cartella del download.

Associa le AirPods in Plasma e chiudi LibrePods o altre app che usano il canale di controllo. Aggiungi **PlasmaPods** dal vassoio di sistema oppure da **Aggiungi oggetti**. Per aggiornare usa lo stesso metodo. Se vedi ancora la versione precedente, esci e rientra in Plasma.

## Requisiti

Servono Plasma 6.3 o successivo, Kirigami, Qt Quick Controls, Qt SVG, il modulo QML D-Bus di Plasma, BlueZ e una sessione utente systemd.

Il volume richiede PipeWire Pulse e `pactl` con supporto JSON. Le notifiche usano `notify-send`.

<details>
<summary>Compilazione dai sorgenti e dipendenze per la demo</summary>

Per compilare usa Git, Rust con Cargo, compilatore e linker C, pkg-config e i file di sviluppo di libdbus. La demo richiede anche `plasmawindowed`.

Dalla cartella dei sorgenti, come utente normale, esegui i comandi di installazione locale a partire da `./scripts/install`, senza `--prebuilt`.

Debian 13 con KDE e Rust

```sh
sudo apt install git build-essential pkg-config libdbus-1-dev bluez pulseaudio-utils libnotify-bin \
  dbus-daemon python3 python3-dbus python3-gi qt6-declarative-dev-tools qml6-module-qttest
```

</details>

## Prova senza installare

Installa le [dipendenze per la compilazione e la demo](#requisiti), poi esegui questi comandi in una sessione Plasma.

```sh
git clone --branch v0.1.0-beta.1 --depth 1 https://github.com/Lucenx9/PlasmaPods.git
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
