#!/bin/sh
# Embedded by the daemon. The control pipe closes even if the daemon crashes.
set -eu
export LC_ALL=C
key=bluetooth.autoswitch-to-headset-profile
setting() { timeout -k 1 2 wpctl settings "$key" "$@" </dev/null; }

# Serialize cleanup against a new request. Keep the helper alive through
# systemd's group SIGTERM until the daemon closes its end of the pipe.
trap '' HUP INT TERM PIPE
exec 9>>"${XDG_RUNTIME_DIR:?}/plasmapods-autoswitch.lock"
flock -w 4 9
# Leave an existing opt-out alone without polling for a loopback WirePlumber omits.
current=$(setting)
case "$current" in
    "Value: false"|"Value: false (Saved: "*")")
        printf 'ready\n'
        exit 0
        ;;
    "Value: true"|"Value: true (Saved: "*")") ;;
    *) exit 1 ;;
esac
printf 'locked\n'
read -r action && [ "$action" = pause ] || exit 0
initial=$(setting)
case "$initial" in
    "Value: true"|"Value: true (Saved: "*")")
        expected="Value: false${initial#Value: true}"
        restore() {
            if [ "$(setting)" = "$expected" ]; then
                setting true >/dev/null
            fi
        }
        trap restore EXIT
        setting false >/dev/null
        [ "$(setting)" = "$expected" ]
        ;;
    "Value: false"|"Value: false (Saved: "*")") ;;
    *) exit 1 ;;
esac
printf 'ready\n'
read -r end || :
