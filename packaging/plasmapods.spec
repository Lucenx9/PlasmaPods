Name: %{plasmapods_name}
%if "%{name}" == "plasmapods"
Conflicts: plasmapods-service
%else
Conflicts: plasmapods
%endif
Version: %{plasmapods_version}
Release: 1
Summary: AirPods controls for KDE Plasma 6
License: AGPL-3.0-only
URL: https://github.com/Lucenx9/PlasmaPods
ExclusiveArch: x86_64 aarch64
Requires: plasma-workspace >= 6.3, kf6-kirigami, qt6-qtdeclarative, qt6-qtsvg, bluez, systemd
Recommends: /usr/bin/pactl, /usr/bin/notify-send

%description
User service and CLI for battery levels and listening modes.

%install
mkdir -p "%{buildroot}"
cp -a "%{_topdir}/debian/plasmapods/usr" "%{buildroot}/"

install -Dm644 "%{_sourcedir}/repository.asc" "%{buildroot}/etc/pki/rpm-gpg/RPM-GPG-KEY-plasmapods"
install -Dm644 "%{_sourcedir}/plasmapods.repo" "%{buildroot}/etc/yum.repos.d/plasmapods.repo"

%files
%config(noreplace) /etc/yum.repos.d/plasmapods.repo
/etc/pki/rpm-gpg/RPM-GPG-KEY-plasmapods
/usr/bin/plasmapods
/usr/bin/plasmapods-cli
/usr/lib/systemd/user/plasmapods.service
/usr/share/kglobalaccel/io.github.Lucenx9.PlasmaPods.desktop
%if "%{name}" == "plasmapods"
/usr/share/plasma/plasmoids/io.github.Lucenx9.PlasmaPods
%endif
%license /usr/share/licenses/plasmapods
