# GOAT

**GOAT** je malá aplikace v liště, která odkaz na Google Drive otevře přímo ve **Finderu** nebo v **Průzkumníku**. Funguje to podobně jako „Zobrazit ve Finderu“ u Dropboxu.

- Klikneš na ikonu v liště nebo stiskneš zkratku a uprostřed obrazovky se objeví okno s řádkem pro odkaz.
- Pod odkazem hned uvidíš, kde soubor na disku je, třeba `Můj disk › Klienti › Ajala › Nabídka.pdf`.
- Enter nebo **Otevřít umístění** otevře složku a soubor v ní označí.
- Pokud je ve schránce odkaz na Drive, okno ho rovnou předvyplní.
- V **nastavení** (ozubené kolo) si nastavíš dvě klávesové zkratky: jednu pro otevření okna a druhou, která rovnou otevře umístění odkazu ze schránky. Zapneš tam taky spouštění po přihlášení.
- **Pravý klik na odkaz** v Chrome, Edgi, Brave nebo Arcu přidá položku „Zobrazit ve Finderu / v Průzkumníku“. Na Macu se GOAT sám přidá i do nabídky Služby, takže pravý klik funguje i v Safari a dalších aplikacích.

Výchozí zkratky:

| | Mac | Windows |
|---|---|---|
| Otevřít okno | ⌃⌥⌘ Mezerník | Ctrl+Alt+Shift+Mezerník |
| Otevřít umístění ze schránky | ⌃⌥⌘D | Ctrl+Alt+Shift+D |

Aplikace potřebuje nainstalovaný a přihlášený **Google Drive for desktop**. Odkaz převádí na cestu přes jeho lokální databázi, takže funguje offline a bez přihlašování.

## Instalace

Nejnovější verze je v sekci **[Releases](../../releases/latest)**.

### Mac
1. Stáhni `GOAT_…_universal.dmg`, otevři ho a přetáhni aplikaci do **Aplikací**.
2. Aplikace není podepsaná u Applu, takže ji macOS napoprvé zablokuje. Spusť ji jednou, pak otevři **Nastavení systému → Soukromí a zabezpečení** a klikni na **Přesto otevřít**.
   Pokud macOS hlásí, že je aplikace „poškozená“, spusť v Terminálu:
   `xattr -cr "/Applications/GOAT.app"`
3. Při prvním otevření souboru se macOS zeptá na přístup ke složce Google Drive. Povol ho.

### Přechod z verze 3.0 (Drive odkaz)
Aplikace se od verze 3.1 jmenuje GOAT. Starou aplikaci „Drive odkaz“ odinstaluj: na Macu ji smaž z Aplikací, na Windows v Nastavení → Aplikace. Nastavení zkratek zůstane zachované. Rozšíření prohlížeče stačí znovu načíst (tlačítko ↻ na stránce s rozšířeními).

### Windows
1. Stáhni `GOAT_…_x64-setup.exe` a spusť ho. Pokud se objeví SmartScreen, zvol Další informace → Přesto spustit.
2. Pokud máš starší skriptovou verzi (2.x), odinstaluj ji přes `Odinstalovat.cmd`, jinak by se zkratka Ctrl+Alt+Shift+D spouštěla dvakrát.

### Rozšíření do prohlížeče (pravý klik)
1. Z Releases stáhni `goat-rozsireni.zip` a rozbal ho do složky, kterou nebudeš mazat (třeba do Dokumentů).
2. Otevři `chrome://extensions` (Edge: `edge://extensions`, Arc: `arc://extensions`) a zapni **Režim pro vývojáře**.
3. Klikni na **Načíst rozbalené** a vyber rozbalenou složku `rozsireni`.

Propojení s aplikací se nastaví samo, když aplikace aspoň jednou běží. Pokud se na ikoně rozšíření objeví červený vykřičník, spusť aplikaci a restartuj prohlížeč.

### Mac: pravý klik kdekoli (Služby)
GOAT se při instalaci sám přidá do nabídky **Služby**. V libovolné aplikaci (Safari, Slack, Mail, Poznámky…) označ odkaz nebo na něj klikni pravým tlačítkem a zvol **Služby → GOAT: Zobrazit ve Finderu**. V Safari funguje pravý klik přímo na odkaz.

Pokud se položka po instalaci neukáže, spusť GOAT jednou ručně, případně ji zapni v **Nastavení systému → Klávesnice → Klávesové zkratky → Služby → Text**. Tam jí můžeš přiřadit i vlastní klávesovou zkratku.

## Co se stane v jednotlivých situacích

| Situace | Výsledek |
|---|---|
| Soubor | Otevře se složka a soubor je v ní označený. |
| Složka | Otevře se přímo ta složka. |
| Google Dokument, Tabulka nebo Prezentace | Označí se zástupný soubor `.gdoc`, `.gsheet` nebo `.gslides`. |
| Sdílený disk | Funguje stejně jako v Mém disku. |
| Odkaz z Gmailu (`google.com/url?q=…`) | Rozbalí se a funguje normálně. |
| Jen „Sdíleno se mnou“ | Na disku není, okno to napíše. Přidej si ho zástupcem do Mého disku. |
| V koši | Okno to napíše. |
| Soubor se nenajde přesně | Otevře se nejbližší složka, která existuje. |

## Pro vývojáře

```
app/            aplikace (Tauri 2: Rust + HTML/CSS/JS)
  src-tauri/    Rust – převod odkazu na cestu, lišta, zkratky, most pro prohlížeč
  ui/           okno (index.html, style.css, app.js)
rozsireni/      rozšíření pro Chrome/Edge/Brave/Arc
skripty/        starší verze 2.x bez aplikace (zsh / PowerShell)
```

- Testy: `cd app/src-tauri && cargo test`. Testují převod odkazů na napodobené databázi Drive.
- Lokální spuštění: `cd app && npm install && npm run tauri dev`.
- **Vydání nové verze:** zvyš verzi v `app/src-tauri/tauri.conf.json` (a v `Cargo.toml`), pushni na `main` a na GitHubu vytvoř nové vydání (Releases → Draft a new release → značka např. `v3.2.1` → Publish). Sestavení se po zveřejnění spustí samo, někdy až po několika minutách. Instalátory pro Mac i Windows a rozšíření se za asi 15–20 minut přiloží k vydání. Kdyby se nespustilo, v Actions → Sestavení → **Run workflow** zadej stejnou značku. Každý push na `main` navíc sestaví instalátory jako artefakty ke stažení v záložce Actions.

Aplikace čte nezdokumentovanou databázi Drive for desktop (`DriveFS/<účet>/metadata_sqlite_db`, tabulky `items` a `stable_parents`). Pokud ji Google v některé aktualizaci změní, bude potřeba upravit `app/src-tauri/src/resolve.rs`.
