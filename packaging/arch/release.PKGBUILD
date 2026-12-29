# shellcheck shell=bash
# shellcheck disable=SC2034,SC2154
# scripts/native-packages stages the same tested binaries and widget as DEB and RPM.
pkgname=plasmapods
pkgver=0
pkgrel=1
pkgdesc='AirPods controls for KDE Plasma 6'
arch=('x86_64' 'aarch64')
url='https://github.com/Lucenx9/PlasmaPods'
license=('AGPL-3.0-only')
depends=('plasma-workspace>=6.3' 'kirigami' 'qt6-declarative' 'qt6-svg' 'bluez' 'dbus' 'systemd' 'gcc-libs' 'glibc>=2.39')
optdepends=('libpulse: volume controls' 'libnotify: connection alerts')
conflicts=('plasmapods-git')
if [[ $pkgname == plasmapods-service ]]; then
    conflicts+=('plasmapods')
else
    conflicts+=('plasmapods-service')
fi
options=('!strip' '!debug')

package() {
    cp -R "$startdir/usr" "$pkgdir/"
}
