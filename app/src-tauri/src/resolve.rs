//! Převod odkazu na Google Drive na cestu na disku Drive for desktop.
//!
//! Postup:
//! 1. z odkazu vytáhne ID souboru,
//! 2. v lokální databázi Drive for desktop (`DriveFS/<účet>/metadata_sqlite_db`)
//!    najde položku a řetězec jejích nadřazených složek,
//! 3. řetězec ukotví ve skutečné složce Google Drive na disku. Názvy kořenových
//!    složek se liší podle jazyka („Můj disk“, „My Drive“…), proto se kořen
//!    nehledá podle názvu, ale podle toho, kde zbytek cesty opravdu existuje.

use regex::Regex;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;
use unicode_normalization::UnicodeNormalization;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// Přesná cesta nalezena.
    Found,
    /// Soubor se nenašel přesně, ale známe nejbližší existující složku.
    Partial,
    Empty,
    NotDriveLink,
    NoDriveApp,
    NotInDrive,
    SharedOnly,
    Trashed,
    NoMount,
    NotOnDisk,
}

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Resolution {
    pub status: Status,
    /// Cesta, která se otevře (u `Partial` nejbližší složka).
    pub path: Option<String>,
    /// Cesta pro zobrazení: kořen Drive › složky › soubor.
    pub crumbs: Vec<String>,
    pub is_folder: bool,
    pub name: String,
    pub message: String,
}

impl Resolution {
    fn fail(status: Status, name: &str, crumbs: Vec<String>, message: impl Into<String>) -> Self {
        Resolution {
            status,
            path: None,
            crumbs,
            is_folder: false,
            name: name.to_string(),
            message: message.into(),
        }
    }

    pub fn can_open(&self) -> bool {
        matches!(self.status, Status::Found | Status::Partial) && self.path.is_some()
    }
}

// ---------------------------------------------------------------- odkaz → ID

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn has_pct(s: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"%[0-9A-Fa-f]{2}").unwrap()).is_match(s)
}

/// Vrátí ID souboru/složky z odkazu na Google Drive / Docs (nebo samotné ID).
pub fn parse_id(input: &str) -> Option<String> {
    let mut s: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if let Some(rest) = s.strip_prefix("driveodkaz:") {
        s = rest.to_string();
    }
    for _ in 0..3 {
        if !has_pct(&s) {
            break;
        }
        s = pct_decode(&s);
    }
    static RE_LINK: OnceLock<Regex> = OnceLock::new();
    static RE_ID: OnceLock<Regex> = OnceLock::new();
    let re_link = RE_LINK
        .get_or_init(|| Regex::new(r"(?:/d/|/folders/|[?&]id=)([A-Za-z0-9_-]{10,})").unwrap());
    if let Some(c) = re_link.captures(&s) {
        return Some(c[1].to_string());
    }
    let re_id = RE_ID.get_or_init(|| Regex::new(r"^[A-Za-z0-9_-]{20,}$").unwrap());
    if re_id.is_match(&s) {
        return Some(s);
    }
    None
}

// ---------------------------------------------------------------- databáze

fn env_paths(name: &str) -> Option<Vec<PathBuf>> {
    std::env::var_os(name).map(|v| std::env::split_paths(&v).filter(|p| !p.as_os_str().is_empty()).collect())
}

/// Databáze všech účtů přihlášených v Drive for desktop.
pub fn find_dbs() -> Vec<PathBuf> {
    if let Some(v) = env_paths("DRIVE_ODKAZ_DBS") {
        return v;
    }
    let mut out = Vec::new();
    // macOS: ~/Library/Application Support, Windows: %LOCALAPPDATA%
    if let Some(base) = dirs::data_local_dir() {
        let dfs = base.join("Google").join("DriveFS");
        if let Ok(rd) = std::fs::read_dir(&dfs) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if !name.is_empty() && name.chars().all(|c| c.is_ascii_digit()) {
                    let db = e.path().join("metadata_sqlite_db");
                    if db.is_file() {
                        out.push(db);
                    }
                }
            }
        }
    }
    out.sort();
    out
}

#[derive(Clone, Debug)]
struct Node {
    stable_id: i64,
    is_folder: bool,
    mime: String,
    trashed: bool,
    title: String,
}

/// Dočasná kopie databáze, když originál nejde otevřít jen pro čtení.
struct TempCopy(PathBuf);
impl Drop for TempCopy {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn open_direct(db: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open_with_flags(
        db,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    c.busy_timeout(Duration::from_millis(1500))?;
    // Ověř, že se dá číst (zámek, poškozený WAL…)
    c.query_row("SELECT count(*) FROM sqlite_master", [], |_| Ok(()))?;
    Ok(c)
}

fn open_copy(db: &Path) -> Option<(Connection, TempCopy)> {
    static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("drive-odkaz-{}-{}", std::process::id(), n));
    std::fs::create_dir_all(&dir).ok()?;
    let guard = TempCopy(dir.clone());
    let copy = dir.join("db");
    std::fs::copy(db, &copy).ok()?;
    let wal = PathBuf::from(format!("{}-wal", db.display()));
    if wal.is_file() {
        let _ = std::fs::copy(&wal, dir.join("db-wal"));
    }
    let c = Connection::open(&copy).ok()?;
    Some((c, guard))
}

const CHAIN_SQL: &str = "WITH RECURSIVE
  target(sid) AS (SELECT stable_id FROM items WHERE {COND} = ?1 LIMIT 1),
  chain(sid, depth) AS (
    SELECT sid, 0 FROM target
    UNION ALL
    SELECT (SELECT parent_stable_id FROM stable_parents
             WHERE item_stable_id = c.sid ORDER BY parent_stable_id LIMIT 1), c.depth + 1
    FROM chain c
    WHERE c.depth < 64 AND EXISTS (SELECT 1 FROM stable_parents WHERE item_stable_id = c.sid)
  )
SELECT i.stable_id, IFNULL(i.is_folder,0), IFNULL(i.mime_type,''), IFNULL(i.trashed,0),
       IFNULL(i.local_title,'')
FROM chain c JOIN items i ON i.stable_id = c.sid
ORDER BY c.depth DESC";

fn load_chain(conn: &Connection, by_stable: Option<i64>, id: &str) -> rusqlite::Result<Vec<Node>> {
    let cond = if by_stable.is_some() { "stable_id" } else { "id" };
    let sql = CHAIN_SQL.replace("{COND}", cond);
    let mut st = conn.prepare(&sql)?;
    let map = |r: &rusqlite::Row| {
        Ok(Node {
            stable_id: r.get(0)?,
            is_folder: r.get::<_, i64>(1).unwrap_or(0) != 0,
            mime: r.get(2)?,
            trashed: r.get::<_, i64>(3).unwrap_or(0) != 0,
            title: r.get(4)?,
        })
    };
    let rows = match by_stable {
        Some(sid) => st.query_map([sid], map)?.collect::<Result<Vec<_>, _>>()?,
        None => st.query_map([id], map)?.collect::<Result<Vec<_>, _>>()?,
    };
    Ok(rows)
}

fn shortcut_for(conn: &Connection, target: i64) -> Option<i64> {
    conn.query_row(
        "SELECT shortcut_stable_id FROM shortcut_details WHERE target_stable_id = ?1 LIMIT 1",
        [target],
        |r| r.get(0),
    )
    .ok()
}

/// Najde položku ve všech databázích. Vrací (řetězec od kořene, položka je složka).
fn lookup(dbs: &[PathBuf], id: &str) -> Option<(Vec<Node>, bool)> {
    for db in dbs {
        let (conn, _guard) = match open_direct(db) {
            Ok(c) => (c, None),
            Err(_) => match open_copy(db) {
                Some((c, g)) => (c, Some(g)),
                None => continue,
            },
        };
        let mut chain = match load_chain(&conn, None, id) {
            Ok(c) if !c.is_empty() => c,
            _ => continue,
        };
        let orig_folder = chain.last().map(|n| n.is_folder).unwrap_or(false);
        if chain.len() == 1 {
            // Bez rodiče (např. „Sdíleno se mnou“) – zkus zástupce v Mém disku.
            if let Some(sc) = shortcut_for(&conn, chain[0].stable_id) {
                if let Ok(c) = load_chain(&conn, Some(sc), "") {
                    if !c.is_empty() {
                        chain = c;
                    }
                }
            }
        }
        return Some((chain, orig_folder));
    }
    None
}

// ---------------------------------------------------------------- disk

const KNOWN_ROOTS: &[&str] = &[
    "My Drive", "Můj disk", "Shared drives", "Sdílené disky", "Meine Ablage", "Mi unidad",
    "Mon Drive", "Il mio Drive", "Mijn Drive", "Mój dysk", "Môj disk",
];

/// Kořeny disku Google Drive na tomto počítači.
pub fn find_bases() -> Vec<PathBuf> {
    if let Some(v) = env_paths("DRIVE_ODKAZ_ROOTS") {
        return v;
    }
    let mut out: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = dirs::home_dir() {
            if let Ok(rd) = std::fs::read_dir(home.join("Library").join("CloudStorage")) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().starts_with("GoogleDrive") && e.path().is_dir() {
                        out.push(e.path());
                    }
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir("/Volumes") {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with("GoogleDrive") && e.path().is_dir() {
                    out.push(e.path());
                }
            }
        }
    }
    #[cfg(windows)]
    {
        out.extend(crate::platform::google_drive_volumes(KNOWN_ROOTS));
    }
    if let Some(home) = dirs::home_dir() {
        let legacy = home.join("Google Drive");
        if legacy.is_dir() {
            out.push(legacy);
        }
    }
    let _ = KNOWN_ROOTS;
    out.sort();
    out.dedup();
    out
}

fn google_ext(mime: &str) -> Option<&'static str> {
    Some(match mime {
        "application/vnd.google-apps.document" => ".gdoc",
        "application/vnd.google-apps.spreadsheet" => ".gsheet",
        "application/vnd.google-apps.presentation" => ".gslides",
        "application/vnd.google-apps.drawing" => ".gdraw",
        "application/vnd.google-apps.form" => ".gform",
        "application/vnd.google-apps.site" => ".gsite",
        "application/vnd.google-apps.map" => ".gmap",
        "application/vnd.google-apps.jam" => ".gjam",
        "application/vnd.google-apps.script" => ".gscript",
        _ => return None,
    })
}

const ILLEGAL: &[char] = &['/', '\\', ':', '*', '?', '"', '<', '>', '|'];

fn replace_illegal(s: &str, with: char) -> String {
    s.chars().map(|c| if ILLEGAL.contains(&c) { with } else { c }).collect()
}

/// Zjednodušený tvar názvu pro volné porovnání.
fn canon(s: &str) -> String {
    let n: String = s.nfc().collect::<String>().to_lowercase();
    replace_illegal(&n, '_').trim_end_matches([' ', '.']).to_string()
}

fn strip_gext(s: &str) -> &str {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\.g[a-z]+$").unwrap());
    match re.find(s) {
        Some(m) => &s[..m.start()],
        None => s,
    }
}

fn resolve_child(dir: &Path, node: &Node) -> Option<PathBuf> {
    let t = &node.title;
    if t.is_empty() {
        return None;
    }
    let mut cands: Vec<String> = Vec::new();
    if let Some(ext) = google_ext(&node.mime) {
        cands.push(format!("{t}{ext}"));
    }
    cands.push(t.clone());
    cands.push(t.replace('/', ":"));
    cands.push(replace_illegal(t, '_'));
    for c in &cands {
        let p = dir.join(c);
        if p.exists() {
            return Some(p);
        }
    }
    // Volné porovnání: velikost písmen, NFC/NFD, nepovolené znaky
    let key = canon(t);
    let is_google = node.mime.starts_with("application/vnd.google-apps.");
    let rd = std::fs::read_dir(dir).ok()?;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let k = canon(&name);
        if k == key || (is_google && strip_gext(&k) == key) {
            return Some(e.path());
        }
    }
    None
}

fn crumbs_from(base: &Path, path: &Path) -> Vec<String> {
    path.strip_prefix(base)
        .map(|rel| rel.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect())
        .unwrap_or_default()
}

fn titles(chain: &[Node]) -> Vec<String> {
    // první položka řetězce je virtuální kořen účtu
    let skip = if chain.len() > 2 { 1 } else { 0 };
    chain[skip..].iter().map(|n| n.title.clone()).collect()
}

// ---------------------------------------------------------------- hlavní funkce

pub fn resolve(link: &str) -> Resolution {
    if link.trim().is_empty() {
        return Resolution::fail(Status::Empty, "", vec![], "");
    }
    let Some(id) = parse_id(link) else {
        return Resolution::fail(Status::NotDriveLink, "", vec![], "Tohle není odkaz na soubor nebo složku v Google Drive.");
    };
    let dbs = find_dbs();
    if dbs.is_empty() {
        return Resolution::fail(
            Status::NoDriveApp,
            "",
            vec![],
            "Nenašla se data aplikace Google Drive for desktop. Je nainstalovaná a přihlášená?",
        );
    }
    let Some((chain, orig_folder)) = lookup(&dbs, &id) else {
        return Resolution::fail(
            Status::NotInDrive,
            "",
            vec![],
            "Tenhle soubor v tvém Google Drive na počítači není. Možná patří jinému účtu.",
        );
    };
    let item = chain.last().cloned().unwrap();
    let name = item.title.clone();
    if item.trashed {
        return Resolution::fail(Status::Trashed, &name, titles(&chain), format!("„{name}“ je v koši Google Drive."));
    }
    if chain.len() == 1 {
        return Resolution::fail(
            Status::SharedOnly,
            &name,
            vec![name.clone()],
            "Soubor je jen sdílený s tebou, na disku není. Přidej si ho zástupcem do Mého disku.",
        );
    }
    let bases = find_bases();
    if bases.is_empty() {
        return Resolution::fail(
            Status::NoMount,
            &name,
            titles(&chain),
            "Nenašla se složka Google Drive na disku. Běží aplikace Google Drive?",
        );
    }

    // Zkus přeskočit 0–2 první položky řetězce a zbytek ukotvit v kořeni nebo
    // v jeho podsložkách. Vyhrává první (nejdelší) úplná shoda.
    let total = chain.len();
    let mut best: Option<(usize, PathBuf, PathBuf)> = None; // (počet, cesta, kořen)
    for skip in 0..total.min(3) {
        let need = total - skip;
        for base in &bases {
            let mut anchors = vec![base.clone()];
            if let Ok(rd) = std::fs::read_dir(base) {
                let mut subs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
                subs.sort();
                anchors.extend(subs);
            }
            for a in anchors {
                let mut cur = a.clone();
                let mut n = 0;
                for node in &chain[skip..] {
                    match resolve_child(&cur, node) {
                        Some(p) => {
                            cur = p;
                            n += 1;
                        }
                        None => break,
                    }
                }
                if n == need {
                    let open_folder = orig_folder && cur.is_dir();
                    return Resolution {
                        status: Status::Found,
                        crumbs: crumbs_from(base, &cur),
                        path: Some(cur.to_string_lossy().to_string()),
                        is_folder: open_folder,
                        name,
                        message: String::new(),
                    };
                }
                if n > 0 && best.as_ref().map_or(true, |b| n > b.0) {
                    best = Some((n, cur, base.clone()));
                }
            }
        }
    }
    if let Some((_, p, base)) = best {
        if p.is_dir() {
            let mut crumbs = crumbs_from(&base, &p);
            crumbs.push(format!("{name} (nenalezeno)"));
            return Resolution {
                status: Status::Partial,
                path: Some(p.to_string_lossy().to_string()),
                crumbs,
                is_folder: true,
                name: name.clone(),
                message: format!("„{name}“ se nepodařilo najít přesně, otevře se nejbližší složka."),
            };
        }
    }
    Resolution::fail(
        Status::NotOnDisk,
        &name,
        titles(&chain),
        format!("Cestu k „{name}“ se nepodařilo dohledat na disku."),
    )
}

// ---------------------------------------------------------------- testy

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        let cases = [
            ("https://drive.google.com/file/d/1AbCdEfGhIjKlMnOp/view?usp=sharing", Some("1AbCdEfGhIjKlMnOp")),
            ("https://docs.google.com/document/d/1DocIdxxxxxxxxxxxxxxx/edit#heading=h.1", Some("1DocIdxxxxxxxxxxxxxxx")),
            ("https://drive.google.com/drive/u/1/folders/1FolderIdxxxxxxx?usp=drive_link", Some("1FolderIdxxxxxxx")),
            ("https://drive.google.com/open?id=1OpenIdxxxxxxxxx", Some("1OpenIdxxxxxxxxx")),
            ("https://www.google.com/url?q=https%3A%2F%2Fdrive.google.com%2Ffile%2Fd%2F1WrappedIdxxxxx%2Fview&sa=D", Some("1WrappedIdxxxxx")),
            ("  https://drive.google.com/file/d/1SpacesIdxxxxxx/view \n", Some("1SpacesIdxxxxxx")),
            ("1RawIdxxxxxxxxxxxxxxxxxxx", Some("1RawIdxxxxxxxxxxxxxxxxxxx")),
            ("https://example.com/page", None),
            ("", None),
            ("nějaký text", None),
        ];
        for (input, want) in cases {
            assert_eq!(parse_id(input).as_deref(), want, "vstup: {input}");
        }
    }

    #[test]
    fn canon_works() {
        assert_eq!(canon("Q1/Q2 Plán.xlsx "), "q1_q2 plán.xlsx");
        // NFD → NFC
        assert_eq!(canon("Pla\u{301}n"), canon("Plán"));
        assert_eq!(strip_gext("brief.gdoc"), "brief");
    }
}
