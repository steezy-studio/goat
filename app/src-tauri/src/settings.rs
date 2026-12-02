//! Uživatelské nastavení (JSON v systémové složce s nastavením).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Zkratka, která otevře okno (prázdné = vypnuto).
    pub hotkey_window: String,
    /// Zkratka, která rovnou otevře umístění odkazu ze schránky (prázdné = vypnuto).
    pub hotkey_reveal: String,
    /// Spouštět po přihlášení.
    pub autostart: bool,
    /// Předvyplnit odkaz ze schránky při otevření okna.
    pub prefill: bool,
}

impl Default for Settings {
    fn default() -> Self {
        #[cfg(target_os = "macos")]
        let (w, r) = ("Control+Alt+Super+Space", "Control+Alt+Super+KeyD");
        #[cfg(not(target_os = "macos"))]
        let (w, r) = ("Control+Alt+Shift+Space", "Control+Alt+Shift+KeyD");
        Settings {
            hotkey_window: w.into(),
            hotkey_reveal: r.into(),
            autostart: true,
            prefill: true,
        }
    }
}

fn path() -> Option<PathBuf> {
    dirs::config_dir().map(|d| d.join("studio.steezy.driveodkaz").join("settings.json"))
}

/// Načte nastavení. Druhá hodnota říká, jestli jde o úplně první spuštění.
pub fn load() -> (Settings, bool) {
    let Some(p) = path() else { return (Settings::default(), true) };
    match std::fs::read_to_string(&p) {
        Ok(s) => (serde_json::from_str(&s).unwrap_or_default(), false),
        Err(_) => (Settings::default(), true),
    }
}

pub fn save(s: &Settings) -> Result<(), String> {
    let p = path().ok_or("Nenašla se složka pro nastavení.")?;
    if let Some(dir) = p.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let json = serde_json::to_string_pretty(s).map_err(|e| e.to_string())?;
    std::fs::write(&p, json).map_err(|e| e.to_string())
}
