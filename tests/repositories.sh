#!/bin/bash
# Exercise real APT and DNF clients offline, with a disposable signing key.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export GNUPGHOME=$tmp/gnupg HOME=$tmp/home
mkdir -m700 "$GNUPGHOME" "$HOME" "$tmp/issuer"
mkdir "$tmp"/{scripts,packaging,bin,release}
cp scripts/{install-native,publish-packages,check-published-packages} "$tmp/scripts"
cp packaging/plasmapods.{sources,pref,repo} "$tmp/packaging/"
cp target/dist/*.{deb,rpm} "$tmp/release"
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
(cd release && sha256sum *.deb *.rpm) > target/native.sha256
archive=plasmapods-linux-x86_64.tar.gz
tar --transform='s,^,plasmapods/,' -czf "release/$archive" packaging/repository.asc target/native.sha256
echo "$(sha256sum "release/$archive" | cut -d' ' -f1)  $tag/$archive" > packaging/releases.sha256
cat > bin/gh <<'MOCK'
#!/bin/bash
set -eu
if [[ $1 == api ]]; then cat "$FIXTURE/packaging/releases.sha256"; exit; fi
while [[ $1 != --dir ]]; do shift; done
cp release/* "$2/"
if [[ -f corrupt ]]; then echo broken >> "$2/"*.rpm; fi
MOCK
chmod +x bin/gh
export PATH="$tmp/bin:$PATH" FIXTURE="$tmp"
touch corrupt
if scripts/publish-packages > log 2>&1; then exit 1; fi
grep -q 'Unverified package' log || { cat log; exit 1; }
rm corrupt
scripts/publish-packages
cp packaging/* scripts/install-native target/packages/
gpg --export > target/packages/key.gpg
gpgv --keyring "$tmp/target/packages/key.gpg" target/packages/releases.sha256.sig packaging/releases.sha256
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
chmod -R a+rX target/packages
for image in debian:trixie ubuntu:26.04; do
docker run --rm --network none -v "$tmp/target/packages:/packages:ro" "$image" bash -euc '
    if command -v sqv >/dev/null; then
        sqv --keyring /packages/key.gpg --signature-file /packages/releases.sha256.sig /packages/releases.sha256
    else
        gpgv --keyring /packages/key.gpg /packages/releases.sha256.sig /packages/releases.sha256
    fi
    rm /etc/apt/sources.list.d/*
    # Local file mirrors have an empty hostname in APT.
    sed "s/origin plasmapods.github.io/origin \"\"/" /packages/plasmapods.pref > /etc/apt/preferences.d/fixture.pref
    sources=/etc/apt/sources.list.d/fixture.sources
    sed "s@https://plasmapods.github.io/packages/@file:/packages/@" /packages/plasmapods.sources > "$sources"
    sed -e "s/^$/./" -e "s/^/ /" /packages/repository.asc >> "$sources"
    echo "Package: plasmapods
Version: 0.0.0-1
Architecture: amd64
Maintainer: Test <test@example.org>
Status: install ok installed
Description: Previous version
" >> /var/lib/dpkg/status
    apt-get update --error-on=any
    apt-cache policy | grep -E " -1 file:/packages/apt"
    apt-cache policy plasmapods | grep -E " 500$"
    apt list --upgradable | grep "^plasmapods/"
    cd /tmp
    echo "Package: desktop-fixture
Version: 1
Architecture: amd64
Maintainer: Test <test@example.org>
Status: install ok installed
Description: Desktop fixture
Provides: libdbus-1-3 (= 1.16), plasma-workspace (= 4:6.8), qml6-module-org-kde-kirigami, qml6-module-qtquick-controls, qml6-module-qtquick-layouts, qt6-svg-plugins, bluez, systemd
" >> /var/lib/dpkg/status
    DEBIAN_FRONTEND=noninteractive apt-get -y --no-install-recommends install --only-upgrade plasmapods
    test -x /usr/bin/plasmapods
'
done
# DNF must import the key even when an old repository entry already exists.
docker run --rm --network none -v "$tmp/target/packages:/packages:ro" -e TAG="$tag" -e KEY="$fingerprint" fedora:45 bash -euc '
    rpmkeys --import /packages/repository.asc
    rpm --justdb -i /packages/plasmapods-desktop*.rpm
    rpmkeys --delete "$KEY"
    cd /tmp
    mkdir scripts packaging target
    sed "s@/dev/tty@/tmp/answer@g; s@>\&3@>\&2@g" /packages/install-native > scripts/install-native
    sed "s@https://plasmapods.github.io/packages/@file:///packages/@" /packages/plasmapods.repo > packaging/plasmapods.repo
    cp /packages/repository.asc packaging/
    echo fixture > target/native.sha256
    echo y > answer
    printf "[plasmapods]\nname=Existing\nenabled=0\nbaseurl=file:///unused/\n" > /etc/yum.repos.d/previous.repo
    sudo() {
        shift
        if [[ $1 == --repofrompath=* ]]; then
            dnf -y --repo plasmapods-install "$@" || return 1
            rm /etc/yum.repos.d/previous.repo
            cp packaging/plasmapods.repo /etc/yum.repos.d/plasmapods.repo
            cp packaging/repository.asc /etc/pki/rpm-gpg/RPM-GPG-KEY-plasmapods
        else
            dnf -y "$@"
        fi
    }
    rpm() { echo 6.8.4; }
    curl() { cat /packages/version; }
    systemctl() { true; }
    export -f sudo rpm curl systemctl
    bash scripts/install-native auto "$TAG"
    rpmkeys --list | grep -i "$KEY"
    dnf --repo=plasmapods --refresh --setopt=plasmapods.skip_if_unavailable=0 makecache </dev/null
    test -x /usr/bin/plasmapods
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
scripts/publish-packages --publish
git clone -q site.git pages
grep -Fx "$tag" pages/docs/packages/version
scripts/check-published-packages
rm pages/docs/packages/apt/*.deb
if scripts/check-published-packages; then exit 1; fi
git -C pages restore docs
echo broken >> pages/docs/packages/rpm/*.rpm
if scripts/check-published-packages; then exit 1; fi
git -C pages restore docs
: > packaging/releases.sha256
scripts/publish-packages --publish
if scripts/check-published-packages; then exit 1; fi
git -C pages pull -q --ff-only
scripts/check-published-packages
gpgv --keyring "$tmp/target/packages/key.gpg" pages/docs/packages/releases.sha256.sig packaging/releases.sha256
test -f pages/docs/index.html
cd pages/docs/packages
test ! -s apt/Packages
test -s apt/InRelease
test -s rpm/repodata/repomd.xml.asc
test -z "$(find . -name '*.rpm' -o -name '*.deb')"
grep -Fx paused version
# The withdrawn index is empty. A failed download must still fail verification.
rm apt/Packages
cd "$tmp"
if scripts/check-published-packages; then exit 1; fi
