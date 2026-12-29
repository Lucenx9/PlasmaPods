#!/bin/bash
# Keep manager selection and elevation inside a mock desktop, even on a developer's Plasma session.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export HOME=$tmp XDG_CONFIG_HOME=$tmp/config XDG_DATA_HOME=$tmp/data
mkdir "$tmp"/{scripts,packaging,target,bin}
cp packaging/architecture.sh "$tmp/packaging"
cp scripts/install-native "$tmp/scripts/"
sed -e 's@/etc/os-release@./os-release@g' -e 's@/run/ostree-booted@./ostree-booted@g' \
    packaging/select-manager.sh > "$tmp/packaging/select-manager.sh"
cd "$tmp"
export PATH=$tmp/bin:$PATH
cat > bin/mock <<'MOCK'
#!/bin/bash
case ${0##*/} in
    uname) if [[ $1 == -m ]]; then echo "${TEST_MACHINE:-x86_64}"; else exec /usr/bin/uname "$@"; fi ;;
    rpm) echo 6.8.4 ;;
    dpkg-query) echo "${PLASMA:-installed 4:6.8.4}" ;;
    pacman) [[ $1 == -T && ${COMPATIBLE:-yes} == yes ]] ;;
    pacman-conf) echo "${REPOS:-core}" ;;
    gpg) echo 'fpr:::::::::0123456789012345678901234567890123456789:' ;;
    gpgv) [[ ${SIGNATURE:-valid} == valid ]] ;;
    sudo)
        echo "sudo $*" >> calls
        if [[ $1 == tee ]]; then cat >> calls; fi
        if [[ ${!#} == makecache && ${FAIL_CACHE:-no} == yes ]]; then exit 1; fi
        if [[ $1 == pacman-key && $2 == --list-keys ]]; then [[ ${KNOWN_KEY:-no} == yes ]]; exit; fi
        if [[ $1 == pacman && ${FAIL_PACMAN:-no} == yes ]]; then exit 1; fi ;;
    curl)
        echo "${!#}" >> downloads
        if [[ ${!#} == */version ]]; then echo "${PUBLISHED:-v1.2.3-beta.4}"; else echo package; fi ;;
    *) echo "${0##*/} $*" >> calls ;;
esac
MOCK
chmod +x bin/mock
for cmd in uname sudo rpm dnf apt-get dpkg-query curl systemctl pacman pacman-key pacman-conf gpg gpgv; do ln -s mock "bin/$cmd"; done
ln -s ../bin/mock scripts/install
file=plasmapods_1.2.3.beta.4-1_amd64.deb
echo package > "$file"
pkg=plasmapods-1.2.3beta.4-1-x86_64.pkg.tar.zst
cp "$file" "$pkg"
sha256sum "$file" "$pkg" > target/native.sha256
rm "$file" "$pkg"

run_install() {
    echo "ID=$1" > os-release
    : > calls
    : > downloads
    printf '%s\n' "${2-}" | script -qec "bash scripts/install-native ${3:-auto} v1.2.3-beta.4" /dev/null > transcript
}
for distro in debian ubuntu; do
    run_install "$distro"
    grep -F '[Y/n]' transcript
    grep -Fx "sudo apt-get install ./$file" calls
    grep -Fx 'sudo apt-get update' calls
    grep -Fx 'systemctl --user enable plasmapods.service' calls
    grep -Fx 'systemctl --user restart plasmapods.service' calls
done
arm_deb=plasmapods_1.2.3.beta.4-1_arm64.deb
arm_pkg=plasmapods-1.2.3beta.4-1-aarch64.pkg.tar.zst
echo package > "$arm_deb"
echo package > "$arm_pkg"
sha256sum "$arm_deb" "$arm_pkg" >> target/native.sha256
rm "$arm_deb" "$arm_pkg"
for distro in debian ubuntu; do
    TEST_MACHINE=aarch64 run_install "$distro"
    grep -Fx "sudo apt-get install ./$arm_deb" calls
    grep -Fx 'https://plasmapods.github.io/packages/aarch64/version' downloads
done
for distro in fedora fedora-asahi-remix; do
    TEST_MACHINE=aarch64 run_install "$distro"
    grep -F -- '--repofrompath=plasmapods-install,https://plasmapods.github.io/packages/aarch64/rpm/' calls
    grep -F 'install --from-repo=plasmapods-install plasmapods-1.2.3~beta.4-1.aarch64' calls
done
for distro in archarm manjaro-arm; do
    TEST_MACHINE=aarch64 run_install "$distro"
    grep -Fx "sudo pacman -U ./$arm_pkg" calls
    grep -Fx 'Server = https://plasmapods.github.io/packages/aarch64/arch/' calls
    grep -Fx "https://plasmapods.github.io/packages/aarch64/arch/$arm_pkg.sig" downloads
done
if TEST_MACHINE=armv7l run_install archarm; then exit 1; fi
test ! -s calls
test ! -s downloads
run_install fedora
grep -F '[Y/n]' transcript
grep -F 'DNF may ask more than once' transcript
grep -F '0123456789012345678901234567890123456789' transcript
grep -E '^sudo dnf .*repo_gpgcheck=1 .* install --from-repo=plasmapods-install plasmapods-1.2.3~beta.4-1.x86_64$' calls
if FAIL_CACHE=yes run_install fedora; then exit 1; fi
grep -F 'retry sudo dnf --repo=plasmapods --refresh --setopt=plasmapods.skip_if_unavailable=0 makecache' transcript
for distro in arch cachyos endeavouros garuda manjaro; do
    run_install "$distro"
    grep -F '[Y/n]' transcript
    grep -Fx "sudo pacman -U ./$pkg" calls
    grep -Fx 'SigLevel = Required TrustedOnly' calls
    grep -Fx 'Server = https://plasmapods.github.io/packages/arch/' calls
done
run_install arch Y
grep -Fx "sudo pacman -U ./$pkg" calls
# A declined package keeps the keyring as it was.
if FAIL_PACMAN=yes run_install arch; then exit 1; fi
grep -Fx 'sudo pacman-key --delete 0123456789012345678901234567890123456789' calls
if FAIL_PACMAN=yes KNOWN_KEY=yes run_install arch; then exit 1; fi
if grep -F -- --delete calls; then exit 1; fi
if REPOS=plasmapods run_install arch; then exit 1; fi
test ! -s calls
if SIGNATURE=invalid run_install arch; then exit 1; fi
test ! -s calls
COMPATIBLE=no run_install arch
grep -Fx 'install --prebuilt' calls
run_install steamos
grep -Fx 'install --prebuilt' calls
for distro in debian fedora arch; do
    run_install "$distro" n
    test "$(cat calls)" = 'install --prebuilt'
done
run_install debian y user
grep -Fx 'install --prebuilt' calls
if PUBLISHED=v1.2.2 run_install fedora; then exit 1; fi
test ! -s calls
PLASMA="config-files 4:6.8" run_install debian
grep -Fx 'install --prebuilt' calls
PLASMA="installed 4:5.27.11" run_install ubuntu
grep -Fx 'install --prebuilt' calls
touch ostree-booted
run_install fedora
grep -Fx 'install --prebuilt' calls
rm ostree-booted
echo bad > target/native.sha256
if run_install debian; then exit 1; fi
test ! -s calls
mkdir -p config/systemd/user
touch config/systemd/user/plasmapods.service
run_install fedora
grep -Fx 'install --prebuilt' calls
