#!/bin/bash
# Exercise real APT, DNF and Pacman clients offline, with a disposable signing key.
set -euo pipefail
cd "$(dirname "$0")/.."
source packaging/architecture.sh
detect_architecture
arch_image=archlinux:base
if [[ $machine == aarch64 ]]; then arch_image=${ARCHLINUX_ARM_IMAGE:?Set ARCHLINUX_ARM_IMAGE to an Arch Linux ARM image}; fi
dist=$(realpath "${1:-target/dist}")
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export GNUPGHOME=$tmp/gnupg HOME=$tmp/home
mkdir -m700 "$GNUPGHOME" "$HOME" "$tmp/issuer"
mkdir -p "$tmp"/{scripts,packaging/aarch64,bin,release}
cp scripts/{install-native,publish-packages,check-published-packages} "$tmp/scripts"
cp packaging/{select-manager,architecture}.sh packaging/plasmapods.{sources,pref,repo} "$tmp/packaging/"
cp packaging/store/system "$tmp/system"
cp "$dist"/*{.deb,.rpm,.pkg.tar.zst} "$tmp/release"
tag=v$(./scripts/version check)
cd "$tmp"
# Match Actions. The signing environment never receives the primary private key.
issuer=(gpg --homedir "$tmp/issuer" --batch --pinentry-mode loopback --passphrase '')
"${issuer[@]}" --quick-generate-key 'Test only' rsa2048 sign 1d
fingerprint=$("${issuer[@]}" --with-colons --list-keys | awk -F: '$1=="fpr" {print $10}')
"${issuer[@]}" --quick-add-key "$fingerprint" rsa2048 sign 1d
"${issuer[@]}" --armor --export-secret-subkeys "$fingerprint" | gpg --batch --quiet --import
gpg --armor --export > packaging/repository.asc
mkdir target
# Replace the signing certificate for this test but keep the native builds' package digests.
for arch in x86_64 aarch64; do
    archive=plasmapods-linux-$arch.tar.gz
    tar -xOzf "$dist/$archive" plasmapods/target/native.sha256 > target/native.sha256
    cp target/native.sha256 "$arch.sha256"
    tar --transform='s,^,plasmapods/,' -czf "release/$archive" packaging/repository.asc target/native.sha256
    echo "$(sha256sum "release/$archive" | cut -d' ' -f1)  $tag/$archive" > "$arch.list"
done
cp x86_64.list packaging/releases.sha256
: > packaging/aarch64/releases.sha256
cat > bin/gh <<'MOCK'
#!/bin/bash
set -eu
if [[ $1 == api ]]; then
    case $2 in
        */packaging/releases.sha256?ref=main) cat "$FIXTURE/packaging/releases.sha256" ;;
        */packaging/aarch64/releases.sha256?ref=main)
            if [[ -f "$FIXTURE/withdraw" ]]; then
                cat "$FIXTURE/withdraw"
                : > "$FIXTURE/withdraw"
            else
                cat "$FIXTURE/packaging/aarch64/releases.sha256"
            fi ;;
        *) exit 1 ;;
    esac
    exit
fi
while [[ $1 != --dir ]]; do shift; done
dest=$2
shift 2
while (( $# )); do
    [[ $1 == --pattern ]]
    cp "release/$2" "$dest/"
    if [[ -f corrupt && $2 == *."$(cat corrupt)" ]]; then echo broken >> "$dest/$2"; fi
    shift 2
done
MOCK
chmod +x bin/gh
export PATH="$tmp/bin:$PATH" FIXTURE="$tmp"
for suffix in rpm pkg.tar.zst; do
    echo "$suffix" > corrupt
    if scripts/publish-packages > log 2>&1; then exit 1; fi
    grep -q 'Unverified package' log || { cat log; exit 1; }
done
rm corrupt
cp aarch64.list packaging/aarch64/releases.sha256
scripts/publish-packages
grep -Fx "$tag" target/packages/aarch64/version
cp packaging/*.* scripts/install-native target/packages/
cp "$machine.sha256" target/packages/native.sha256
cp aarch64.list target/packages/aarch64/releases.sha256
sed -i -e "s|/packages/|/packages/$repo_prefix|" -e "s/^Architectures:.*/Architectures: $deb_arch/" \
    target/packages/plasmapods.{sources,repo}
gpg --export > target/packages/key.gpg
gpgv --keyring "$tmp/target/packages/key.gpg" target/packages/releases.sha256.sig packaging/releases.sha256
gpgv --keyring "$tmp/target/packages/key.gpg" target/packages/aarch64/releases.sha256.sig packaging/aarch64/releases.sha256
verify_arch_indexes() {
    local index
    for index in "$1/arch/plasmapods.db" "$1/arch/plasmapods.files"; do
        test -f "$index"
        test ! -L "$index"
        gpgv --keyring "$tmp/target/packages/key.gpg" "$index.sig" "$index"
    done
}
verify_arch_indexes target/packages
# Substitute the disposable signing key and local mirror in the same Polkit payload.
sed -e "s|@CERTIFICATE@|$(base64 -w0 packaging/repository.asc)|" -e "s|@FINGERPRINT@|$fingerprint|" \
    -e "s@https://plasmapods.github.io/packages/@file:///packages/@g" system > target/packages/system
# Clients mount the signed snapshot read-only. Publication exercises a separate
# site under pages/ and can run while the clients install and upgrade packages.
(
docker run --rm --network none -v "$tmp/target/packages:/packages:ro" -e TAG="$tag" -e KEY="$fingerprint" -e PREFIX="$repo_prefix" "$arch_image" bash -euc '
    cd /tmp
    mkdir scripts target packaging
    cp /packages/{select-manager,architecture}.sh packaging/
    sed "s@/dev/tty@/tmp/answer@g; s@>\\&3@>\\&2@g; s@https://plasmapods.github.io/packages@file:///packages@g" \
        /packages/install-native > scripts/install-native
    cp /packages/key.gpg target/repository.gpg
    cp /packages/native.sha256 target/
    echo > answer
    printf "[options]\\nArchitecture = auto\\nSigLevel = Required DatabaseOptional\\n" > /etc/pacman.conf
    pacman-key --init
    desktop=/var/lib/pacman/local/desktop-1-1
    mkdir "$desktop"
    printf "%s\\n" %NAME% desktop "" %VERSION% 1-1 "" %PROVIDES% plasma-workspace=6.8 \
        kirigami qt6-declarative qt6-svg bluez dbus systemd gcc-libs "" > "$desktop/desc"
    touch "$desktop/files"
    sudo() {
        if [[ $1 == pacman ]]; then shift; pacman --noconfirm "$@"; else "$@"; fi
    }
    curl() { local url=${!#}; cat "${url#file://}"; }
    systemctl() { true; }
    export -f sudo curl systemctl
    bash scripts/install-native auto "$TAG"
    test -x /usr/bin/plasmapods
    version=$(pacman -Q plasmapods | cut -d" " -f2)
    cd /var/lib/pacman/local
    mv "plasmapods-$version" plasmapods-0.0.0-1
    sed -i "/^%VERSION%$/{n;s/.*/0.0.0-1/;}" plasmapods-0.0.0-1/desc
    pacman -Syu --noconfirm
    test "$(pacman -Q plasmapods)" = "plasmapods $version"
    pacman -Fy
    cd /tmp
    pacman -R --noconfirm plasmapods
    bash scripts/install-native auto "$TAG"
    test "$(pacman-conf --repo-list)" = plasmapods
    pacman -R --noconfirm plasmapods
    file=$(echo /packages/${PREFIX}arch/plasmapods-service-*.pkg.tar.zst)
    install_service() {
        bash /packages/system pacman "${TAG#v}" "$(sha256sum "$file" | cut -d" " -f1)" "$(base64 -w0 "$file.sig")" < "$file"
    }
    # A failed transaction keeps a pre-existing key but removes a newly imported one.
    touch /var/lib/pacman/db.lck
    if install_service; then exit 1; fi
    pacman-key --list-keys "$KEY"
    pacman-key --delete "$KEY"
    if install_service || pacman-key --list-keys "$KEY"; then exit 1; fi
    rm /var/lib/pacman/db.lck
    install_service
    pacman -Q plasmapods-service
    test ! -e /usr/share/plasma/plasmoids/io.github.Lucenx9.PlasmaPods
    cp -R "/packages/${PREFIX}arch" /tmp/
    sed -i "s@file:///packages/${PREFIX}arch/@file:///tmp/arch/@" /etc/pacman.conf
    echo invalid > arch/plasmapods.db.sig
    if pacman -Syy --noconfirm; then exit 1; fi
'
# Seed the package databases with an earlier revision to exercise upgrade discovery.
cat > old.spec <<'SPEC'
Name: plasmapods
Version: 0.0.0
Release: 1
Summary: Previous version
License: AGPL-3.0-only
%description
Upgrade fixture
%files
%package desktop
Summary: Desktop dependencies for the isolated container
Provides: bluez, kf6-kirigami, plasma-workspace = 6.8, qt6-qtdeclarative, qt6-qtsvg, systemd = 260
Provides: libdbus-1.so.3()(64bit), libdbus-1.so.3(LIBDBUS_1_3)(64bit)
%description desktop
Desktop fixture
%files desktop
SPEC
rpmbuild -bb --quiet --define "_topdir $tmp" --define "_dbpath $tmp/db" old.spec
rpmsign --define "_gpg_name Test only" --addsign RPMS/*/*.rpm
cp RPMS/*/*.rpm target/packages/
mkdir target/packages/desktop
cp RPMS/*/plasmapods-desktop-*.rpm target/packages/desktop/
createrepo_c target/packages/desktop
chmod -R a+rX target/packages
for image in debian:trixie ubuntu:26.04; do
docker run --rm --network none -v "$tmp/target/packages:/packages:ro" -e PREFIX="$repo_prefix" "$image" bash -euc '
    list=/packages/${PREFIX}releases.sha256
    if command -v sqv >/dev/null; then
        sqv --keyring /packages/key.gpg --signature-file "$list.sig" "$list"
    else
        gpgv --keyring /packages/key.gpg "$list.sig" "$list"
    fi
    rm /etc/apt/sources.list.d/*
    # Local file mirrors have an empty hostname in APT.
    sed "s/origin plasmapods.github.io/origin \"\"/" /packages/plasmapods.pref > /etc/apt/preferences.d/fixture.pref
    sources=/etc/apt/sources.list.d/fixture.sources
    sed "s@https://plasmapods.github.io/packages/@file:/packages/@" /packages/plasmapods.sources > "$sources"
    sed -e "s/^$/./" -e "s/^/ /" /packages/repository.asc >> "$sources"
    echo "Package: plasmapods
Version: 0.0.0-1
Architecture: $(dpkg --print-architecture)
Maintainer: Test <test@example.org>
Status: install ok installed
Description: Previous version
" >> /var/lib/dpkg/status
    apt-get update --error-on=any
    apt-cache policy | grep -F " -1 file:/packages/${PREFIX}apt"
    apt-cache policy plasmapods | grep -E " 500$"
    apt-cache policy plasmapods-service | grep -E " 500$"
    apt list --upgradable | grep "^plasmapods/"
    cd /tmp
    echo "Package: desktop-fixture
Version: 1
Architecture: $(dpkg --print-architecture)
Maintainer: Test <test@example.org>
Status: install ok installed
Description: Desktop fixture
Provides: libdbus-1-3 (= 1.16), plasma-workspace (= 4:6.8), qml6-module-org-kde-kirigami, qml6-module-qtquick-controls, qml6-module-qtquick-layouts, qt6-svg-plugins, bluez, systemd
" >> /var/lib/dpkg/status
    DEBIAN_FRONTEND=noninteractive apt-get -y --no-install-recommends install --only-upgrade plasmapods
    test -x /usr/bin/plasmapods
    apt-get -y purge plasmapods
    file=$(echo /packages/${PREFIX}apt/plasmapods-service_*.deb)
    bash /packages/system apt 1.0.0 "$(sha256sum "$file" | cut -d" " -f1)" < "$file"
    test -x /usr/bin/plasmapods
    test ! -e /usr/share/plasma/plasmoids/io.github.Lucenx9.PlasmaPods
'
done
# DNF must import the key even when an old repository entry already exists.
docker run --rm --network none -v "$tmp/target/packages:/packages:ro" -e TAG="$tag" -e KEY="$fingerprint" fedora:45 bash -euc '
    rpmkeys --import /packages/repository.asc
    rpm --justdb -i /packages/plasmapods-desktop*.rpm
    rpmkeys --delete "$KEY"
    cd /tmp
    mkdir scripts packaging target
    cp /packages/{select-manager,architecture}.sh packaging/
    sed "s@/dev/tty@/tmp/answer@g; s@>\&3@>\&2@g; s@https://plasmapods.github.io/packages@file:///packages@g" /packages/install-native > scripts/install-native
    sed "s@https://plasmapods.github.io/packages/@file:///packages/@" /packages/plasmapods.repo > packaging/plasmapods.repo
    cp /packages/repository.asc packaging/
    cp /packages/key.gpg target/repository.gpg
    echo fixture > target/native.sha256
    # Accept the installer default, key imports and transaction, then decline the permanent key.
    printf "\ny\ny\ny\nn\n" > answer
    printf "[plasmapods]\nname=Existing\nenabled=0\nbaseurl=file:///unused/\n" > /etc/yum.repos.d/previous.repo
    sudo() {
        shift
        if [[ $1 == --repofrompath=* ]]; then
            dnf --repo plasmapods-install "$@" || return 1
            rm /etc/yum.repos.d/previous.repo
            cp packaging/plasmapods.repo /etc/yum.repos.d/plasmapods.repo
            cp packaging/repository.asc /etc/pki/rpm-gpg/RPM-GPG-KEY-plasmapods
        else
            dnf "$@"
        fi
    }
    rpm() { echo 6.8.4; }
    curl() { local url=${!#}; cat "${url#file://}"; }
    systemctl() { true; }
    export -f sudo rpm curl systemctl
    if bash scripts/install-native auto "$TAG" > log 2>&1; then cat log; exit 1; fi
    cat log
    grep -Fx "$KEY" log
    grep -F "Installed. To enable updates, retry sudo dnf" log
    rpmkeys --list | grep -i "$KEY"
    echo y | dnf --repo=plasmapods --refresh --setopt=plasmapods.skip_if_unavailable=0 makecache
    dnf --repo=plasmapods --refresh --setopt=plasmapods.skip_if_unavailable=0 makecache </dev/null
    test -x /usr/bin/plasmapods
'
# Start with empty keyrings and fetch missing dependencies from a second repository.
docker run --rm --network none -v "$tmp/target/packages:/packages:ro" -e TAG="$tag" -e KEY="$fingerprint" fedora:45 bash -euc '
    mkdir /tmp/repos
    printf "[desktop]\nname=Desktop\nbaseurl=file:///packages/desktop/\ngpgcheck=1\ngpgkey=file:///packages/repository.asc\n" > /tmp/repos/desktop.repo
    dnf() {
        if [[ $* == *makecache* ]]; then
            cp /packages/repository.asc /etc/pki/rpm-gpg/RPM-GPG-KEY-plasmapods
            sed "s@https://plasmapods.github.io/packages/@file:///packages/@" /etc/yum.repos.d/plasmapods.repo > /tmp/repos/plasmapods.repo
        fi
        command dnf --setopt=reposdir=/tmp/repos "$@"
    }
    export -f dnf
    bash /packages/system dnf "${TAG#v}" </dev/null
    rpmkeys --list | grep -i "$KEY"
    rpm -q plasmapods-service plasmapods-desktop
    dnf --repo=plasmapods --refresh --setopt=plasmapods.skip_if_unavailable=0 makecache </dev/null
    test ! -e /usr/share/plasma/plasmoids/io.github.Lucenx9.PlasmaPods
'
for image in fedora:45 fedora:44; do
docker run --rm --network none -v "$tmp/target/packages:/packages:ro" "$image" bash -euc '
    sed -e "s@https://plasmapods.github.io/packages/@file:///packages/@" \
        -e "s@/etc/pki/rpm-gpg/RPM-GPG-KEY-plasmapods@/packages/repository.asc@" \
        /packages/plasmapods.repo > /etc/yum.repos.d/fixture.repo
    cd /tmp
    rpmkeys --import /packages/repository.asc
    rpm --justdb -i /packages/*.rpm
    dnf5 -y --repo plasmapods list --upgrades plasmapods | grep "^plasmapods"
    dnf5 -y --repo plasmapods upgrade plasmapods
    test -x /usr/bin/plasmapods
'
done

) > clients.log 2>&1 &
clients=$!

(
# Only local Git transports are allowed, even if the website URL changes.
export GIT_ALLOW_PROTOCOL=file GIT_CONFIG_GLOBAL="$tmp/gitconfig"
git config --global user.name Test
git config --global user.email test@example.org
git init -q -b gh-pages site
mkdir site/docs
touch site/docs/{.nojekyll,index.html}
git -C site add docs
git -C site commit -qm "Initial site"
git clone -q --bare site site.git
git config --global "url.file://$tmp/site.git.insteadOf" git@github.com:PlasmaPods/plasmapods.github.io.git
cat > bin/curl <<'MOCK'
#!/bin/bash
set -eu
url=${!#}
[[ $url == https://plasmapods.github.io/packages/* ]]
cat "pages/docs/${url#https://plasmapods.github.io/}"
MOCK
chmod +x bin/curl
# Current x86-64 clients must keep working before the first ARM64 release.
: > packaging/aarch64/releases.sha256
scripts/publish-packages --publish
git clone -q site.git pages
scripts/check-published-packages
grep -Fx "$tag" pages/docs/packages/version
arm=pages/docs/packages/aarch64
key="$tmp/target/packages/key.gpg"
grep -Fx paused "$arm/version"
gpgv --keyring "$key" "$arm/apt/InRelease"
gpgv --keyring "$key" "$arm/rpm/repodata/repomd.xml.asc" "$arm/rpm/repodata/repomd.xml"
verify_arch_indexes "$arm"
test ! -s "$arm/apt/Packages"
entries=$(tar -tzf "$arm/arch/plasmapods.db")
test -z "$entries"

# Reject mixed versions and tampered packages from the second build.
sed "s|  $tag/|  v0.0.0/|" aarch64.list > packaging/aarch64/releases.sha256
if scripts/publish-packages > log 2>&1; then exit 1; fi
grep -q 'ARM64 release must match' log || { cat log; exit 1; }
cp aarch64.list packaging/aarch64/releases.sha256
echo aarch64.rpm > corrupt
if scripts/publish-packages > log 2>&1; then exit 1; fi
grep -q 'Unverified package' log || { cat log; exit 1; }
rm corrupt

# Main withdraws ARM after the first read. Neither architecture can be pushed.
cp packaging/aarch64/releases.sha256 withdraw
if scripts/publish-packages --publish > log 2>&1; then exit 1; fi
test "$(git -C site.git rev-parse HEAD)" = "$(git -C pages rev-parse HEAD)"
rm withdraw
scripts/publish-packages --publish
git -C pages pull -q --ff-only
grep -Fx "$tag" pages/docs/packages/version
grep -Fx "$tag" "$arm/version"
gpgv --keyring "$key" "$arm/releases.sha256.sig" packaging/aarch64/releases.sha256
gpgv --keyring "$key" "$arm/apt/InRelease"
test "$(grep -c '^Architecture: arm64$' "$arm/apt/Packages")" = 2
gpgv --keyring "$key" "$arm/rpm/repodata/repomd.xml.asc" "$arm/rpm/repodata/repomd.xml"
test "$(zstdcat "$arm"/rpm/repodata/*-primary.xml.* | grep -c '<arch>aarch64</arch>')" = 2
verify_arch_indexes "$arm"
test "$(tar -xOzf "$arm/arch/plasmapods.db" --wildcards '*/desc' | grep -cx aarch64)" = 2
for file in "$arm"/arch/*.pkg.tar.zst; do
    gpgv --keyring "$key" "$file.sig" "$file"
done
scripts/check-published-packages
rm "$arm"/arch/*.pkg.tar.zst
if scripts/check-published-packages; then exit 1; fi
git -C pages restore docs
rm pages/docs/packages/apt/*.deb
if scripts/check-published-packages; then exit 1; fi
git -C pages restore docs
echo broken >> pages/docs/packages/rpm/plasmapods-service-*.rpm
if scripts/check-published-packages; then exit 1; fi
git -C pages restore docs
: > packaging/releases.sha256
if scripts/publish-packages > log 2>&1; then exit 1; fi
grep -q 'ARM64 release must match' log || { cat log; exit 1; }
: > packaging/aarch64/releases.sha256
scripts/publish-packages --publish
if scripts/check-published-packages; then exit 1; fi
git -C pages pull -q --ff-only
scripts/check-published-packages
gpgv --keyring "$tmp/target/packages/key.gpg" pages/docs/packages/releases.sha256.sig packaging/releases.sha256
grep -Fx paused "$arm/version"
gpgv --keyring "$key" "$arm/releases.sha256.sig" packaging/aarch64/releases.sha256
verify_arch_indexes "$arm"
entries=$(tar -tzf "$arm/arch/plasmapods.db")
test -z "$entries"
test -f pages/docs/index.html
cd pages/docs/packages
test ! -s apt/Packages
test -s apt/InRelease
test -s rpm/repodata/repomd.xml.asc
verify_arch_indexes .
entries=$(tar -tzf arch/plasmapods.db)
test -z "$entries"
leftovers=$(find . -name '*.rpm' -o -name '*.deb' -o -name '*.pkg.tar.zst')
test -z "$leftovers"
grep -Fx paused version
# The withdrawn index is empty. A failed download must still fail verification.
rm apt/Packages
cd "$tmp"
if scripts/check-published-packages; then exit 1; fi
) &
publication=$!

status=0
wait "$publication" || status=$?
wait "$clients" || status=$?
cat clients.log
exit "$status"
