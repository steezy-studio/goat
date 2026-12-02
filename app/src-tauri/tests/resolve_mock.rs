//! Test převodu odkazu na cestu na napodobené databázi a složkách Google Drive.

use drive_odkaz_lib::resolve::{resolve, Status};
use std::fs;
use std::path::PathBuf;

fn setup() -> PathBuf {
    let root = std::env::temp_dir().join(format!("drive-odkaz-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let acct = root.join("DriveFS").join("123456789012345678901");
    fs::create_dir_all(&acct).unwrap();
    let db = acct.join("metadata_sqlite_db");
    let c = rusqlite::Connection::open(&db).unwrap();
    c.execute_batch(
        "PRAGMA journal_mode=WAL;
        CREATE TABLE items (stable_id INTEGER PRIMARY KEY, id TEXT, trashed INTEGER, is_folder INTEGER,
          is_owner INTEGER, file_size INTEGER, modified_date INTEGER, viewed_by_me_date INTEGER,
          shared_with_me_date INTEGER, local_title TEXT, mime_type TEXT, proto BLOB);
        CREATE TABLE stable_parents (item_stable_id INTEGER, parent_stable_id INTEGER);
        CREATE TABLE shortcut_details (shortcut_stable_id INTEGER, target_stable_id INTEGER);
        INSERT INTO items(stable_id,id,trashed,is_folder,local_title,mime_type) VALUES
         (1,'vroot',0,1,'root','application/vnd.google-apps.folder'),
         (2,'0AMyDriveRootxxxxxxx',0,1,'My Drive','application/vnd.google-apps.folder'),
         (3,'1KlientiFolderxxxxxxx',0,1,'Klienti','application/vnd.google-apps.folder'),
         (4,'1AjalaFolderxxxxxxxxx',0,1,'Ajala – Ritual','application/vnd.google-apps.folder'),
         (5,'1FilePdfxxxxxxxxxxxxx',0,0,'Nabídka finál.pdf','application/pdf'),
         (6,'1DocIdxxxxxxxxxxxxxxx',0,0,'Brief Ritual','application/vnd.google-apps.document'),
         (7,'0ASharedDriveRootxxxx',0,1,'Studio projekty','application/vnd.google-apps.folder'),
         (8,'1SdFolderxxxxxxxxxxxx',0,1,'Entire','application/vnd.google-apps.folder'),
         (9,'1SdFilexxxxxxxxxxxxxx',0,0,'Marvin v3.mp4','video/mp4'),
         (10,'1TrashedFilexxxxxxxxx',1,0,'Stary.pdf','application/pdf'),
         (11,'1SharedOnlyxxxxxxxxxx',0,0,'Od klienta.zip','application/zip'),
         (12,'1SharedTargetxxxxxxxx',0,1,'Podklady klient','application/vnd.google-apps.folder'),
         (13,'1ShortcutItemxxxxxxxx',0,0,'Podklady klient','application/vnd.google-apps.shortcut'),
         (14,'1SlashNamexxxxxxxxxxx',0,0,'Q1/Q2 plan.xlsx','application/vnd.openxmlformats'),
         (15,'1MissingOnDiskxxxxxxx',0,0,'Neexistuje.png','image/png'),
         (16,'1NfdNamexxxxxxxxxxxxx',0,0,'Plán.pdf','application/pdf');
        INSERT INTO stable_parents VALUES (2,1),(3,2),(4,3),(5,4),(6,4),(7,1),(8,7),(9,8),(10,4),
          (13,3),(14,3),(15,4),(16,4);
        INSERT INTO shortcut_details VALUES (13,12);",
    )
    .unwrap();

    let base = root.join("GoogleDrive-tomas@steezy.studio");
    let my = base.join("Můj disk").join("Klienti");
    fs::create_dir_all(my.join("Ajala – Ritual")).unwrap();
    fs::create_dir_all(my.join("Podklady klient")).unwrap();
    fs::create_dir_all(base.join("Sdílené disky").join("Studio projekty").join("Entire")).unwrap();
    fs::create_dir_all(base.join("Další počítače")).unwrap();
    fs::write(my.join("Ajala – Ritual").join("Nabídka finál.pdf"), b"").unwrap();
    fs::write(my.join("Ajala – Ritual").join("Brief Ritual.gdoc"), b"").unwrap();
    // název v NFD (tak ho ukládá macOS)
    fs::write(my.join("Ajala – Ritual").join("Pla\u{301}n.pdf"), b"").unwrap();
    fs::write(my.join("Q1_Q2 plan.xlsx"), b"").unwrap();
    fs::write(base.join("Sdílené disky").join("Studio projekty").join("Entire").join("Marvin v3.mp4"), b"").unwrap();

    std::env::set_var("DRIVE_ODKAZ_DBS", &db);
    std::env::set_var("DRIVE_ODKAZ_ROOTS", &base);
    root
}

#[test]
fn links_resolve_to_paths() {
    let root = setup();
    let cases: &[(&str, Status, &str)] = &[
        ("https://drive.google.com/file/d/1FilePdfxxxxxxxxxxxxx/view?usp=sharing", Status::Found, "Můj disk/Klienti/Ajala – Ritual/Nabídka finál.pdf"),
        ("https://docs.google.com/document/d/1DocIdxxxxxxxxxxxxxxx/edit", Status::Found, "Brief Ritual.gdoc"),
        ("https://drive.google.com/drive/u/0/folders/1AjalaFolderxxxxxxxxx", Status::Found, "Můj disk/Klienti/Ajala – Ritual"),
        ("https://drive.google.com/file/d/1SdFilexxxxxxxxxxxxxx/view", Status::Found, "Sdílené disky/Studio projekty/Entire/Marvin v3.mp4"),
        ("https://www.google.com/url?q=https%3A%2F%2Fdrive.google.com%2Ffile%2Fd%2F1SdFilexxxxxxxxxxxxxx%2Fview", Status::Found, "Marvin v3.mp4"),
        ("https://drive.google.com/open?id=1TrashedFilexxxxxxxxx", Status::Trashed, ""),
        ("https://drive.google.com/file/d/1SharedOnlyxxxxxxxxxx/view", Status::SharedOnly, ""),
        ("https://drive.google.com/drive/folders/1SharedTargetxxxxxxxx", Status::Found, "Klienti/Podklady klient"),
        ("https://drive.google.com/file/d/1SlashNamexxxxxxxxxxx/view", Status::Found, "Q1_Q2 plan.xlsx"),
        ("https://drive.google.com/file/d/1MissingOnDiskxxxxxxx/view", Status::Partial, "Ajala – Ritual"),
        ("https://drive.google.com/file/d/1NfdNamexxxxxxxxxxxxx/view", Status::Found, "Ajala – Ritual/Pla"),
        ("https://drive.google.com/file/d/1NeznameIDxxxxxxxxxx/view", Status::NotInDrive, ""),
        ("https://example.com/", Status::NotDriveLink, ""),
        ("", Status::Empty, ""),
    ];
    for (link, want, path_end) in cases {
        let r = resolve(link);
        assert_eq!(r.status, *want, "odkaz {link}: {r:?}");
        if !path_end.is_empty() {
            let p = r.path.clone().unwrap().replace('\\', "/");
            assert!(p.contains(path_end), "odkaz {link}: cesta {p} neobsahuje {path_end}");
        }
    }
    // složka se otevře, soubor se označí
    assert!(resolve("https://drive.google.com/drive/folders/1AjalaFolderxxxxxxxxx").is_folder);
    assert!(!resolve("https://drive.google.com/file/d/1FilePdfxxxxxxxxxxxxx/view").is_folder);
    // drobečková navigace začíná kořenem Drive
    let r = resolve("https://drive.google.com/file/d/1FilePdfxxxxxxxxxxxxx/view");
    assert_eq!(r.crumbs, vec!["Můj disk", "Klienti", "Ajala – Ritual", "Nabídka finál.pdf"]);
    let _ = fs::remove_dir_all(root);
}
