# 🐐 GOAT
**Google Open Access Tool**

Stop opening Google Drive links in slow browser tabs. **GOAT** takes a Google Drive link and opens the file or folder it points to directly in **Finder** (macOS) or **File Explorer** (Windows), right inside your local Google Drive.

---

## ✨ Why GOAT?

Clicking a Google Drive link in Slack, Notion or an email usually takes you through a sluggish web interface, even when Google Drive is already on your computer.

GOAT connects those web links to your local file system:

* **Instant native access:** opens folders, and highlights files, directly in Finder or File Explorer.
* **Zero browser bloat:** no more waiting for heavy web previews just to find out where a file lives.
* **See the path before you open it:** paste a link and GOAT shows its location, e.g. `My Drive › Clients › Ajala › Quote.pdf`.
* **Works offline, no sign-in:** reads the local data of Google Drive for desktop. No Google account access or API keys needed.
* **Lightweight and quiet:** a ~3–7 MB app that sits in your menu bar or system tray.

## 🚀 How to use it

| | |
|---|---|
| **Quick window** | Click the goat in the menu bar / tray, or press the shortcut. If a Drive link is in your clipboard, it's already filled in. Press Enter to open it. |
| **Straight from the clipboard** | Copy a link and press the second shortcut. The folder opens with no window at all. |
| **Right-click in the browser** | Right-click a Drive link in Chrome, Edge, Brave or Arc → *Zobrazit ve Finderu / v Průzkumníku* (Show in Finder / Explorer). |
| **Right-click anywhere on Mac** | Select or right-click a link in any app (Safari, Slack, Mail…) → *Services → GOAT: Zobrazit ve Finderu*. |

Default shortcuts. You can change both in Settings (⚙):

| | macOS | Windows |
|---|---|---|
| Open the GOAT window | ⌃⌥⌘ Space | Ctrl+Alt+Shift+Space |
| Open the clipboard link directly | ⌃⌥⌘ D | Ctrl+Alt+Shift+D |

What GOAT handles:

- Files, folders, Google Docs/Sheets/Slides (`.gdoc`, `.gsheet`, `.gslides`), Shared drives
- Links wrapped by Gmail (`google.com/url?q=…`)
- Files that are only *Shared with me* or in the trash. GOAT tells you why they can't be opened.
- If the exact file can't be found on disk, GOAT opens the closest existing folder.

> The app interface is in Czech: it was built for the [Steezy Studio](https://steezy.studio) team.

## 📦 Installation

Requires **[Google Drive for desktop](https://www.google.com/drive/download/)**, installed and signed in.

Download the latest version from **[Releases](../../releases/latest)**.

### macOS
1. Download `GOAT_…_universal.dmg` (Apple Silicon and Intel) and drag **GOAT** to Applications.
2. The app isn't notarized by Apple, so macOS blocks it the first time. Open it once, then go to **System Settings → Privacy & Security → Open Anyway**.
   If macOS says the app is "damaged", run `xattr -cr /Applications/GOAT.app` in Terminal.
3. Allow access to the Google Drive folder when macOS asks.

### Windows
1. Download `GOAT_…_x64-setup.exe` and run it. If SmartScreen appears: *More info → Run anyway*.
2. Upgrading from *Drive odkaz* (3.0 or the 2.x scripts)? Uninstall it first. Your shortcut settings are kept.

### Browser extension (right-click on links)
1. Download `goat-rozsireni.zip` from Releases and unzip it somewhere permanent.
2. Open `chrome://extensions` (Edge: `edge://extensions`, Arc: `arc://extensions`) and turn on **Developer mode**.
3. Click **Load unpacked** and pick the unzipped `rozsireni` folder.

GOAT connects to the extension automatically once the app has run at least once. A red "!" on the extension icon means the app isn't installed or running.

## 🛠 How it works

Every Drive link contains the file's ID. GOAT looks that ID up in the local metadata database of Google Drive for desktop (`DriveFS/<account>/metadata_sqlite_db`). It walks the parent folders up to My Drive or a Shared drive, then finds that path on the mounted drive (`~/Library/CloudStorage/GoogleDrive-…` on macOS, the `G:` drive on Windows). Folder names are matched against the real disk, so localized root names such as *My Drive* / *Můj disk* work without any configuration.

This database format is not officially documented. If a future Drive for desktop update changes it, `app/src-tauri/src/resolve.rs` will need an update.

## 👩‍💻 Development

```
app/            the app (Tauri 2: Rust + HTML/CSS/JS)
  src-tauri/    Rust: link → path, tray, shortcuts, browser bridge, macOS Services
  ui/           the window (index.html, style.css, app.js)
rozsireni/      Chromium extension (Chrome, Edge, Brave, Arc)
skripty/        legacy 2.x version without the app (zsh / PowerShell)
```

- **Tests:** `cd app/src-tauri && cargo test`. Link resolution is tested against a mock Drive database.
- **Run locally:** `cd app && npm install && npm run tauri dev`
- **Release:** bump the version in `app/src-tauri/tauri.conf.json` and `Cargo.toml`, push to `main`, then publish a new GitHub release with a tag like `v3.2.1`. GitHub Actions builds the macOS and Windows installers and attaches them to the release in about 15–20 minutes. If the build doesn't start, run *Actions → Sestavení → Run workflow* with the same tag. Every push to `main` also builds installers as downloadable workflow artifacts.

---

Made with 🐐 by [Steezy Studio](https://steezy.studio).
