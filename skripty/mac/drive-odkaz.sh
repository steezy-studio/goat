#!/bin/zsh
# =============================================================================
#  Drive odkaz (macOS)
#  Vezme odkaz na Google Drive ze schránky (nebo z argumentu) a ukáže soubor
#  ve Finderu – v disku, který vytváří aplikace Google Drive for desktop.
#
#  Odkaz se převádí na cestu přes lokální databázi Drive for desktop
#  (~/Library/Application Support/Google/DriveFS/<účet>/metadata_sqlite_db),
#  takže to funguje offline a bez přihlašování.
#
#  Použití:
#     drive-odkaz.sh                 # vezme odkaz ze schránky
#     drive-odkaz.sh "<odkaz>"       # odkaz jako argument
#     drive-odkaz.sh --debug "<odkaz>"   # vypíše, co se děje (pro ladění)
#
#  Proměnné prostředí (nepovinné):
#     DRIVE_ODKAZ_ROOTS   kořeny disku oddělené dvojtečkou, když je nenajde sám
#     DRIVE_ODKAZ_DBS     cesty k databázím oddělené dvojtečkou (pro testy)
#     DRIVE_ODKAZ_DRYRUN  1 = nic neotvírat, jen vypsat výsledek (pro testy)
# =============================================================================

setopt EXTENDED_GLOB NULL_GLOB
export LC_ALL=${LC_ALL:-en_US.UTF-8}

APP_NAME="Drive odkaz"
SQLITE=${DRIVE_ODKAZ_SQLITE:-/usr/bin/sqlite3}
[[ -x $SQLITE ]] || SQLITE=sqlite3
DRYRUN=${DRIVE_ODKAZ_DRYRUN:-0}
DEBUG=0
TMPDIR_DO=""

if [[ $1 == --debug ]]; then DEBUG=1; shift; fi

dbg() { (( DEBUG )) && print -ru2 -- "[debug] $*"; }

cleanup() { [[ -n $TMPDIR_DO && -d $TMPDIR_DO ]] && rm -rf -- "$TMPDIR_DO"; }
trap cleanup EXIT

notify() {
  if [[ $DRYRUN == 1 ]] || (( DEBUG )); then
    print -r -- "OZNAMENI: $1"
  fi
  [[ $DRYRUN == 1 ]] && return
  /usr/bin/osascript -e 'on run argv' \
    -e 'display notification (item 1 of argv) with title (item 2 of argv)' \
    -e 'end run' -- "$1" "$APP_NAME" >/dev/null 2>&1
}

# ---------------------------------------------------------------- 1) odkaz → ID
input=${1-}
from_clipboard=0
if [[ -z $input ]]; then
  input=$(/usr/bin/pbpaste 2>/dev/null)
  from_clipboard=1
fi
input=${input//[[:space:]]/}
# Odkazy z přesměrování (google.com/url?q=…) bývají zakódované – rozbalíme je.
integer _i
for (( _i = 0; _i < 3; _i++ )); do
  [[ $input == *%[0-9A-Fa-f][0-9A-Fa-f]* ]] || break
  input=$(printf '%b' "${input//\%/\\x}")
done

file_id=""
if [[ $input =~ '(/d/|/folders/|[?&]id=)([A-Za-z0-9_-]{10,})' ]]; then
  file_id=${match[2]}
elif [[ $input =~ '^[A-Za-z0-9_-]{20,}$' ]]; then
  file_id=$input
fi

if [[ -z $file_id ]]; then
  if (( from_clipboard )); then
    notify "Ve schránce není odkaz na Google Drive."
  else
    notify "Tohle není odkaz na soubor nebo složku v Google Drive."
  fi
  exit 1
fi
dbg "ID: $file_id"

# ------------------------------------------------------- 2) najdi databáze účtů
if [[ -n ${DRIVE_ODKAZ_DBS-} ]]; then
  dbs=( ${(s.:.)DRIVE_ODKAZ_DBS} )
else
  dbs=( "$HOME/Library/Application Support/Google/DriveFS"/<->/metadata_sqlite_db(N.) )
fi
dbg "databáze: ${(j:, :)dbs}"

if (( ! $#dbs )); then
  notify "Nenašla se databáze Google Drive for desktop. Je aplikace nainstalovaná a přihlášená?"
  exit 1
fi

US=$'\x1f'   # oddělovač polí
RS=$'\x1e'   # oddělovač řádků

run_sql() {  # $1 = databáze, $2 = SQL
  local out
  out=$("$SQLITE" -readonly -batch -noheader -separator "$US" -newline "$RS" \
          -cmd '.timeout 1500' "$1" "$2" 2>/dev/null)
  if (( $? != 0 )); then
    # Databáze je zamčená nebo ji nejde otevřít jen pro čtení → přečti kopii.
    [[ -z $TMPDIR_DO ]] && TMPDIR_DO=$(mktemp -d "${TMPDIR:-/tmp}/drive-odkaz.XXXXXX")
    local copy="$TMPDIR_DO/db_${#1}_${1:h:t}"
    if [[ ! -f $copy ]]; then
      cp -- "$1" "$copy" 2>/dev/null || return 1
      [[ -f "$1-wal" ]] && cp -- "$1-wal" "$copy-wal" 2>/dev/null
    fi
    out=$("$SQLITE" -batch -noheader -separator "$US" -newline "$RS" "$copy" "$2" 2>/dev/null) || return 1
  fi
  REPLY=$out
  return 0
}

# SQL: řetězec od položky až po kořen (vrací řádky od kořene k položce).
chain_sql() {  # $1 = podmínka pro výchozí položku (např. id='...')
  print -r -- "WITH RECURSIVE
  target(sid) AS (SELECT stable_id FROM items WHERE $1 LIMIT 1),
  chain(sid, depth) AS (
    SELECT sid, 0 FROM target
    UNION ALL
    SELECT (SELECT parent_stable_id FROM stable_parents
             WHERE item_stable_id = c.sid ORDER BY parent_stable_id LIMIT 1), c.depth + 1
    FROM chain c
    WHERE c.depth < 64 AND EXISTS (SELECT 1 FROM stable_parents WHERE item_stable_id = c.sid)
  )
SELECT c.depth, i.stable_id, IFNULL(i.is_folder,0), IFNULL(i.mime_type,''), IFNULL(i.trashed,0),
       REPLACE(REPLACE(IFNULL(i.local_title,''), char(31), ''), char(30), '')
FROM chain c JOIN items i ON i.stable_id = c.sid
ORDER BY c.depth DESC;"
}

typeset -a titles mimes folders
item_trashed=0

load_chain() {  # $1 = databáze, $2 = podmínka; naplní titles/mimes/folders
  titles=() mimes=() folders=()
  run_sql "$1" "$(chain_sql "$2")" || return 1
  local out=$REPLY row
  [[ -z $out ]] && return 1
  local -a rows=( "${(@ps:\x1e:)out}" ) f
  for row in $rows; do
    [[ -z $row ]] && continue
    f=( "${(@ps:\x1f:)row}" )
    folders+=( "${f[3]}" ); mimes+=( "${f[4]}" ); titles+=( "${f[6]}" )
    item_trashed=${f[5]}
    item_sid=${f[2]}
  done
  (( $#titles ))
}

found_db=""
for db in $dbs; do
  if load_chain "$db" "id = '$file_id'"; then
    found_db=$db
    orig_folder=${folders[-1]}
    # Položka bez rodiče (např. „Sdíleno se mnou“) – zkus zástupce v Mém disku.
    if (( $#titles == 1 )) && run_sql "$db" \
        "SELECT shortcut_stable_id FROM shortcut_details WHERE target_stable_id = $item_sid LIMIT 1;" \
        && [[ -n ${REPLY%%$RS*} ]]; then
      local_sc=${REPLY%%$RS*}
      dbg "položka nemá rodiče, používám zástupce stable_id=$local_sc"
      load_chain "$db" "stable_id = $local_sc"
    fi
    break
  fi
done

if [[ -z $found_db ]]; then
  notify "Soubor z odkazu není v Google Drive na tomhle Macu (může být jen sdílený s tebou, nebo patří jinému účtu)."
  exit 2
fi

dbg "řetězec: ${(j: / :)titles}"
dbg "mime položky: ${mimes[-1]}, složka: ${folders[-1]}, v koši: $item_trashed"

if [[ $item_trashed == 1 ]]; then
  notify "Soubor „${titles[-1]}“ je v koši Google Drive."
  exit 3
fi

if (( $#titles == 1 )); then
  notify "„${titles[1]}“ je jen sdílený s tebou a na disku není. Přidej si ho zástupcem do Mého disku."
  exit 2
fi

# ------------------------------------------------- 3) kořeny disku na tomto Macu
if [[ -n ${DRIVE_ODKAZ_ROOTS-} ]]; then
  bases=( ${(s.:.)DRIVE_ODKAZ_ROOTS} )
else
  bases=( "$HOME/Library/CloudStorage"/GoogleDrive-*(N/) /Volumes/GoogleDrive*(N/) "$HOME/Google Drive"(N/) )
fi
dbg "kořeny: ${(j:, :)bases}"

if (( ! $#bases )); then
  notify "Nenašla se složka Google Drive ve Finderu."
  exit 1
fi

# ------------------------------------------- 4) složení cesty a ověření na disku
google_ext() {
  case $1 in
    application/vnd.google-apps.document)     REPLY=.gdoc ;;
    application/vnd.google-apps.spreadsheet)  REPLY=.gsheet ;;
    application/vnd.google-apps.presentation) REPLY=.gslides ;;
    application/vnd.google-apps.drawing)      REPLY=.gdraw ;;
    application/vnd.google-apps.form)         REPLY=.gform ;;
    application/vnd.google-apps.site)         REPLY=.gsite ;;
    application/vnd.google-apps.map)          REPLY=.gmap ;;
    application/vnd.google-apps.jam)          REPLY=.gjam ;;
    application/vnd.google-apps.script)       REPLY=.gscript ;;
    *) REPLY="" ;;
  esac
}

to_nfc() {  # macOS vrací názvy v NFD – sjednotíme na NFC
  local out
  out=$(print -rn -- "$1" | /usr/bin/iconv -f UTF-8-MAC -t UTF-8 2>/dev/null) && REPLY=$out || REPLY=$1
}

canon() {  # zjednodušený tvar názvu pro volné porovnání
  local s=${(L)1}
  s=${s//[\/\\:\*\?\"<>|]/_}
  s=${s%%[ .]#}
  REPLY=$s
}

# Najde v adresáři $1 položku odpovídající názvu $2 (mime $3) → REPLY = cesta
resolve_child() {
  local dir=$1 title=$2 mime=$3 c
  google_ext "$mime"; local ext=$REPLY
  local -a cands=()
  [[ -n $ext ]] && cands+=( "$title$ext" )
  cands+=( "$title" "${title//\//:}" "${title//\//_}" )
  for c in $cands; do
    if [[ -n $c && -e "$dir/$c" ]]; then REPLY="$dir/$c"; return 0; fi
  done
  # Volné porovnání (velikost písmen, diakritika v NFD, nepovolené znaky)
  local -a names=( "$dir"/*(ND:t) )
  (( $#names )) || return 1
  to_nfc "$title"; canon "$REPLY"; local key=$REPLY
  local n k
  for n in $names; do
    to_nfc "$n"; canon "$REPLY"; k=$REPLY
    if [[ $k == $key ]]; then REPLY="$dir/$n"; return 0; fi
    if [[ $mime == application/vnd.google-apps.* && ${k%.g[a-z]##} == $key ]]; then
      REPLY="$dir/$n"; return 0
    fi
  done
  return 1
}

# Projde řetězec od indexu $2 v kotvě $1 → RES_PATH, RES_COUNT
resolve_from() {
  local cur=$1
  integer i n=0
  for (( i = $2; i <= $#titles; i++ )); do
    if resolve_child "$cur" "${titles[i]}" "${mimes[i]}"; then
      cur=$REPLY; (( n++ ))
    else
      break
    fi
  done
  RES_PATH=$cur; RES_COUNT=$n
}

# Řetězec z databáze začíná virtuálním kořenem a „Můj disk“ / sdíleným diskem,
# ve Finderu jsou názvy kořenových složek přeložené („Můj disk“, „Sdílené disky“).
# Proto zkoušíme přeskočit 0–2 první položky a ukotvit zbytek v kořeni nebo
# v jeho podsložkách. Vyhrává nejdelší úplná shoda.
total=$#titles
found_path=""
best_path="" ; integer best_count=0
integer k max_k=$(( total < 3 ? total : 3 ))
for (( k = 1; k <= max_k; k++ )); do
  integer need=$(( total - k + 1 ))
  for b in $bases; do
    for a in "$b" "$b"/*(N/); do
      resolve_from "$a" $k
      dbg "  kotva ${a:t} od „${titles[k]}“: shoda $RES_COUNT/$need"
      if (( RES_COUNT == need )); then
        found_path=$RES_PATH; break 3
      fi
      if (( RES_COUNT > best_count )); then
        best_count=$RES_COUNT; best_path=$RES_PATH
      fi
    done
  done
done

# ------------------------------------------------------------------ 5) otevření
reveal() {  # $1 = cesta, $2 = 1 když otevřít složku místo označení
  if [[ $DRYRUN == 1 ]]; then
    if [[ $2 == 1 ]]; then print -r -- "OTEVRIT: $1"; else print -r -- "OZNACIT: $1"; fi
    return
  fi
  if [[ $2 == 1 ]]; then /usr/bin/open -- "$1"; else /usr/bin/open -R -- "$1"; fi
}

if [[ -n $found_path ]]; then
  dbg "nalezeno: $found_path"
  if [[ $orig_folder == 1 && -d $found_path && $found_path != *.g[a-z]## ]]; then
    reveal "$found_path" 1
  else
    reveal "$found_path" 0
  fi
  exit 0
fi

if (( best_count > 0 )) && [[ -d $best_path ]]; then
  dbg "částečná shoda: $best_path"
  notify "„${titles[-1]}“ se nepodařilo najít přesně, otevírám nejbližší složku."
  reveal "$best_path" 1
  exit 4
fi

notify "Cestu k „${titles[-1]}“ se nepodařilo dohledat na disku."
exit 4
