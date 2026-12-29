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

# Both recipes must let makepkg build on either supported host.
for recipe in packaging/arch/{PKGBUILD,release.PKGBUILD}; do
    (
        # shellcheck disable=SC1090
        source "$recipe"
        for cpu in x86_64 aarch64; do
            printf '%s\n' "${arch[@]}" | grep -Fx "$cpu"
        done
    )
done

machine=$(uname -m)
deb_arch=$(dpkg --print-architecture)
base=https://plasmapods.github.io/packages
elf=X86-64
if [[ $machine == aarch64 ]]; then
    base+=/aarch64
    elf=AArch64
fi

check_payload() {
    local root=$1 binary
    for binary in "$root"/usr/bin/plasmapods{,-cli}; do
        test -x "$binary"
        LC_ALL=C readelf -h "$binary" | grep "Machine:.*$elf$" >/dev/null
    done
    test ! -e "$root/usr/bin/plasmapods-update"
    test ! -e "$root/usr/lib/systemd/user/plasmapods-update.timer"
    grep -qx 'ExecStart=/usr/bin/plasmapods' "$root/usr/lib/systemd/user/plasmapods.service"
    cmp "packaging/$id.desktop" "$root/usr/share/kglobalaccel/$id.desktop"
    if [[ $2 == plasmapods-service ]]; then
        test ! -e "$root/usr/share/plasma"
    else
        diff -r plasmoid "$root/usr/share/plasma/plasmoids/$id"
    fi
    cmp LICENSE "$root/usr/share/licenses/plasmapods/LICENSE"
    cmp NOTICE "$root/usr/share/licenses/plasmapods/NOTICE"
    test ! -e "$root/home"
    test ! -e "$root/usr/lib/systemd/user/plasmapods-update.service"
}

for name in plasmapods plasmapods-service; do
    dir="$tmp/$name"
    mkdir "$dir"
    deb="target/${name}_${filename_version}-1_${deb_arch}.deb"
    test "$(dpkg-deb -f "$deb" Package)" = "$name"
    test "$(dpkg-deb -f "$deb" Version)" = "$version-1"
    test "$(dpkg-deb -f "$deb" Architecture)" = "$deb_arch"
    dpkg-deb -f "$deb" Depends | grep -q 'plasma-workspace'
    dpkg-deb -x "$deb" "$dir/deb"
    check_payload "$dir/deb" "$name"
    sources="$dir/deb/etc/apt/sources.list.d/plasmapods.sources"
    sed -e "s|^URIs: .*|URIs: $base/apt/|" -e "s/^Architectures:.*/Architectures: $deb_arch/" \
        packaging/plasmapods.sources | cmp - <(sed '/^ /d' "$sources")
    sed -n '/^ /{s/^ //;s/^\.$//;p;}' "$sources" | cmp packaging/repository.asc -
    cmp packaging/plasmapods.pref "$dir/deb/etc/apt/preferences.d/plasmapods.pref"

    rpm_file="target/$name-$filename_version-1.$machine.rpm"
    test "$(rpm --dbpath "$dir/rpmdb" -qp --qf '%{NAME} %{VERSION} %{ARCH}' "$rpm_file")" = "$name $version $machine"
    rpm --dbpath "$dir/rpmdb" -qp --requires "$rpm_file" | grep 'plasma-workspace' >/dev/null
    mkdir "$dir/rpm"
    rpm2cpio "$rpm_file" | (cd "$dir/rpm" && cpio -idm --quiet --no-absolute-filenames)
    check_payload "$dir/rpm" "$name"
    cmp packaging/repository.asc "$dir/rpm/etc/pki/rpm-gpg/RPM-GPG-KEY-plasmapods"
    repo="$dir/rpm/etc/yum.repos.d/plasmapods.repo"
    sed "s|^baseurl=.*|baseurl=$base/rpm/|" packaging/plasmapods.repo | cmp - "$repo"

    mkdir "$dir/pacman"
    bsdtar -xf "target/$name-$arch_version-1-$machine.pkg.tar.zst" -C "$dir/pacman"
    check_payload "$dir/pacman" "$name"
    grep -Fx "pkgname = $name" "$dir/pacman/.PKGINFO"
    grep -Fx "pkgver = $arch_version-1" "$dir/pacman/.PKGINFO"
    grep -Fx "arch = $machine" "$dir/pacman/.PKGINFO"
    for binary in plasmapods plasmapods-cli; do
        cmp "target/release/$binary" "$dir/pacman/usr/bin/$binary"
    done
done
(cd target && tar -xOzf "plasmapods-linux-$machine.tar.gz" plasmapods/target/native.sha256 | sha256sum --check)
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
check_payload "$tmp/arch" plasmapods
test ! -e "$tmp/arch/etc"
