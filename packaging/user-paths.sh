#!/bin/bash
# Shared by scripts/install and scripts/uninstall. Check every destination before changing any.
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
config=${XDG_CONFIG_HOME:-"$HOME/.config"}
id=io.github.Lucenx9.PlasmaPods
bin="$HOME/.local/bin"
dest="$data/plasma/plasmoids/$id"
unit="$config/systemd/user/plasmapods.service"
update_unit="$config/systemd/user/plasmapods-update.service"
timer="$config/systemd/user/plasmapods-update.timer"
service_metadata="$data/plasmapods-service.json"
update_key="$data/plasmapods-update.gpg"
shortcut="$data/kglobalaccel/$id.desktop"

unsafe() {
    echo "Unsafe PlasmaPods destination: $1" >&2
    exit 1
}
for path in "$HOME" "$config" "$data"; do
    [[ $path == /* && $path =~ [^/] && "$path/" != */../* ]] || unsafe "$path"
    ancestor=$path
    while [[ -n $ancestor ]]; do
        if [[ -L $ancestor ]]; then
            # Atomic desktops put /home in /var. Never follow a user-level alias.
            [[ $ancestor == /home && -d /var/home && ! -L /var && ! -L /var/home &&
                /home -ef /var/home ]] || unsafe "$ancestor"
        fi
        ancestor=${ancestor%/*}
    done
done
for path in "$HOME/.local" "$bin" "$config" "$config/systemd" "$config/systemd/user" \
    "$data" "$data/kglobalaccel" "$data/plasma" "$data/plasma/plasmoids" "$dest"; do
    [[ ! -L "$path" && ( ! -e "$path" || -d "$path" ) ]] || unsafe "$path"
done
for path in "$bin"/plasmapods{,-cli,-update} "$unit" "$update_unit" "$timer" "$update_key" "$service_metadata" "$shortcut"; do
    [[ ! -L "$path" && ( ! -e "$path" || -f "$path" ) ]] || unsafe "$path"
done
# Only replace/remove a widget directory belonging to PlasmaPods.
if [[ -d "$dest" ]]; then
    [[ -f "$dest/metadata.json" && ! -L "$dest/metadata.json" ]] || unsafe "$dest"
    grep -Fq "\"$id\"" "$dest/metadata.json" || unsafe "$dest"
fi

remove_folders() {
    local folder
    for folder; do
        if [[ -d $folder && ! -L $folder ]]; then rm -rf -- "$folder"; fi
    done
}

# Serialize manual installs, scheduled updates and removal without a stale lock file.
lock_installation() {
    exec 9<"${unit%/*}"
    flock -n 9 || { echo "Another installation is in progress." >&2; exit 1; }
    # A killed installation cannot remove its staging folders. See stage_file in scripts/install.
    remove_folders {"$bin","${unit%/*}","$data","${shortcut%/*}","${dest%/*}"}/.plasmapods.????????
}
