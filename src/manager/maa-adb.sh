#!/bin/sh
# ModAVD -> Maa. The exporter inserts quoted path and identity constants here.
set -eu
# @binding@
unset ADB_SERVER_SOCKET ANDROID_ADB_SERVER_PORT ANDROID_ADB_SERVER_ADDRESS ANDROID_SERIAL
export ADB_LOCAL_TRANSPORT_MAX_PORT=5554
export PATH=/usr/bin:/bin:/usr/sbin:/sbin

refuse() {
    echo "ModAVD: check the running instance and re-export its Maa connection." >&2
    exit 2
}
meta="$root/mas-avd.json"
[ -f "$meta" ] && [ ! -L "$meta" ] && [ -x "$adb" ] || refuse
[ "$(/usr/bin/stat -f '%d:%i' "$root")" = "$root_id" ] || refuse
[ "$(/usr/bin/stat -f '%d:%i:%z:%Fm' "$adb")" = "$adb_id" ] || refuse

# Manager may rewrite unrelated settings. After such a change check just
# this slot, its port plan and SDK, so normal edits and reboots still work.
if [ "$(/usr/bin/stat -f '%d:%i:%z:%Fm' "$meta")" != "$meta_id" ]; then
    read_field() {
        if value=$(/usr/bin/plutil -extract "$1" raw -o - "$meta" 2>/dev/null); then
            printf '%s' "$value"
        fi
    }
    [ "$(read_field "instances.$slot.createdAt")" = "$created" ] || refuse
    [ "$(read_field "instances.$slot.engine")" = next ] || refuse
    [ "$(read_field portBase)" = "$base_field" ] || refuse
    [ "$(read_field adbServerPort)" = "$private_field" ] || refuse
    [ "$(read_field scriptAdbServerPort)" = "$script_field" ] || refuse
    [ "$(read_field sdkRoot)" = "$sdk_field" ] || refuse
fi

# Use only Manager's local script server and its registered serial. No
# general server control, transport selection, profiles or device scanning.
selected() {
    "$adb" -H 127.0.0.1 -P "$port" -s "$serial" "$@"
}
case "${1-}" in
    version|--version) selected version ;;
    devices)
        [ "$#" -eq 1 ] || { [ "$#" -eq 2 ] && [ "$2" = -l ]; } || refuse
        rows="$(selected "$@")" || refuse
        printf '%s\n' "$rows" | /usr/bin/awk -v s="$serial" 'NR == 1 || $1 == s'
        ;;
    connect)
        [ "$#" -eq 2 ] && [ "$2" = "$serial" ] || refuse
        [ "$(selected get-state)" = device ] || refuse
        echo "already connected to $serial"
        ;;
    -s)
        [ "$#" -ge 3 ] && [ "$2" = "$serial" ] || refuse
        shift 2
        case "$1" in
            get-state|get-serialno|shell|exec-out|push|pull|wait-for-device)
                exec "$adb" -H 127.0.0.1 -P "$port" -s "$serial" "$@" ;;
            *) refuse ;;
        esac
        ;;
    *) refuse ;;
esac
