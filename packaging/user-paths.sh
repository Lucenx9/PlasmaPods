#!/bin/bash
# Shared by scripts/install and scripts/uninstall. Check every destination before changing any.
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
config=${XDG_CONFIG_HOME:-"$HOME/.config"}
id=io.github.Lucenx9.PlasmaPods
bin="$HOME/.local/bin"
dest="$data/plasma/plasmoids/$id"
unit="$config/systemd/user/plasmapods.service"
shortcut="$data/kglobalaccel/$id.desktop"

unsafe() {
    echo "Unsafe PlasmaPods destination: $1" >&2
    exit 1
}
for path in "$HOME" "$config" "$data"; do
    [[ $path == /* && $path =~ [^/] && "$path/" != */../* ]] || unsafe "$path"
    ancestor=$path
    while [[ -n $ancestor ]]; do
        [[ ! -L "$ancestor" ]] || unsafe "$ancestor"
        ancestor=${ancestor%/*}
    done
done
for path in "$HOME/.local" "$bin" "$config" "$config/systemd" "$config/systemd/user" \
    "$data" "$data/kglobalaccel" "$data/plasma" "$data/plasma/plasmoids" "$dest"; do
    [[ ! -L "$path" && ( ! -e "$path" || -d "$path" ) ]] || unsafe "$path"
done
for path in "$bin"/plasmapods{,-cli} "$unit" "$shortcut"; do
    [[ ! -L "$path" && ( ! -e "$path" || -f "$path" ) ]] || unsafe "$path"
done
# Only replace/remove a widget directory belonging to PlasmaPods.
if [[ -d "$dest" ]]; then
    [[ -f "$dest/metadata.json" && ! -L "$dest/metadata.json" ]] || unsafe "$dest"
    grep -Fq "\"$id\"" "$dest/metadata.json" || unsafe "$dest"
fi
