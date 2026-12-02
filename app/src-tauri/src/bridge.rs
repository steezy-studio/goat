//! Propojení s rozšířením prohlížeče (Chrome native messaging) a režim bez okna.
//!
//! Prohlížeč spustí tuto aplikaci s parametrem `chrome-extension://…/`, pošle
//! zprávu `{"url": "…"}` (4 bajty délky + JSON) a čeká na odpověď ve stejném tvaru.

use crate::{platform, resolve};
use std::io::{Read, Write};
use std::path::Path;

pub const HOST_NAME: &str = "studio.steezy.drive_odkaz";
pub const EXTENSION_ID: &str = "cjmehkejbhccdplfenoimgnkihioblbg";

/// Vyřeší odkaz a otevře ho. Při neúspěchu vrátí hlášku pro uživatele.
pub fn open_link(link: &str) -> Result<resolve::Resolution, resolve::Resolution> {
    let r = resolve::resolve(link);
    if r.can_open() {
        let path = r.path.clone().unwrap();
        match platform::reveal(Path::new(&path), r.is_folder) {
            Ok(()) => Ok(r),
            Err(e) => {
                let mut r = r;
                r.message = format!("Nepodařilo se otevřít: {e}");
                Err(r)
            }
        }
    } else {
        Err(r)
    }
}

/// Režim „native messaging host“ – běží bez okna, jedna zpráva a konec.
pub fn run_host() {
    let mut stdin = std::io::stdin();
    let mut len = [0u8; 4];
    if stdin.read_exact(&mut len).is_err() {
        return;
    }
    let n = u32::from_le_bytes(len) as usize;
    if n == 0 || n > 1024 * 1024 {
        return;
    }
    let mut buf = vec![0u8; n];
    if stdin.read_exact(&mut buf).is_err() {
        return;
    }
    let url = serde_json::from_slice::<serde_json::Value>(&buf)
        .ok()
        .and_then(|v| v.get("url").and_then(|u| u.as_str()).map(str::to_string))
        .unwrap_or_default();

    let result = open_link(&url);
    let reply = match &result {
        Ok(r) => serde_json::json!({ "ok": true, "message": r.message }),
        Err(r) => serde_json::json!({ "ok": false, "message": r.message }),
    };
    let body = reply.to_string().into_bytes();
    let mut out = std::io::stdout();
    let _ = out.write_all(&(body.len() as u32).to_le_bytes());
    let _ = out.write_all(&body);
    let _ = out.flush();

    match result {
        Ok(r) if r.status == resolve::Status::Partial => platform::notify(&r.message),
        Err(r) if !r.message.is_empty() => platform::notify(&r.message),
        _ => {}
    }
}

/// Režim příkazové řádky: `drive-odkaz --reveal <odkaz>` (např. ze Služeb na Macu).
pub fn run_cli(link: &str) {
    match open_link(link) {
        Ok(r) if r.status == resolve::Status::Partial => platform::notify(&r.message),
        Ok(_) => {}
        Err(r) => platform::notify(if r.message.is_empty() { "Chybí odkaz." } else { &r.message }),
    }
}

/// Zapíše registraci mostu pro nainstalované prohlížeče (při každém spuštění,
/// aby seděla cesta k aplikaci i po přesunutí nebo aktualizaci).
pub fn register_native_host() {
    let Ok(exe) = std::env::current_exe() else { return };
    let manifest = serde_json::json!({
        "name": HOST_NAME,
        "description": "Drive odkaz",
        "path": exe.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{EXTENSION_ID}/")],
    });
    let text = serde_json::to_string_pretty(&manifest).unwrap_or_default();

    #[cfg(target_os = "macos")]
    {
        let Some(home) = dirs::home_dir() else { return };
        let support = home.join("Library").join("Application Support");
        for b in [
            "Google/Chrome",
            "Google/Chrome Beta",
            "Microsoft Edge",
            "BraveSoftware/Brave-Browser",
            "Arc/User Data",
            "Chromium",
            "Vivaldi",
        ] {
            let dir = support.join(b);
            if dir.is_dir() {
                let hosts = dir.join("NativeMessagingHosts");
                let _ = std::fs::create_dir_all(&hosts);
                let _ = std::fs::write(hosts.join(format!("{HOST_NAME}.json")), &text);
            }
        }
    }

    #[cfg(windows)]
    {
        use winreg::enums::HKEY_CURRENT_USER;
        use winreg::RegKey;
        let Some(dir) = dirs::data_local_dir().map(|d| d.join("DriveOdkaz")) else { return };
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join(format!("{HOST_NAME}.json"));
        if std::fs::write(&file, &text).is_err() {
            return;
        }
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        for key in [
            r"Software\Google\Chrome\NativeMessagingHosts",
            r"Software\Microsoft\Edge\NativeMessagingHosts",
            r"Software\BraveSoftware\Brave-Browser\NativeMessagingHosts",
            r"Software\Chromium\NativeMessagingHosts",
        ] {
            if let Ok((k, _)) = hkcu.create_subkey(format!(r"{key}\{HOST_NAME}")) {
                let _ = k.set_value("", &file.to_string_lossy().to_string());
            }
        }
    }

    let _ = text;
}
