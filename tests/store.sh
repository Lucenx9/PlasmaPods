#!/bin/bash
set -euo pipefail
unset PYTHONOPTIMIZE
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
python3 - "$1/plasmapods.plasmoid" "$tmp/widget" <<'PY'
import json, sys
from zipfile import ZipFile
with ZipFile(sys.argv[1]) as archive:
    assert all(entry.external_attr >> 16 == 0o100644 for entry in archive.infolist())
    metadata = json.loads(archive.read("metadata.json"))
    archive.extractall(sys.argv[2])
assert metadata["KPlugin"]["Id"] == "io.github.Lucenx9.PlasmaPods.Store"
assert "X-Plasma-DBusActivationService" not in metadata
PY
cmp LICENSE "$tmp/widget/LICENSE"
cmp NOTICE "$tmp/widget/NOTICE"
diff -r plasmoid/contents/ui "$tmp/widget/contents/ui"
setup=$tmp/widget/contents/setup
cmp scripts/get "$setup/get"
cmp packaging/architecture.sh "$setup/architecture.sh"
cmp packaging/select-manager.sh "$setup/select-manager.sh"
if grep -E '@(CERTIFICATE|FINGERPRINT)@' "$setup/system"; then exit 1; fi

mkdir "$tmp"/{rpm,arch}
dpkg-deb -x "$1"/plasmapods-service_*.deb "$tmp/deb"
rpm2cpio "$1"/plasmapods-service-*.rpm | (cd "$tmp/rpm" && cpio -idm --quiet --no-absolute-filenames)
bsdtar -xf "$1"/plasmapods-service-*.pkg.tar.zst -C "$tmp/arch"
for root in "$tmp"/{rpm,deb,arch}; do
    test -x "$root/usr/bin/plasmapods"
    test -f "$root/usr/lib/systemd/user/plasmapods.service"
    test ! -e "$root/usr/share/plasma"
done

# Run the packaged probe against a private desktop with no real system manager.
export HOME="$tmp/home" XDG_CONFIG_HOME="$tmp/config" XDG_DATA_HOME="$tmp/data"
mkdir -p "$tmp/bin" "$XDG_CONFIG_HOME/systemd/user" "$tmp/target"
export PATH="$tmp/bin:$PATH"
sed -i "s|export PATH=.*|export PATH=$tmp/bin:/usr/bin:/bin|; s|/usr/lib/systemd/user|$tmp/system|; s|/usr/bin/pkexec|$tmp/bin/pkexec|" "$setup/setup"
sed -i "s|/etc/os-release|$tmp/os-release|g; s|/run/ostree-booted|$tmp/atomic|g" "$setup/select-manager.sh"
cd "$tmp"
printf 'ID=debian\n' > os-release
printf '#!/bin/bash\necho installed 4:6.3\n' > bin/dpkg-query
printf '#!/bin/bash\ncat > authorized\nexit 126\n' > bin/pkexec
printf '#!/bin/bash\nexit 1\n' > bin/apt-get
printf '#!/bin/bash\nif [[ $1 == -m ]]; then echo "${TEST_MACHINE:-x86_64}"; else exec /usr/bin/uname "$@"; fi\n' > bin/uname
printf '#!/bin/bash\necho "${TEST_BITS:-64}"\n' > bin/getconf
printf '#!/bin/bash\necho 6.8.4\n' > bin/rpm
ln -s rpm bin/dnf
printf '#!/bin/bash\nexit 0\n' > bin/pacman
ln -s pacman bin/pacman-conf
ln -s pacman bin/pacman-key
cat > bin/systemctl <<'STUB'
#!/bin/bash
if [[ $* == "--user show --property=Version" ]]; then
    [[ ! -e $HOME/no-manager ]]
    exit
fi
echo "$*" >> "$HOME/systemctl.calls"
STUB
printf '#!/bin/bash\nexit 1\n' > bin/curl
mkdir "$HOME"
chmod +x bin/*
# A rejected action must stop before the installer, even if get itself would fail.
printf 'touch "$HOME/get-called"\nexit 1\n' > "$setup/get"
test "$(bash "$setup/setup" probe)" = apt
test "$(TEST_MACHINE=aarch64 bash "$setup/setup" probe)" = apt
test "$(TEST_MACHINE=armv7l bash "$setup/setup" probe)" = unsupported
test "$(TEST_MACHINE=aarch64 TEST_BITS=32 bash "$setup/setup" probe)" = unsupported
for distro in archarm manjaro-arm; do
    echo "ID=$distro" > os-release
    test "$(TEST_MACHINE=aarch64 bash "$setup/setup" probe)" = pacman
done
echo ID=fedora-asahi-remix > os-release
test "$(TEST_MACHINE=aarch64 bash "$setup/setup" probe)" = dnf
printf 'ID=debian\n' > os-release
touch "$HOME/no-manager"
test "$(bash "$setup/setup" probe)" = systemd
if bash "$setup/setup" apt; then exit 1; fi
test ! -e authorized
rm "$HOME/no-manager"
chmod -x bin/pkexec
test "$(bash "$setup/setup" probe)" = apt-no-pkexec
if bash "$setup/setup" apt; then exit 1; fi
chmod +x bin/pkexec
touch atomic
test "$(bash "$setup/setup" probe)" = user
unit=$XDG_CONFIG_HOME/systemd/user/plasmapods.service
touch "$unit"
test "$(bash "$setup/setup" probe)" = existing
if bash "$setup/setup" start; then exit 1; fi
ln -sf /dev/null "$unit"
test "$(bash "$setup/setup" probe)" = existing
if bash "$setup/setup" start; then exit 1; fi
rm "$unit"
printf '[Service]\nExecStart=/bin/true\n' > "$unit"
test "$(bash "$setup/setup" probe)" = start
if bash "$setup/setup" apt; then exit 1; fi
test ! -e "$HOME/get-called"
test ! -e "$HOME/systemctl.calls"
bash "$setup/setup" start
grep -Fx -- '--user enable --now plasmapods.service' "$HOME/systemctl.calls"
rm "$HOME/systemctl.calls"

# Run the Polkit payload against a private PATH and no real package manager.
sed -e 's/\$EUID/0/' -e "s|^export PATH=.*|export PATH=$tmp/bin|" \
    -e "s|/usr/lib/systemd/user|$tmp/system|; s|/var/tmp/|$tmp/|; s|/etc/pacman.conf|$tmp/pacman.conf|" \
    "$setup/system" > system
for command in mktemp rm base64 head sha256sum mkdir grep mv gpg; do ln -s "/usr/bin/$command" "bin/$command"; done
rm bin/dnf
printf '#!/bin/bash\necho "$*" >> "%s/dnf.calls"\n' "$tmp" > bin/dnf
chmod +x bin/dnf
TEST_MACHINE=aarch64 bash system dnf 1.2.3
grep -F -- '--repofrompath=plasmapods-install,https://plasmapods.github.io/packages/aarch64/rpm/' dnf.calls
grep -F 'install --from-repo=plasmapods-install plasmapods-service-1.2.3-1.aarch64' dnf.calls
if TEST_MACHINE=armv7l bash system dnf 1.2.3; then exit 1; fi
if TEST_MACHINE=aarch64 TEST_BITS=32 bash system dnf 1.2.3; then exit 1; fi
test "$(wc -l < dnf.calls)" = 2
ln -s pacman bin/gpgv
echo payload > service
TEST_MACHINE=aarch64 bash system pacman 1.2.3 "$(sha256sum service | cut -d' ' -f1)" c2ln < service
grep -Fx 'Server = https://plasmapods.github.io/packages/aarch64/arch/' pacman.conf
rm bin/gpgv

# Invalid payloads must fail before Polkit. Cancellation must not start a service.
file=plasmapods-service_1.2.3-1_amd64.deb
echo payload > "$file"
sha256sum "$file" > target/native.sha256
printf '#!/bin/bash\necho "${!#}" >> downloads\ncase ${!#} in */version) echo v1.2.3;; *) cat response;; esac\n' > bin/curl
chmod +x bin/curl
echo invalid > response
if bash "$setup/native" apt v1.2.3; then exit 1; fi
test ! -e authorized
echo payload > response
status=0
bash "$setup/native" apt v1.2.3 || status=$?
test "$status" = 126
cmp response authorized
test ! -e "$HOME/systemctl.calls"

# ARM64 users get the service-only package from their own signed repository.
printf '#!/bin/bash\ntest "${!#}" = plasmapods-service-1.2.3-1-aarch64.pkg.tar.zst\n' > bin/gpgv
chmod +x bin/gpgv
for manager in apt pacman; do
    if [[ $manager == apt ]]; then
        path=apt/plasmapods-service_1.2.3-1_arm64.deb
    else
        path=arch/plasmapods-service-1.2.3-1-aarch64.pkg.tar.zst
    fi
    cp response "${path#*/}"
    sha256sum "${path#*/}" > target/native.sha256
    rm authorized "${path#*/}"
    : > downloads
    status=0
    TEST_MACHINE=aarch64 bash "$setup/native" "$manager" v1.2.3 || status=$?
    test "$status" = 126
    cmp response authorized
    grep -Fx 'https://plasmapods.github.io/packages/aarch64/version' downloads
    grep -Fx "https://plasmapods.github.io/packages/aarch64/$path" downloads
done
grep -Fx "https://plasmapods.github.io/packages/aarch64/$path.sig" downloads
test ! -e "$HOME/systemctl.calls"

# DNF can install the service and still fail to set up its updates. Start the service anyway.
printf '#!/bin/bash\ncat > authorized\nexit 78\n' > bin/pkexec
status=0
bash "$setup/native" dnf v1.2.3 || status=$?
test "$status" = 78
grep -Fx -- '--user enable --now plasmapods.service' "$HOME/systemctl.calls"
