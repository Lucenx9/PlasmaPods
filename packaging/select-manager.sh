#!/bin/bash
config=${XDG_CONFIG_HOME:-$HOME/.config}/systemd/user
widget=${XDG_DATA_HOME:-$HOME/.local/share}/plasma/plasmoids/io.github.Lucenx9.PlasmaPods

select_manager() {
    [[ ! -e $config/plasmapods.service && ! -e $config/plasmapods-update.service &&
        ! -e $widget && ! -e $HOME/.local/bin/plasmapods && ! -e /run/ostree-booted && -r /etc/os-release ]] || return 0
    # shellcheck source=/dev/null
    . /etc/os-release
    case ${ID:-} in
        arch|archarm|cachyos|endeavouros|garuda|manjaro|manjaro-arm)
            for tool in pacman pacman-conf pacman-key gpg gpgv; do
                command -v "$tool" >/dev/null || return 0
            done
            pacman -T 'plasma-workspace>=6.3' 'glibc>=2.39' >/dev/null 2>&1 || return 0
            echo pacman
            return 0 ;;
        debian|ubuntu)
            command -v apt-get >/dev/null || return 0
            status=$(dpkg-query -W -f='${db:Status-Status} ${Version}' plasma-workspace 2>/dev/null) || return 0
            [[ $status == "installed "* ]] || return 0
            plasma=${status#installed }
            manager=apt ;;
        fedora|fedora-asahi-remix)
            command -v dnf >/dev/null || return 0
            plasma=$(rpm -q --qf '%{VERSION}' plasma-workspace) || return 0
            manager=dnf ;;
        *) return 0 ;;
    esac
    if printf '%s\n' 6.3 "${plasma#*:}" | sort -VC; then echo "$manager"; fi
}
