#!/bin/sh
# Packs a built program as DopplerPin-Linux.tar.gz. usage: tools/linux/build.sh <program> <out folder>
set -eu
[ $# -eq 2 ] || { sed -n '2s/^# *//p' "$0" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
mkdir -p "$2/DopplerPin"
install -m 755 "$1" "$2/DopplerPin/DopplerPin"
install -m 755 "$here/start-dopplerpin.sh" "$2/DopplerPin/"
install -m 644 "$here/README.txt" "$here/../../LICENSE" "$2/DopplerPin/"
tar -C "$2" --owner=0 --group=0 -czf "$2/DopplerPin-Linux.tar.gz" DopplerPin
