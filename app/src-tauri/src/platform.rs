//! Věci závislé na systému: zobrazení ve Finderu/Průzkumníku, oznámení,
//! hledání disku Google Drive na Windows.

use std::path::Path;
use std::process::Command;

fn dry_run() -> bool {
    std::env::var_os("DRIVE_ODKAZ_DRYRUN").is_some()
}

/// Ukáže soubor ve Finderu/Průzkumníku. `open_folder` = otevřít složku místo označení.
pub fn reveal(path: &Path, open_folder: bool) -> Result<(), String> {
    if dry_run() {
        eprintln!("{}: {}", if open_folder { "OTEVRIT" } else { "OZNACIT" }, path.display());
        return Ok(());
    }
    reveal_impl(path, open_folder)
}

#[cfg(target_os = "macos")]
fn reveal_impl(path: &Path, open_folder: bool) -> Result<(), String> {
    let mut cmd = Command::new("/usr/bin/open");
    if !open_folder {
        cmd.arg("-R");
    }
    let st = cmd.arg(path).status().map_err(|e| e.to_string())?;
    if st.success() { Ok(()) } else { Err("Finder se nepodařilo otevřít.".into()) }
}

#[cfg(windows)]
fn reveal_impl(path: &Path, open_folder: bool) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    if open_folder {
        Command::new("explorer.exe").arg(path).spawn().map_err(|e| e.to_string())?;
        return Ok(());
    }
    if win::select_in_explorer(path) {
        return Ok(());
    }
    Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
fn reveal_impl(path: &Path, open_folder: bool) -> Result<(), String> {
    let target = if open_folder { path.to_path_buf() } else { path.parent().unwrap_or(path).to_path_buf() };
    Command::new("xdg-open").arg(target).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Jednoduché systémové oznámení (pro režimy bez okna: prohlížeč, Služby).
pub fn notify(message: &str) {
    if dry_run() {
        eprintln!("OZNAMENI: {message}");
        return;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("/usr/bin/osascript")
            .args([
                "-e", "on run argv",
                "-e", "display notification (item 1 of argv) with title \"Drive odkaz\"",
                "-e", "end run",
                "--",
            ])
            .arg(message)
            .status();
    }
    #[cfg(windows)]
    {
        win::message_box(message);
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        eprintln!("Drive odkaz: {message}");
    }
}

#[cfg(windows)]
pub fn google_drive_volumes(known_roots: &[&str]) -> Vec<std::path::PathBuf> {
    win::google_drive_volumes(known_roots)
}

#[cfg(windows)]
mod win {
    use std::path::{Path, PathBuf};
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
    use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{SHOpenFolderAndSelectItems, SHParseDisplayName};
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONINFORMATION, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    };

    pub fn select_in_explorer(path: &Path) -> bool {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let name = HSTRING::from(path.as_os_str());
            let mut pidl: *mut ITEMIDLIST = std::ptr::null_mut();
            if SHParseDisplayName(&name, None, &mut pidl, 0, None).is_err() || pidl.is_null() {
                return false;
            }
            let ok = SHOpenFolderAndSelectItems(pidl, None, 0).is_ok();
            CoTaskMemFree(Some(pidl as *const _));
            ok
        }
    }

    pub fn message_box(text: &str) {
        unsafe {
            MessageBoxW(
                None,
                &HSTRING::from(text),
                &HSTRING::from("Drive odkaz"),
                MB_OK | MB_ICONINFORMATION | MB_TOPMOST | MB_SETFOREGROUND,
            );
        }
    }

    pub fn google_drive_volumes(known_roots: &[&str]) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mask = unsafe { GetLogicalDrives() };
        for i in 2..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let root = format!("{}:\\", (b'A' + i as u8) as char);
            let wide = HSTRING::from(root.as_str());
            let dt = unsafe { GetDriveTypeW(PCWSTR(wide.as_ptr())) };
            // 1 = neplatný kořen, 5 = CD-ROM
            if dt == 1 || dt == 5 {
                continue;
            }
            let mut label = [0u16; 261];
            let ok = unsafe {
                GetVolumeInformationW(PCWSTR(wide.as_ptr()), Some(&mut label), None, None, None, None)
            }
            .is_ok();
            let len = label.iter().position(|&c| c == 0).unwrap_or(0);
            let label = String::from_utf16_lossy(&label[..len]).to_lowercase();
            let root_path = PathBuf::from(&root);
            if (ok && label.contains("google"))
                || known_roots.iter().any(|r| root_path.join(r).is_dir())
            {
                out.push(root_path);
            }
        }
        out
    }
}
