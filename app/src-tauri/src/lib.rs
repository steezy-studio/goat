//! GOAT – otevírá odkazy na Google Drive ve Finderu / Průzkumníku. Aplikace v liště.

pub mod bridge;
#[cfg(target_os = "macos")]
mod mac_services;
pub mod platform;
pub mod resolve;
pub mod settings;

use settings::Settings;
use std::str::FromStr;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, RunEvent, WebviewWindow, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

struct AppState {
    settings: Mutex<Settings>,
    shown_at: Mutex<Option<Instant>>,
    shortcut_window: Mutex<Option<u32>>,
    shortcut_reveal: Mutex<Option<u32>>,
}

#[derive(serde::Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ShowPayload {
    link: String,
    view: String,
    message: String,
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

fn read_clipboard() -> String {
    arboard::Clipboard::new()
        .and_then(|mut c| c.get_text())
        .unwrap_or_default()
}

/// Ukáže okno uprostřed obrazovky. `link` = předvyplněný odkaz.
fn show_window(app: &AppHandle, view: &str, link: Option<String>, message: &str) {
    let Some(w) = main_window(app) else { return };
    let prefill = app.state::<AppState>().settings.lock().unwrap().prefill;
    let link = link.unwrap_or_else(|| {
        if prefill {
            let clip = read_clipboard();
            if resolve::parse_id(&clip).is_some() {
                return clip.trim().to_string();
            }
        }
        String::new()
    });
    *app.state::<AppState>().shown_at.lock().unwrap() = Some(Instant::now());
    let _ = w.center();
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
    let _ = w.emit(
        "show",
        ShowPayload { link, view: view.into(), message: message.into() },
    );
}

fn hide_window(app: &AppHandle) {
    if let Some(w) = main_window(app) {
        let _ = w.hide();
    }
}

fn toggle_window(app: &AppHandle) {
    if let Some(w) = main_window(app) {
        if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
            let _ = w.hide();
            return;
        }
    }
    show_window(app, "main", None, "");
}

/// Zkratka „otevřít umístění ze schránky“: když to nevyjde, ukáže okno s chybou.
fn reveal_from_clipboard(app: &AppHandle) {
    let clip = read_clipboard();
    let app2 = app.clone();
    std::thread::spawn(move || match bridge::open_link(&clip) {
        Ok(r) if r.status == resolve::Status::Found => {}
        Ok(r) | Err(r) => {
            let link = if resolve::parse_id(&clip).is_some() { clip.trim().to_string() } else { String::new() };
            let msg = if r.status == resolve::Status::Empty || r.status == resolve::Status::NotDriveLink {
                "Ve schránce není odkaz na Google Drive.".to_string()
            } else {
                r.message.clone()
            };
            let app3 = app2.clone();
            let _ = app2.run_on_main_thread(move || show_window(&app3, "main", Some(link), &msg));
        }
    });
}

/// Zaregistruje klávesové zkratky podle nastavení. Vrací chyby k zobrazení.
fn apply_shortcuts(app: &AppHandle, s: &Settings) -> Vec<String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let state = app.state::<AppState>();
    *state.shortcut_window.lock().unwrap() = None;
    *state.shortcut_reveal.lock().unwrap() = None;
    let mut errors = Vec::new();
    for (accel, slot, label) in [
        (&s.hotkey_window, &state.shortcut_window, "otevření okna"),
        (&s.hotkey_reveal, &state.shortcut_reveal, "otevření umístění"),
    ] {
        if accel.trim().is_empty() {
            continue;
        }
        match Shortcut::from_str(accel) {
            Ok(sc) => match gs.register(sc) {
                Ok(()) => *slot.lock().unwrap() = Some(sc.id()),
                Err(_) => errors.push(format!("Zkratku pro {label} už používá jiná aplikace.")),
            },
            Err(_) => errors.push(format!("Zkratka pro {label} není platná.")),
        }
    }
    errors
}

// ---------------------------------------------------------------- příkazy pro okno

#[tauri::command]
async fn resolve_link(link: String) -> resolve::Resolution {
    tauri::async_runtime::spawn_blocking(move || resolve::resolve(&link))
        .await
        .unwrap_or_else(|_| resolve::resolve(""))
}

#[tauri::command]
async fn open_link(app: AppHandle, link: String) -> resolve::Resolution {
    let res = tauri::async_runtime::spawn_blocking(move || bridge::open_link(&link)).await;
    match res {
        Ok(Ok(r)) => {
            if r.status == resolve::Status::Found {
                hide_window(&app);
            }
            r
        }
        Ok(Err(r)) => r,
        Err(_) => resolve::resolve(""),
    }
}

#[tauri::command]
fn get_settings(state: tauri::State<AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

#[derive(serde::Serialize)]
struct SaveResult {
    settings: Settings,
    errors: Vec<String>,
}

#[tauri::command]
fn save_settings(app: AppHandle, settings: Settings) -> SaveResult {
    let mut errors = apply_shortcuts(&app, &settings);
    let al = app.autolaunch();
    let r = if settings.autostart { al.enable() } else { al.disable() };
    if r.is_err() {
        errors.push("Nepodařilo se změnit spouštění po přihlášení.".into());
    }
    if let Err(e) = settings::save(&settings) {
        errors.push(format!("Nastavení se nepodařilo uložit: {e}"));
    }
    *app.state::<AppState>().settings.lock().unwrap() = settings.clone();
    SaveResult { settings, errors }
}

/// Během nahrávání nové zkratky se stávající zkratky dočasně vypnou.
#[tauri::command]
fn suspend_shortcuts(app: AppHandle) {
    let _ = app.global_shortcut().unregister_all();
}

#[tauri::command]
fn resume_shortcuts(app: AppHandle) -> Vec<String> {
    let s = app.state::<AppState>().settings.lock().unwrap().clone();
    apply_shortcuts(&app, &s)
}

#[tauri::command]
fn hide(app: AppHandle) {
    hide_window(&app);
}

/// Okno se přizpůsobí velikosti obsahu (hlavní pohled / nastavení).
#[tauri::command]
fn fit_window(window: WebviewWindow, width: f64, height: f64) {
    let _ = window.set_size(LogicalSize::new(width.ceil(), height.ceil()));
    let _ = window.center();
}

#[tauri::command]
fn platform_name() -> &'static str {
    if cfg!(target_os = "macos") { "mac" } else if cfg!(windows) { "windows" } else { "linux" }
}

// ---------------------------------------------------------------- start

fn tray_icon() -> tauri::image::Image<'static> {
    #[cfg(target_os = "macos")]
    let bytes: &[u8] = include_bytes!("../icons/tray-template.png");
    #[cfg(not(target_os = "macos"))]
    let bytes: &[u8] = include_bytes!("../icons/tray.png");
    tauri::image::Image::from_bytes(bytes).expect("ikona lišty")
}

pub fn run() {
    let args: Vec<String> = std::env::args().collect();

    // Most pro rozšíření prohlížeče – bez okna.
    if args.iter().skip(1).any(|a| a.starts_with("chrome-extension://")) {
        bridge::run_host();
        return;
    }
    // Příkazová řádka: --reveal <odkaz> / --clipboard
    if let Some(i) = args.iter().position(|a| a == "--reveal") {
        bridge::run_cli(args.get(i + 1).map(String::as_str).unwrap_or(""));
        return;
    }
    if args.iter().any(|a| a == "--clipboard") {
        bridge::run_cli(&read_clipboard());
        return;
    }
    let autostarted = args.iter().any(|a| a == "--autostart");

    let (settings, first_run) = settings::load();

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_window(app, "main", None, "");
        }))
        .plugin(tauri_plugin_autostart::init(MacosLauncher::LaunchAgent, Some(vec!["--autostart"])))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    let state = app.state::<AppState>();
                    let id = shortcut.id();
                    if *state.shortcut_window.lock().unwrap() == Some(id) {
                        toggle_window(app);
                    } else if *state.shortcut_reveal.lock().unwrap() == Some(id) {
                        reveal_from_clipboard(app);
                    }
                })
                .build(),
        )
        .manage(AppState {
            settings: Mutex::new(settings.clone()),
            shown_at: Mutex::new(None),
            shortcut_window: Mutex::new(None),
            shortcut_reveal: Mutex::new(None),
        })
        .invoke_handler(tauri::generate_handler![
            resolve_link,
            open_link,
            get_settings,
            save_settings,
            suspend_shortcuts,
            resume_shortcuts,
            hide,
            fit_window,
            platform_name
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
                // „GOAT: Zobrazit ve Finderu“ v nabídce Služby
                mac_services::register();
            }

            let handle = app.handle().clone();

            // Lišta
            let open_i = MenuItem::with_id(app, "open", "Otevřít GOAT", true, None::<&str>)?;
            let settings_i = MenuItem::with_id(app, "settings", "Nastavení…", true, None::<&str>)?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_i = MenuItem::with_id(app, "quit", "Ukončit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open_i, &settings_i, &sep, &quit_i])?;
            let tray = TrayIconBuilder::with_id("main")
                .icon(tray_icon())
                .tooltip("GOAT")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "open" => show_window(app, "main", None, ""),
                    "settings" => show_window(app, "settings", None, ""),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        toggle_window(tray.app_handle());
                    }
                })
                .build(app)?;
            #[cfg(target_os = "macos")]
            let _ = tray.set_icon_as_template(true);
            let _ = tray;

            // Zkratky, spouštění po přihlášení, most pro prohlížeč
            let errors = apply_shortcuts(&handle, &settings);
            if first_run {
                if settings.autostart {
                    let _ = handle.autolaunch().enable();
                }
                let _ = settings::save(&settings);
            }
            std::thread::spawn(bridge::register_native_host);

            if !autostarted {
                let msg = errors.join(" ");
                show_window(&handle, "main", None, &msg);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::Focused(false) = event {
                // Okno zmizí po kliknutí mimo (krátce po zobrazení ignorujeme).
                let app = window.app_handle();
                let recent = app
                    .state::<AppState>()
                    .shown_at
                    .lock()
                    .unwrap()
                    .map_or(false, |t| t.elapsed() < Duration::from_millis(400));
                if !recent {
                    let _ = window.hide();
                }
            }
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("chyba při spuštění aplikace")
        .run(|_app, event| {
            if let RunEvent::ExitRequested { api, code, .. } = event {
                if code.is_none() {
                    api.prevent_exit();
                }
            }
        });
}
