#!/bin/zsh
# =============================================================================
#  Drive odkaz – most pro rozšíření prohlížeče (Chrome native messaging, macOS)
#  Prohlížeč pošle zprávu {"url":"…"} s délkou ve 4 bajtech, skript spustí
#  drive-odkaz.sh a odpoví {"ok":true|false}.
# =============================================================================

SCRIPT=${DRIVE_ODKAZ_SCRIPT:-"$HOME/Library/Scripts/drive-odkaz.sh"}

n=$(/bin/dd bs=1 count=4 2>/dev/null | /usr/bin/od -An -tu4 | tr -d ' \n')
[[ $n == <-> ]] && (( n > 0 && n < 1048576 )) || exit 1
msg=$(/bin/dd bs=1 count=$n 2>/dev/null)

url=""
if [[ $msg =~ '"url"[[:space:]]*:[[:space:]]*"([^"]*)"' ]]; then
  url=${match[1]//\\\//\/}
fi

code=1
if [[ -n $url ]]; then
  /bin/zsh "$SCRIPT" "$url" </dev/null >/dev/null 2>&1
  code=$?
fi

if (( code == 0 )); then reply='{"ok":true}'; else reply="{\"ok\":false,\"code\":$code}"; fi
len=${#reply}
printf "\\x$(printf %02x $(( len & 255 )))\\x$(printf %02x $(( (len >> 8) & 255 )))\\x00\\x00%s" "$reply"
exit 0
