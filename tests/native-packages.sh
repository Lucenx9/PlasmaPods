#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME="$tmp/home"
mkdir "$HOME"
id=io.github.Lucenx9.PlasmaPods
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
filename_version=${version/-/.}
arch_version=${version/-/}
version=${version/-/\~}

check_payload() {
    local root=$1
    test -x "$root/usr/bin/plasmapods"
    test -x "$root/usr/bin/plasmapods-cli"
    test ! -e "$root/usr/bin/plasmapods-update"
    test ! -e "$root/usr/lib/systemd/user/plasmapods-update.timer"
    grep -qx 'ExecStart=/usr/bin/plasmapods' "$root/usr/lib/systemd/user/plasmapods.service"
    cmp "packaging/$id.desktop" "$root/usr/share/kglobalaccel/$id.desktop"
    diff -r plasmoid "$root/usr/share/plasma/plasmoids/$id"
    cmp LICENSE "$root/usr/share/licenses/plasmapods/LICENSE"
    cmp NOTICE "$root/usr/share/licenses/plasmapods/NOTICE"
    test ! -e "$root/home"
    test ! -e "$root/usr/lib/systemd/user/plasmapods-update.service"
}

deb="target/plasmapods_${filename_version}-1_amd64.deb"
test "$(dpkg-deb -f "$deb" Package)" = plasmapods
test "$(dpkg-deb -f "$deb" Version)" = "$version-1"
test "$(dpkg-deb -f "$deb" Architecture)" = amd64
dpkg-deb -f "$deb" Depends | grep -q 'plasma-workspace'
dpkg-deb -x "$deb" "$tmp/deb"
check_payload "$tmp/deb"
sources="$tmp/deb/etc/apt/sources.list.d/plasmapods.sources"
sed '/^Signed-By:$/q' "$sources" | cmp packaging/plasmapods.sources -
sed -n '/^ /{s/^ //;s/^\.$//;p;}' "$sources" | cmp packaging/repository.asc -
cmp packaging/plasmapods.pref "$tmp/deb/etc/apt/preferences.d/plasmapods.pref"

rpm_file="target/plasmapods-$filename_version-1.x86_64.rpm"
test "$(rpm --dbpath "$tmp/rpmdb" -qp --qf '%{NAME} %{VERSION} %{ARCH}' "$rpm_file")" = "plasmapods $version x86_64"
rpm --dbpath "$tmp/rpmdb" -qp --requires "$rpm_file" | grep 'plasma-workspace' >/dev/null
mkdir "$tmp/rpm"
rpm2cpio "$rpm_file" | (cd "$tmp/rpm" && cpio -idm --quiet --no-absolute-filenames)
check_payload "$tmp/rpm"
cmp packaging/repository.asc "$tmp/rpm/etc/pki/rpm-gpg/RPM-GPG-KEY-plasmapods"
cmp packaging/plasmapods.repo "$tmp/rpm/etc/yum.repos.d/plasmapods.repo"
(cd target && tar -xOzf plasmapods-linux-x86_64.tar.gz plasmapods/target/native.sha256 | sha256sum --check)

mkdir "$tmp/pacman"
bsdtar -xf "target/plasmapods-$arch_version-1-x86_64.pkg.tar.zst" -C "$tmp/pacman"
check_payload "$tmp/pacman"
grep -Fx "pkgver = $arch_version-1" "$tmp/pacman/.PKGINFO"
grep -Fx 'arch = x86_64' "$tmp/pacman/.PKGINFO"
for binary in plasmapods plasmapods-cli; do
    cmp "target/release/$binary" "$tmp/pacman/usr/bin/$binary"
done
test "$(vercmp 0.1.0beta.4 0.1.0beta.10)" -lt 0
test "$(vercmp 0.1.0beta.10 0.1.0)" -lt 0

# Exercise the makepkg packaging step against the local checkout without network or fakeroot.
(
    # The temporary HOME has no runner configuration. Trust only this checkout
    # for pkgver when the container and the host use different user IDs.
    export GIT_CONFIG_GLOBAL="$tmp/gitconfig"
    git config --file "$GIT_CONFIG_GLOBAL" --add safe.directory "$(pwd -P)"
    srcdir=$tmp
    pkgdir=$tmp/arch
    ln -s "$PWD" "$srcdir/PlasmaPods"
    # shellcheck source=packaging/arch/PKGBUILD
    source packaging/arch/PKGBUILD
    [[ $(pkgver) == "${version/\~/}"'.r'* ]]
    package
)
check_payload "$tmp/arch"
test ! -e "$tmp/arch/etc"
