#!/bin/bash
# Exercise the pasted command through signature verification, without installing.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME=$tmp/desktop XDG_CONFIG_HOME=$tmp/config XDG_DATA_HOME=$tmp/data PATH=$tmp:$PATH
mkdir -p "$HOME" "$tmp/plasmapods/target"
gpg --batch --dearmor < packaging/repository.asc > "$tmp/plasmapods/target/repository.gpg"
tar -C "$tmp" -czf "$HOME/archive" plasmapods
chmod 644 "$HOME/archive"
sed 's|/usr/lib/systemd/user|$HOME/system|' scripts/get > "$tmp/get"
printf '#!/bin/bash\necho "$SYSTEM"\n' > "$tmp/uname"
printf '#!/bin/bash\necho "$BITS"\n' > "$tmp/getconf"
cat > "$tmp/curl" <<'STUB'
#!/bin/bash
echo "${!#}" >> "$HOME/requests"
case ${!#} in
    */releases.sha256)
        printf '%s  v1.2.3/plasmapods-linux-%s.tar.gz\n' "$(sha256sum "$HOME/archive" | cut -d' ' -f1)" "$TARGET" ;;
    *.tar.gz) cat "$HOME/archive" ;;
    *) exit 22 ;;
esac
STUB
chmod 755 "$tmp"/{uname,getconf,curl}
runner=()
if (( EUID == 0 )); then
    chmod 711 "$tmp"
    chown nobody "$HOME"
    runner=(setpriv --reuid=nobody --regid=nogroup --clear-groups)
fi
probe() {
    rm -f "$HOME/requests"
    if SYSTEM="$1" BITS="$2" TARGET="$3" "${runner[@]}" bash -s -- --user < "$tmp/get" > "$tmp/log" 2>&1; then
        exit 1
    fi
}
for arch in aarch64 x86_64; do
    prefix=
    if [[ $arch == aarch64 ]]; then prefix=aarch64/; fi
    probe "Linux $arch" 64 "$arch"
    printf '%s\n' "https://raw.githubusercontent.com/Lucenx9/PlasmaPods/main/packaging/${prefix}releases.sha256" \
        "https://github.com/Lucenx9/PlasmaPods/releases/download/v1.2.3/plasmapods-linux-$arch.tar.gz" \
        "https://plasmapods.github.io/packages/${prefix}releases.sha256.sig" |
        diff - "$HOME/requests"
done
# Even an archive matching the historical Beta 4 pin must be signed on ARM64.
sed -i "s/e8e406a9afa1b3026fe6cc7d56b5938a3736308f5bc1b98110588a3408c68921/$(sha256sum "$HOME/archive" | cut -d' ' -f1)/" "$tmp/get"
probe 'Linux aarch64' 64 aarch64
grep -Fx 'https://plasmapods.github.io/packages/aarch64/releases.sha256.sig' "$HOME/requests"
probe 'Linux aarch64' 64 x86_64
test "$(wc -l < "$HOME/requests")" = 1
for system in 'Linux armv7l' 'Darwin arm64' 'Linux riscv64'; do
    probe "$system" 64 aarch64
    test ! -e "$HOME/requests"
done
probe 'Linux aarch64' 32 aarch64
test ! -e "$HOME/requests"

# A maintainer can verify both archives from one checkout without creating a tag.
cat > "$tmp/git" <<'STUB'
#!/bin/bash
[[ $1 == rev-parse && $2 == --verify ]] || exit 1
printf '%040d\n' 0
STUB
cat > "$tmp/gh" <<'STUB'
#!/bin/bash
case "$1 $2" in
    "release view") echo false ;;
    "release download")
        for arch in x86_64 aarch64; do echo "$arch" > "plasmapods-linux-$arch.tar.gz"; done
        sha256sum *.tar.gz > SHA256SUMS ;;
    "attestation verify") echo "$3" >> "$HOME/verified" ;;
    *) exit 1 ;;
esac
STUB
chmod 755 "$tmp"/{git,gh}
tag=v$(scripts/version check)
for arch in aarch64 x86_64; do
    file=plasmapods-linux-$arch.tar.gz
    digest=$(echo "$arch" | sha256sum | cut -d' ' -f1)
    : > "$HOME/verified"
    test "$(scripts/release-checksum "$arch")" = "$digest  $tag/$file"
    printf 'SHA256SUMS\n%s\n' "$file" | diff - "$HOME/verified"
done
if scripts/release-checksum armv7l; then exit 1; fi

# The official Arch container only provides x86-64.
printf '#!/bin/bash\nexit 0\n' > "$tmp/tar"
printf '#!/bin/bash\necho "$*" > "$HOME/docker"\n' > "$tmp/docker"
chmod 755 "$tmp"/{tar,docker}
SYSTEM=aarch64 ARCHLINUX_ARM_IMAGE=local/arch-arm scripts/distro-check arch
grep -F ' local/arch-arm ' "$HOME/docker"
SYSTEM=x86_64 scripts/distro-check arch
grep -F ' archlinux:base ' "$HOME/docker"
