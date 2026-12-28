#!/bin/sh
# Starts DopplerPin: asks whether flight logs may be downloaded, then opens the browser.
dir=$(dirname "$(readlink -f "$0")")

# Double-clicked in a file manager there is nowhere to answer and nothing to close, so say what to do instead.
if [ ! -t 0 ] && [ -c /dev/stdin ]; then
  msg="Open a terminal in the DopplerPin folder and run ./start-dopplerpin.sh"
  echo "$msg"
  zenity --info --text="$msg" 2>/dev/null || notify-send DopplerPin "$msg" 2>/dev/null
  exit 1
fi

cat <<'TEXT'

 DopplerPin
 ----------
 Finding where a recording was made needs flight logs. With a rough place, a new date downloads
 about 0.1 to 0.6 GB, more near big cities. Without one it is about 3.5 GB. They are kept in the
 "data" folder next to this file.
 Seeing and fixing curves needs no download.

TEXT
printf 'Allow flight log downloads this time? Type y or n, then Enter [n]: '
read -r answer
case $answer in [Yy]*) allow=true ;; *) allow=false ;; esac

printf '\n Downloads allowed: %s. To change this, press Ctrl+C and start again.\n' "$allow"
printf ' Your browser will open. Keep this terminal open while you use DopplerPin; Ctrl+C stops it.\n\n'
exec "$dir/DopplerPin" serve --open --cache "$dir/data" --allow-download "$allow"
