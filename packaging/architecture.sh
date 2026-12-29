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
