#!/bin/zsh
# Instalace „Drive odkaz“ pro macOS
setopt NULL_GLOB
cd "${0:A:h}" || exit 1

HOST_NAME=studio.steezy.drive_odkaz
EXT_ID=cjmehkejbhccdplfenoimgnkihioblbg
APPDIR="$HOME/Library/Application Support/Drive odkaz"
SCRIPT="$HOME/Library/Scripts/drive-odkaz.sh"
HOSTSCRIPT="$APPDIR/drive-odkaz-host.sh"
EXTDIR="$APPDIR/rozsireni"

# 1) skripty
mkdir -p "$HOME/Library/Scripts" "$APPDIR"
cp -f drive-odkaz.sh "$SCRIPT" || { echo "Kopírování selhalo."; exit 1; }
cp -f drive-odkaz-host.sh "$HOSTSCRIPT" || { echo "Kopírování selhalo."; exit 1; }
chmod +x "$SCRIPT" "$HOSTSCRIPT"
xattr -d com.apple.quarantine "$SCRIPT" "$HOSTSCRIPT" 2>/dev/null

# 2) rozšíření prohlížeče
[[ -d $EXTDIR ]] && rm -rf -- "$EXTDIR"
cp -R ../rozsireni "$EXTDIR"
xattr -dr com.apple.quarantine "$EXTDIR" 2>/dev/null

# 3) most pro prohlížeče (native messaging) – jen pro nainstalované prohlížeče
manifest=$(cat <<EOF
{
  "name": "$HOST_NAME",
  "description": "Drive odkaz",
  "path": "$HOSTSCRIPT",
  "type": "stdio",
  "allowed_origins": ["chrome-extension://$EXT_ID/"]
}
EOF
)
registered=()
for b in "Google/Chrome" "Microsoft Edge" "BraveSoftware/Brave-Browser" "Arc/User Data" "Chromium" "Vivaldi"; do
  base="$HOME/Library/Application Support/$b"
  if [[ -d $base ]]; then
    mkdir -p "$base/NativeMessagingHosts"
    print -r -- "$manifest" > "$base/NativeMessagingHosts/$HOST_NAME.json"
    registered+=( "${b%%/*}" )
  fi
done

if ! ls "$HOME/Library/Application Support/Google/DriveFS"/<->(N/) >/dev/null 2>&1; then
  echo "Pozor: nenašla se data Google Drive for desktop. Nainstaluj a přihlas Drive for desktop."
fi

echo ""
echo "Nainstalováno. Most pro prohlížeče: ${(j:, :)registered:-žádný podporovaný prohlížeč nenalezen}"
echo ""
echo "──── Krok 1: rozšíření prohlížeče (pravý klik na odkaz) ────"
print -rn -- "$EXTDIR" | pbcopy
cat <<EOF
  1. Otevři v Chrome chrome://extensions (Edge: edge://extensions, Arc: arc://extensions).
  2. Zapni „Režim pro vývojáře“.
  3. Klikni na „Načíst rozbalené“, stiskni ⌘⇧G, vlož cestu (⌘V) a potvrď:
     $EXTDIR
     (cesta je teď ve schránce)
EOF
echo ""
read -s -k 1 "?Až budeš hotový, stiskni libovolnou klávesu…"
echo ""
echo ""
echo "──── Krok 2: zkratka a Služby (pravý klik mimo prohlížeč) ────"
cmd="\"$SCRIPT\" \"\$1\""
print -rn -- "$cmd" | pbcopy
cat <<EOF
  V aplikaci Zkratky (otevírá se sama):
  1. Nastavení → Pokročilé → zapni „Povolit spouštění skriptů“.
  2. Vytvoř zkratku „Drive odkaz“ (nebo uprav tu, kterou už máš).
  3. Přidej akci „Spustit skript shellu“, vlož do ní (⌘V):
       $cmd
     a u „Předat vstup“ zvol „jako argumenty“, vstup = „Vstup zkratky“.
  4. V panelu ⓘ (Podrobnosti):
       • zapni „Použít jako rychlou akci“ → „Nabídka Služby“,
         přijímá „URL adresy“ a „Text“; když není vstup → „Pokračovat“
       • „Přidat klávesovou zkratku“ → ⌃⌥⌘D

  Pak funguje:
    • pravý klik na odkaz v Chrome/Edge/Arc → „Zobrazit ve Finderu“
    • kdekoli jinde: označ odkaz → pravý klik → Služby → Drive odkaz
    • zkopíruj odkaz a stiskni ⌃⌥⌘D
EOF
echo ""
open -a Shortcuts
