#!/bin/bash
# These variables are consumed by the scripts that source this file.
# shellcheck disable=SC2034
# Keep existing x86-64 download and repository URLs valid for installed clients.
set_architecture() {
    case $1 in
        x86_64) deb_arch=amd64; repo_prefix= ;;
        aarch64) deb_arch=arm64; repo_prefix=aarch64/ ;;
        *) return 1 ;;
    esac
    machine=$1
}

detect_architecture() {
    [[ $(uname -s) == Linux && $(getconf LONG_BIT) == 64 ]] && set_architecture "$(uname -m)"
}

# The release assembler and the signed repository publisher require the same six files.
set_package_names() {
    local version=$1 name
    native_files=()
    for name in plasmapods plasmapods-service; do
        native_files+=("${name}_${version/-/.}-1_$deb_arch.deb"
                   "$name-${version/-/.}-1.$machine.rpm"
                   "$name-${version/-/}-1-$machine.pkg.tar.zst")
    done
}
