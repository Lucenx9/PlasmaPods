FROM rust:1.94.0-trixie

RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
        build-essential pkg-config libdbus-1-dev dbus-daemon systemd python3 git \
        plasma-workspace kglobalacceld xvfb xauth makepkg pacman-package-manager libarchive-tools zstd \
        dpkg-dev gpg gpg-agent gpgv rpm rpm2cpio cpio binutils bluez pulseaudio-utils libnotify-bin \
    && rm -rf /var/lib/apt/lists/* \
    && pacman -Dk
