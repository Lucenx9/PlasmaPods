#!/bin/bash
# Keep the release job from accepting a partial or mixed pair of native builds.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
version=$(./scripts/version check)
x86=$tmp/plasmapods-linux-x86_64
arm=$tmp/plasmapods-linux-aarch64
manifest() {
    (cd "$1" && sha256sum *.tar.gz *.deb *.rpm *.pkg.tar.zst *.plasmoid PKGBUILD > SHA256SUMS)
}
for machine in x86_64 aarch64; do
    dir=$tmp/plasmapods-linux-$machine
    mkdir "$dir"
    deb_arch=amd64
    if [[ $machine == aarch64 ]]; then deb_arch=arm64; fi
    echo "$machine" > "$dir/plasmapods-linux-$machine.tar.gz"
    for name in plasmapods plasmapods-service; do
        echo "$name" > "$dir/${name}_${version/-/.}-1_$deb_arch.deb"
        echo "$name" > "$dir/$name-${version/-/.}-1.$machine.rpm"
        echo "$name" > "$dir/$name-${version/-/}-1-$machine.pkg.tar.zst"
    done
    echo widget > "$dir/plasmapods.plasmoid"
    echo recipe > "$dir/PKGBUILD"
    manifest "$dir"
done

assemble() { ./scripts/assemble-release "$tmp" "$tmp/dist"; }
assemble
(cd "$tmp/dist" && test "$(wc -l < SHA256SUMS)" = 16 && sha256sum --strict --check SHA256SUMS)
for dir in "$x86" "$arm"; do
    (cd "$tmp/dist" && sha256sum --strict --check "$dir/SHA256SUMS")
done
rm -r "$tmp/dist"
reject() {
    if assemble > "$tmp/log" 2>&1; then echo "Accepted $1" >&2; exit 1; fi
    test ! -e "$tmp/dist"
}
echo changed >> "$arm/plasmapods-linux-aarch64.tar.gz"
reject 'corrupt ARM64 archive'
manifest "$arm"
echo changed > "$x86/PKGBUILD"
manifest "$x86"
reject 'different recipes'
cp "$arm/PKGBUILD" "$x86"
manifest "$x86"
echo changed > "$arm/plasmapods.plasmoid"
manifest "$arm"
reject 'different widgets'
cp "$x86/plasmapods.plasmoid" "$arm"
rm "$arm"/plasmapods-service_*.deb
manifest "$arm"
reject 'missing ARM64 service package'
