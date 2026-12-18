#!/bin/bash
set -euo pipefail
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
test "$(bash "$setup/setup" probe)" = apt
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
touch "$XDG_CONFIG_HOME/systemd/user/plasmapods.service"
test "$(bash "$setup/setup" probe)" = start
if bash "$setup/setup" apt; then exit 1; fi
test ! -e "$HOME/systemctl.calls"
bash "$setup/setup" start
grep -Fx -- '--user enable --now plasmapods.service' "$HOME/systemctl.calls"
rm "$HOME/systemctl.calls"

# Invalid payloads must fail before Polkit. Cancellation must not start a service.
file=plasmapods-service_1.2.3-1_amd64.deb
echo payload > "$file"
sha256sum "$file" > target/native.sha256
printf '#!/bin/bash\ncase ${!#} in */version) echo v1.2.3;; *) cat response;; esac\n' > bin/curl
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

# DNF can install the service and still fail to set up its updates. Start the service anyway.
printf '#!/bin/bash\ncat > authorized\nexit 78\n' > bin/pkexec
status=0
bash "$setup/native" dnf v1.2.3 || status=$?
test "$status" = 78
grep -Fx -- '--user enable --now plasmapods.service' "$HOME/systemctl.calls"
