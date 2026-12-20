use crate::{
    renamer::move_new,
    scanner::{scan_progress, ScanOptions, ScannedFile},
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use uuid::Uuid;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Serialize, Clone)]
pub struct Drive {
    pub unavailable: bool,
    pub root: String,
    pub id: String,
    pub label: String,
    pub total: u64,
    pub free: u64,
    pub network: bool,
}
#[cfg(windows)]
pub fn drives() -> Vec<Drive> {
    use windows_sys::Win32::Storage::FileSystem::*;
    let mut list = vec![];
    // Each API receives a NUL-terminated drive root and fixed-size UTF-16 buffers.
    unsafe {
        let mask = GetLogicalDrives();
        for i in 0..26 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let root = format!("{}:\\", (b'A' + i) as char);
            let w: Vec<_> = root.encode_utf16().chain(Some(0)).collect();
            let kind = GetDriveTypeW(w.as_ptr());
            if !matches!(kind, 2 | 3 | 4) {
                continue;
            }
            let mut name = [0u16; 256];
            let mut guid = [0u16; 96];
            let mut free = 0;
            let mut total = 0;
            if kind != 4 {
                let _ =
                    GetDiskFreeSpaceExW(w.as_ptr(), &mut free, &mut total, std::ptr::null_mut());
                GetVolumeInformationW(
                    w.as_ptr(),
                    name.as_mut_ptr(),
                    256,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    0,
                );
                GetVolumeNameForVolumeMountPointW(w.as_ptr(), guid.as_mut_ptr(), 96);
            }
            let decode = |s: &[u16]| {
                String::from_utf16_lossy(&s[..s.iter().position(|v| *v == 0).unwrap_or(s.len())])
            };
            let mut id = decode(&guid);
            if id.is_empty() {
                id = root.clone();
            }
            list.push(Drive {
                unavailable: kind != 4 && total == 0,
                root,
                id,
                label: decode(&name),
                total,
                free,
                network: kind == 4,
            });
        }
    }
    list
}
#[cfg(not(windows))]
pub fn drives() -> Vec<Drive> {
    vec![]
}

pub fn protected(path: &Path) -> bool {
    if crate::shelf::inside(path) {
        return true;
    }
    path.file_name().is_some_and(|s| {
        matches!(
            s.to_string_lossy().to_lowercase().as_str(),
            "windows"
                | "program files"
                | "program files (x86)"
                | "programdata"
                | "appdata"
                | "$recycle.bin"
                | "system volume information"
                | "recovery"
                | "windowsapps"
                | "com.gestormedia.app"
                | ".gestormedia-cuarentena"
                | ".gestormedia-limpieza"
                | "boot"
        )
    })
}
pub fn safe(path: &Path) -> Result<()> {
    crate::shelf::outside(path)?;
    if !path.is_absolute() {
        return Err("Se requiere una ruta absoluta".into());
    }
    for p in path.ancestors() {
        if protected(p)
            || p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        {
            return Err("Carpeta excluida".into());
        }
        check_link(p)?;
    }
    Ok(())
}
pub(crate) fn check_link(p: &Path) -> Result<()> {
    let m = fs::symlink_metadata(p)?;
    if m.is_symlink() {
        return Err("Enlace excluido".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 0x400 != 0 {
            return Err("Punto de montaje excluido".into());
        }
    }
    Ok(())
}
pub(crate) fn db(dir: &Path) -> Result<Connection> {
    fs::create_dir_all(dir)?;
    static INIT: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = INIT.lock().map_err(|_| "Error de inicialización")?;
    let path = dir.join("catalog.sqlite3");
    let old = path.exists();
    let mut db = Connection::open(&path)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version > 1 {
        return Err("Esta biblioteca requiere una versión más reciente".into());
    }
    if version == 1 {
        return Ok(db);
    }
    let backup = dir.join("catalog-before-1.7.sqlite3");
    if old && !backup.exists() && path.metadata()?.len() > 0 {
        db.execute("VACUUM INTO ?1", [backup.to_string_lossy()])?;
    }
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "CREATE TABLE IF NOT EXISTS indexed(source TEXT,path TEXT,stamp TEXT,pending INTEGER,payload TEXT,PRIMARY KEY(source,path)) WITHOUT ROWID;
 CREATE INDEX IF NOT EXISTS by_stamp ON indexed(stamp);
 CREATE TABLE IF NOT EXISTS transfers(id TEXT PRIMARY KEY,payload TEXT);
 CREATE TABLE IF NOT EXISTS events(path TEXT,action TEXT,outcome TEXT,created INTEGER DEFAULT (unixepoch()));
 CREATE TABLE IF NOT EXISTS sources(id TEXT PRIMARY KEY,volume TEXT,root TEXT,data TEXT);
 CREATE TABLE IF NOT EXISTS bin(id TEXT PRIMARY KEY,path TEXT,stamp TEXT,bytes INTEGER);
 CREATE TABLE IF NOT EXISTS metadata(id TEXT PRIMARY KEY,data TEXT);",
    )?;
    {
        let mut q = tx.prepare("SELECT id,data FROM sources")?;
        let rows = q
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, data) in rows {
            let mut snap: Snapshot = serde_json::from_str(&data)?;
            if snap.entries.is_empty() {
                continue;
            }
            snap.count = snap.entries.len();
            snap.pending = snap.entries.iter().filter(|e| e.pending).count();
            for e in snap.entries.drain(..) {
                write_entry(&tx, &id, &e)?;
            }
            tx.execute(
                "UPDATE sources SET data=? WHERE id=?",
                params![serde_json::to_string(&snap)?, id],
            )?;
        }
    }
    tx.execute_batch("PRAGMA user_version=1;")?;
    tx.commit()?;
    Ok(db)
}
fn write_entry(conn: &Connection, id: &str, e: &Entry) -> Result<()> {
    conn.prepare_cached("INSERT OR REPLACE INTO indexed VALUES(?,?,?,?,?)")?
        .execute(params![
            id,
            e.file.full_path,
            e.file.signature,
            e.pending,
            serde_json::to_string(e)?
        ])?;
    Ok(())
}
fn entries(conn: &Connection, id: &str, offset: usize, limit: i64) -> Result<Vec<Entry>> {
    let mut stmt =
        conn.prepare("SELECT payload FROM indexed WHERE source=? ORDER BY path LIMIT ? OFFSET ?")?;
    let mut rows = stmt.query(params![id, limit, offset])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(serde_json::from_str(&row.get::<_, String>(0)?)?)
    }
    Ok(out)
}
pub fn changes_lock(dir: &Path) -> Result<fs::File> {
    fs::create_dir_all(dir)?;
    let file = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("changes.lock"))?;
    // History initialization briefly owns the same cross-process lock at startup.
    let start = std::time::Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(std::fs::TryLockError::WouldBlock)
                if start.elapsed() < std::time::Duration::from_secs(2) =>
            {
                std::thread::sleep(std::time::Duration::from_millis(25))
            }
            Err(std::fs::TryLockError::WouldBlock) => {
                return Err("Hay otra operación en curso".into())
            }
            Err(std::fs::TryLockError::Error(e)) => return Err(e.into()),
        }
    }
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Entry {
    #[serde(default)]
    pub pending: bool,
    pub file: ScannedFile,
    pub nfo: Option<String>,
}
#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    pub root: String,
    pub id: String,
    pub entries: Vec<Entry>,
    pub warnings: Vec<String>,
    #[serde(default)]
    pub count: usize,
    #[serde(default)]
    pub changed: usize,
    #[serde(default)]
    pub pending: usize,
    pub updated: u64,
    pub online: bool,
}
pub fn scan(
    dir: &Path,
    root: String,
    extensions: Vec<String>,
    catalog: bool,
    active: &dyn Fn() -> bool,
) -> Result<Snapshot> {
    monitored(dir, root, extensions, catalog, active, &|_, _, _| {})
}
pub fn monitored(
    dir: &Path,
    root: String,
    extensions: Vec<String>,
    catalog: bool,
    active: &dyn Fn() -> bool,
    progress: &dyn Fn(&Path, usize, usize),
) -> Result<Snapshot> {
    let root = std::path::absolute(root)?;
    safe(&root)?;
    let root = root.to_str().ok_or("Ruta incompatible")?.to_string();
    let drive = drives()
        .into_iter()
        .find(|d| root.to_lowercase().starts_with(&d.root.to_lowercase()));
    let volume = drive.as_ref().map(|d| d.id.clone()).unwrap_or_default();
    let id = drive
        .as_ref()
        .map(|d| format!("{}{}", d.id, &root[d.root.len()..]))
        .unwrap_or(root.clone())
        .to_lowercase();
    if extensions.is_empty() {
        return Err("Indica una extensión".into());
    }
    let _scan = if catalog {
        Some(changes_lock(dir)?)
    } else {
        None
    };
    let result = scan_progress(
        &ScanOptions {
            directory: root.clone(),
            recursive: true,
            extensions,
        },
        active,
        progress,
    )?;
    let mut cached = std::collections::HashMap::new();
    if catalog {
        let conn = db(dir)?;
        let mut q =
            conn.prepare("SELECT stamp,payload FROM indexed WHERE source=? AND path LIKE '%.nfo'")?;
        let mut rows = q.query([&id])?;
        while let Some(row) = rows.next()? {
            let entry: Entry = serde_json::from_str(&row.get::<_, String>(1)?)?;
            cached.insert(row.get::<_, String>(0)?, entry.nfo);
        }
    }
    let mut items = vec![];
    for file in result.files {
        if !active() {
            return Err("Cancelado".into());
        }
        let nfo =
            if catalog && file.extension.eq_ignore_ascii_case("nfo") && file.size_bytes <= 524288 {
                if let Some(nfo) = cached.remove(&file.signature) {
                    nfo
                } else {
                    let mut text = String::new();
                    fs::File::open(&file.full_path)
                        .and_then(|f| f.take(524288).read_to_string(&mut text))
                        .ok()
                        .map(|_| text)
                }
            } else {
                None
            };
        items.push(Entry {
            file,
            nfo,
            pending: false,
        });
    }
    if !active() {
        return Err("Cancelado".into());
    }
    if !Path::new(&root).is_dir()
        || drive.as_ref().is_some_and(|old| {
            !drives()
                .iter()
                .any(|d| d.id == old.id && d.root == old.root)
        })
    {
        return Err("La unidad cambió o se desconectó".into());
    }
    let mut snap = Snapshot {
        root,
        id,
        entries: items,
        count: 0,
        changed: 0,
        pending: 0,
        warnings: result.warnings,
        updated: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs(),
        online: true,
    };
    if catalog {
        let mut database = db(dir)?;
        let conn = database.transaction()?;
        if !snap.warnings.is_empty() {
            use rusqlite::OptionalExtension;
            let previous: Option<String> = conn
                .query_row("SELECT data FROM sources WHERE id=?", [&snap.id], |r| {
                    r.get(0)
                })
                .optional()?;
            if let Some(data) = previous {
                let old: Snapshot = serde_json::from_str(&data)?;
                let seen: HashSet<_> = snap
                    .entries
                    .iter()
                    .map(|e| e.file.full_path.clone())
                    .collect();
                for mut entry in entries(&conn, &snap.id, 0, -1)? {
                    if !active() {
                        return Err("Cancelado".into());
                    }
                    if old.root != snap.root {
                        for path in [&mut entry.file.full_path, &mut entry.file.parent_dir] {
                            if path.starts_with(&old.root) {
                                path.replace_range(..old.root.len(), &snap.root)
                            }
                        }
                    }
                    if !seen.contains(&entry.file.full_path)
                        && Path::new(&entry.file.full_path)
                            .try_exists()
                            .unwrap_or(true)
                    {
                        entry.pending = true;
                        snap.entries.push(entry);
                    }
                }
            }
        }
        if !active() {
            return Err("Cancelado".into());
        }
        let mut prior = std::collections::HashMap::new();
        {
            let mut stmt = conn.prepare("SELECT path,stamp,pending FROM indexed WHERE source=?")?;
            let mut rows = stmt.query([&snap.id])?;
            while let Some(row) = rows.next()? {
                prior.insert(
                    row.get::<_, String>(0)?,
                    (row.get::<_, String>(1)?, row.get::<_, bool>(2)?),
                );
            }
        }
        for e in &snap.entries {
            if !active() {
                return Err("Cancelado".into());
            }
            if e.pending {
                snap.pending += 1;
            }
            if prior
                .remove(&e.file.full_path)
                .is_some_and(|(sig, p)| sig == e.file.signature && p == e.pending)
            {
                continue;
            }
            write_entry(&conn, &snap.id, e)?;
            snap.changed += 1;
        }
        for path in prior.keys() {
            if !active() {
                return Err("Cancelado".into());
            }
            conn.prepare_cached("DELETE FROM indexed WHERE source=? AND path=?")?
                .execute(params![snap.id, path])?;
            snap.changed += 1;
        }
        let files = std::mem::take(&mut snap.entries);
        snap.count = files.len();
        conn.execute(
            "INSERT OR REPLACE INTO sources VALUES(?,?,?,?)",
            params![snap.id, volume, snap.root, serde_json::to_string(&snap)?],
        )?;
        if !active() {
            return Err("Cancelado".into());
        }
        conn.commit()?;
        snap.entries = files;
    }
    Ok(snap)
}
pub fn load(dir: &Path) -> Result<Vec<Snapshot>> {
    pages(dir, None, 0, -1)
}
pub fn pages(dir: &Path, source: Option<&str>, offset: usize, limit: i64) -> Result<Vec<Snapshot>> {
    let mut conn = db(dir)?;
    let conn = conn.transaction()?;
    let drives = drives();
    let mut q = conn.prepare("SELECT volume,data FROM sources ORDER BY root")?;
    let mut rows = q.query([])?;
    let mut out = vec![];
    while let Some(r) = rows.next()? {
        let vol: String = r.get(0)?;
        let mut s: Snapshot = serde_json::from_str(&r.get::<_, String>(1)?)?;
        if source.is_some_and(|id| id != s.id) {
            continue;
        }
        if limit != 0 {
            s.entries = entries(&conn, &s.id, offset, limit)?;
        }
        if !vol.is_empty() {
            if let Some(d) = drives.iter().find(|d| d.id == vol) {
                let remap = |v: &mut String| {
                    if v.as_bytes().get(1) == Some(&b':') {
                        v.replace_range(..3, &d.root);
                    }
                };
                remap(&mut s.root);
                for e in &mut s.entries {
                    remap(&mut e.file.full_path);
                    remap(&mut e.file.parent_dir);
                }
            } else {
                s.online = false
            }
        }
        s.online = s.online && Path::new(&s.root).is_dir();
        out.push(s);
    }
    Ok(out)
}
pub fn metadata(
    dir: &Path,
    id: Option<String>,
    data: Option<String>,
) -> Result<Vec<(String, String)>> {
    let conn = db(dir)?;
    if let (Some(i), Some(d)) = (id, data) {
        conn.execute("INSERT OR REPLACE INTO metadata VALUES(?,?)", params![i, d])?;
    }
    let mut q = conn.prepare("SELECT id,data FROM metadata")?;
    let result = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(result)
}
#[derive(Serialize)]
pub struct Bin {
    pub files: Option<usize>,
    pub id: String,
    pub path: String,
    pub bytes: u64,
}
fn dest(src: &Path, id: &str) -> PathBuf {
    src.with_file_name(".GestorMedia-Limpieza").join(id)
}
pub fn bins(dir: &Path) -> Result<Vec<Bin>> {
    let conn = db(dir)?;
    if let Ok(_guard) = changes_lock(dir) {
        let mut q = conn.prepare("SELECT id,path,stamp FROM bin")?;
        let rows = q
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (id, path, stamp) in rows {
            if Uuid::parse_str(&id).is_err() {
                continue;
            }
            let src = Path::new(&path);
            let dst = dest(src, &id);
            if matches!(dst.try_exists(), Ok(false))
                && crate::cleanup::measure(src, &|| true)
                    .ok()
                    .map(|v| v.0)
                    .as_ref()
                    == Some(&stamp)
            {
                conn.execute("DELETE FROM bin WHERE id=?", [id])?;
                log_event(&conn, &path, "restore", &Ok(()))?;
            }
        }
    }
    let mut q = conn.prepare("SELECT id,path,bytes,stamp FROM bin ORDER BY rowid DESC")?;
    let rows = q.query_map([], |r| {
        Ok(Bin {
            files: r
                .get::<_, String>(3)?
                .strip_prefix("trick:")
                .and_then(|s| s.split(':').next()?.parse().ok()),
            id: r.get(0)?,
            path: r.get(1)?,
            bytes: r.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
/// Permanently remove reviewed search hits. Keep this separate from the legacy
/// string-based commands so it cannot be invoked by an old cleanup action.
pub fn delete_reviewed(
    dir: &Path,
    items: &[(String, String)],
    progress: &dyn Fn(usize),
) -> Result<Vec<(String, String)>> {
    let conn = db(dir)?;
    let _lock = changes_lock(dir)?;
    let mut failed = vec![];
    for (i, (key, stamp)) in items.iter().enumerate() {
        let result = (|| -> Result<()> {
            let path = Path::new(key);
            crate::cleanup::safe_input(path)?;
            if path.is_dir() {
                if !key.to_lowercase().ends_with(".trickplay") || !stamp.starts_with("trick:") {
                    return Err("Carpeta no admitida".into());
                }
                // purge checks the entire tree before removing any thumbnails.
            } else if crate::history::signature(path)? != *stamp {
                return Err("Ha cambiado desde la búsqueda".into());
            }
            crate::cleanup::purge(path, stamp)
        })();
        log_event(&conn, key, "delete", &result)?;
        if let Err(e) = result {
            failed.push((key.clone(), e.to_string()));
        }
        if i % 64 == 0 || i + 1 == items.len() {
            progress(i + 1);
        }
    }
    Ok(failed)
}
pub fn clean(dir: &Path, items: Vec<(String, String)>, action: &str) -> Result<Vec<String>> {
    clean_with(dir, items, action, &|_, _| {
        Err("Papelera no disponible".into())
    })
}
pub fn clean_with(
    dir: &Path,
    items: Vec<(String, String)>,
    action: &str,
    recycle: &dyn Fn(&Path, &str) -> Result<()>,
) -> Result<Vec<String>> {
    clean_tracked(dir, items, action, recycle, &mut |_| {})
}
pub fn clean_tracked(
    dir: &Path,
    items: Vec<(String, String)>,
    action: &str,
    recycle: &dyn Fn(&Path, &str) -> Result<()>,
    completed: &mut dyn FnMut(&str),
) -> Result<Vec<String>> {
    let conn = db(dir)?;
    let _lock = changes_lock(dir)?;
    let mut errors = vec![];
    let mut seen = HashSet::new();
    for (key, expected) in items {
        if !seen.insert(key.clone()) {
            continue;
        }
        let display = conn
            .query_row("SELECT path FROM bin WHERE id=?", [&key], |r| {
                r.get::<_, String>(0)
            })
            .unwrap_or_else(|_| key.clone());
        let work = || -> Result<()> {
            if action == "stage" || action == "recycle" {
                let src = Path::new(&key);
                crate::cleanup::safe_input(src)?;
                if src.is_dir() && !key.to_lowercase().ends_with(".trickplay") {
                    return Err("Carpeta no admitida".into());
                }
                let (current, bytes, files) = crate::cleanup::measure(src, &|| true)?;
                if current != expected {
                    return Err("Ha cambiado desde la búsqueda".into());
                }
                if action == "recycle" {
                    if files.is_some() {
                        return Err("Usa cuarentena para carpetas".into());
                    }
                    return recycle(src, &expected);
                }
                let id = Uuid::new_v4().to_string();
                let dst = dest(src, &id);
                let folder = dst.parent().unwrap();
                if !folder.try_exists()? {
                    fs::create_dir(folder)?;
                }
                check_link(folder)?;
                conn.execute(
                    "INSERT INTO bin VALUES(?,?,?,?)",
                    params![id, key, expected, bytes],
                )?;
                if let Err(e) = move_new(src, &dst) {
                    conn.execute("DELETE FROM bin WHERE id=?", [id])?;
                    return Err(e.into());
                }
            } else {
                let (path, stamp): (String, String) =
                    conn.query_row("SELECT path,stamp FROM bin WHERE id=?", [&key], |r| {
                        Ok((r.get(0)?, r.get(1)?))
                    })?;
                Uuid::parse_str(&key)?;
                let src = Path::new(&path);
                safe(src.parent().ok_or("Ruta inválida")?)?;
                let dst = dest(src, &key);
                check_link(dst.parent().unwrap())?;
                check_link(&dst)?;
                if crate::cleanup::measure(&dst, &|| true)?.0 != stamp {
                    return Err("La copia ha cambiado".into());
                }
                match action {
                    "restore" => move_new(&dst, src)?,
                    "purge" => crate::cleanup::purge(&dst, &stamp)?,
                    _ => return Err("Operación inválida".into()),
                }
                conn.execute("DELETE FROM bin WHERE id=?", [&key])?;
            }
            Ok(())
        };
        let result = work();
        if result.is_ok() {
            completed(&key);
        }
        log_event(&conn, &display, action, &result)?;
        if let Err(e) = result {
            errors.push(format!("{display} · {e}"))
        }
    }
    Ok(errors)
}
fn log_event(conn: &Connection, key: &str, action: &str, result: &Result<()>) -> Result<()> {
    let status = result
        .as_ref()
        .err()
        .map(|e| e.to_string())
        .unwrap_or_else(|| "OK".into());
    conn.execute(
        "INSERT INTO events(path,action,outcome) VALUES(?,?,?)",
        params![key, action, status],
    )?;
    Ok(())
}
pub fn events(dir: &Path) -> Result<Vec<(String, String, String, u64)>> {
    let c = db(dir)?;
    let mut q =
        c.prepare("SELECT path,action,outcome,created FROM events ORDER BY rowid DESC LIMIT 150")?;
    let rows = q
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}
pub fn ratings(path: &str, ids: Vec<String>) -> Result<serde_json::Value> {
    use std::io::{BufRead, BufReader};
    let f = fs::File::open(path)?;
    let stream: Box<dyn Read> = if path.ends_with(".gz") {
        Box::new(flate2::read::GzDecoder::new(f))
    } else {
        Box::new(f)
    };
    let mut lines = BufReader::new(stream.take(500_000_000)).lines();
    if lines.next().transpose()?.as_deref() != Some("tconst\taverageRating\tnumVotes") {
        return Err("Selecciona title.ratings.tsv o title.ratings.tsv.gz de IMDb".into());
    }
    let mut wanted: HashSet<_> = ids.into_iter().collect();
    let mut found = serde_json::json!({});
    for line in lines {
        let line = line?;
        let mut cols = line.split('\t');
        if let Some(id) = cols.next() {
            if wanted.remove(id) {
                found[id] = serde_json::json!([cols.next(), cols.next()]);
                if wanted.is_empty() {
                    break;
                }
            }
        }
    }
    Ok(found)
}
#[test]
fn inventory_cycle() {
    let temp = std::env::current_dir()
        .unwrap()
        .join(Uuid::new_v4().to_string());
    let root = temp.join("Demo");
    fs::create_dir_all(&root).unwrap();
    let path = root.join("movie.NFO");
    fs::write(&path, "contenido").unwrap();
    fs::write(root.join("movie.nfo.bak"), "backup").unwrap();
    let ss = scan(
        &temp,
        root.to_string_lossy().into(),
        vec!["nfo".into()],
        true,
        &|| true,
    )
    .unwrap();
    assert_eq!(ss.entries.len(), 1);
    assert_eq!(ss.changed, 1);
    assert_eq!(
        scan(&temp, ss.root.clone(), vec!["nfo".into()], true, &|| true)
            .unwrap()
            .changed,
        0
    );
    assert_eq!(load(&temp).unwrap().len(), 1);
    assert!(scan(&temp, ss.root.clone(), vec!["nfo".into()], true, &|| false).is_err());
    assert_eq!(load(&temp).unwrap()[0].entries.len(), 1);
    let f = &ss.entries[0].file;
    assert!(
        clean(&temp, vec![(f.full_path.clone(), "bad".into())], "stage")
            .unwrap()
            .len()
            == 1
    );
    assert!(clean(
        &temp,
        vec![(f.full_path.clone(), f.signature.clone())],
        "stage"
    )
    .unwrap()
    .is_empty());
    let id = bins(&temp).unwrap().remove(0).id;
    assert!(!path.exists());
    fs::write(&path, "otro").unwrap();
    assert_eq!(
        clean(&temp, vec![(id.clone(), String::new())], "restore")
            .unwrap()
            .len(),
        1
    );
    fs::remove_file(&path).unwrap();
    assert!(clean(&temp, vec![(id, String::new())], "restore")
        .unwrap()
        .is_empty());
    assert_eq!(fs::read_to_string(&path).unwrap(), "contenido");
    assert!(clean(
        &temp,
        vec![(
            f.full_path.clone(),
            crate::history::signature(&path).unwrap()
        )],
        "stage"
    )
    .unwrap()
    .is_empty());
    let id = bins(&temp).unwrap().remove(0).id;
    assert!(clean(&temp, vec![(id, String::new())], "purge")
        .unwrap()
        .is_empty());
    assert!(bins(&temp).unwrap().is_empty());
    fs::write(&path, "protected").unwrap();
    let stamp = crate::history::signature(&path).unwrap();
    let conn = db(&temp).unwrap();
    conn.execute(
        "INSERT INTO bin VALUES(?,?,?,?)",
        params![Uuid::new_v4().to_string(), f.full_path, stamp, 9],
    )
    .unwrap();
    assert!(bins(&temp).unwrap().is_empty());
    drop(conn);
    assert_eq!(
        clean(&temp, vec![(f.full_path.clone(), stamp)], "recycle")
            .unwrap()
            .len(),
        1
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "protected");
    assert!(root.join("movie.nfo.bak").is_file());
    fs::remove_dir_all(temp).unwrap();
}
pub fn save(dir: &Path, updates: Vec<(String, String)>) -> Result<()> {
    let mut conn = db(dir)?;
    let tx = conn.transaction()?;
    for (i, d) in updates {
        tx.execute(
            "INSERT OR REPLACE INTO metadata VALUES (?,?)",
            params![i, d],
        )?;
    }
    tx.commit()?;
    Ok(())
}
#[test]
fn migrate_and_page() -> Result<()> {
    let dir = std::env::current_dir()?.join(Uuid::new_v4().to_string());
    fs::create_dir(&dir)?;
    fs::write(dir.join("sample.mkv"), "test")?;
    let ss = scan(
        &dir,
        dir.to_string_lossy().into(),
        vec!["mkv".into()],
        false,
        &|| true,
    )?;
    let conn = Connection::open(dir.join("catalog.sqlite3"))?;
    conn.execute_batch(
        "CREATE TABLE sources(id TEXT PRIMARY KEY,volume TEXT,root TEXT,data TEXT);",
    )?;
    conn.execute(
        "INSERT INTO sources VALUES(?,?,?,?)",
        params![ss.id, "", ss.root, serde_json::to_string(&ss)?],
    )?;
    drop(conn);
    assert_eq!(pages(&dir, None, 0, 0)?[0].count, 1);
    assert!(dir.join("catalog-before-1.7.sqlite3").is_file());
    assert_eq!(
        pages(&dir, Some(&ss.id), 0, 1)?[0].entries[0].file.stem,
        "sample"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
#[ignore]
fn scale() -> Result<()> {
    use std::time::Instant;
    let dir = std::env::current_dir()?.join(Uuid::new_v4().to_string());
    fs::create_dir(&dir)?;
    fs::write(dir.join("sample.mkv"), "test")?;
    let ss = scan(
        &dir,
        dir.to_string_lossy().into(),
        vec!["mkv".into()],
        true,
        &|| true,
    )?;
    let mut entry = ss.entries[0].clone();
    let mut c = db(&dir)?;
    let mut from = 1;
    for n in [10_000, 100_000] {
        let start = Instant::now();
        let tx = c.transaction()?;
        for i in from..n {
            entry.file.full_path = format!("{}\\video{i}.mkv", ss.root);
            entry.file.signature = i.to_string();
            write_entry(&tx, &ss.id, &entry)?;
        }
        tx.commit()?;
        from = n;
        let write = start.elapsed();
        let first = Instant::now();
        assert_eq!(entries(&c, &ss.id, 0, 2500)?.len(), 2500);
        let latency = first.elapsed();
        let t = Instant::now();
        for i in (0..n).step_by(2500) {
            assert_eq!(entries(&c, &ss.id, i, 2500)?.len(), 2500)
        }
        println!(
            "SQLite {n}: insert {write:?}, first 2500 {latency:?}, all {:?}",
            t.elapsed()
        );
    }
    drop(c);
    fs::remove_dir_all(dir)?;
    Ok(())
}
pub(crate) fn relocated(
    c: &Connection,
    from: &Path,
    to: &Path,
    old: &str,
    new: &str,
) -> Result<()> {
    let mut q = c.prepare("SELECT source,payload FROM indexed WHERE stamp=? AND path=?")?;
    let rows = q
        .query_map(params![old, from.to_string_lossy()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let Some((_, data)) = rows.first() else {
        return Ok(());
    };
    let mut entry: Entry = serde_json::from_str(data)?;
    let parent = to.parent().ok_or("Destino inválido")?;
    let mut sources = HashSet::new();
    for (source, _) in &rows {
        c.execute(
            "DELETE FROM indexed WHERE source=? AND path=?",
            params![source, from.to_string_lossy()],
        )?;
        sources.insert(source.clone());
    }
    let root = parent.to_string_lossy().into_owned();
    let drive = drives().into_iter().find(|d| parent.starts_with(&d.root));
    let volume = drive.as_ref().map(|d| d.id.clone()).unwrap_or_default();
    let mut id = drive
        .as_ref()
        .map(|d| format!("{}{}", d.id, &root[d.root.len()..]))
        .unwrap_or(root.clone())
        .to_lowercase();
    let mut q =
        c.prepare("SELECT id,root FROM sources WHERE volume=? ORDER BY length(root) DESC")?;
    let mut matching = q.query([&volume])?;
    let mut found = false;
    while let Some(row) = matching.next()? {
        if parent.starts_with(row.get::<_, String>(1)?) {
            id = row.get(0)?;
            found = true;
            break;
        }
    }
    drop(matching);
    if !found {
        let snap = Snapshot {
            root: root.clone(),
            id: id.clone(),
            entries: vec![],
            warnings: vec![],
            count: 0,
            pending: 0,
            changed: 0,
            online: true,
            updated: 0,
        };
        c.execute(
            "INSERT OR IGNORE INTO sources VALUES(?,?,?,?)",
            params![id, volume, root, serde_json::to_string(&snap)?],
        )?;
    }
    let f = &mut entry.file;
    f.full_path = to.to_string_lossy().into_owned();
    f.parent_dir = root;
    f.stem = to
        .file_stem()
        .ok_or("Nombre inválido")?
        .to_string_lossy()
        .into_owned();
    f.file_name = to.file_name().unwrap().to_string_lossy().into_owned();
    f.signature = new.into();
    f.id = Uuid::new_v4().to_string();
    write_entry(c, &id, &entry)?;
    sources.insert(id);
    for source in sources {
        c.execute("UPDATE sources SET data=json_set(data,'$.count',(SELECT COUNT(*) FROM indexed WHERE source=?1),'$.updated',unixepoch()) WHERE id=?1",[source])?;
    }
    c.execute(
        "INSERT OR IGNORE INTO metadata SELECT ?,data FROM metadata WHERE id=?",
        params![format!("tech/{new}"), format!("tech/{old}")],
    )?;
    Ok(())
}
pub fn forget(dir: &Path, id: &str) -> Result<()> {
    let _lock = changes_lock(dir)?;
    let mut c = db(dir)?;
    let tx = c.transaction()?;
    tx.execute("DELETE FROM indexed WHERE source=?", [id])?;
    tx.execute("DELETE FROM sources WHERE id=?", [id])?;
    tx.commit()?;
    Ok(())
}
pub fn indexed_nfo(dir: &Path) -> Result<Vec<(String, String)>> {
    let c = db(dir)?;
    let mut q=c.prepare("SELECT stamp, json_extract(payload,'$.nfo') IS NOT NULL FROM indexed WHERE path LIKE '%.nfo'")?;
    let rows = q
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                if r.get::<_, bool>(1)? {
                    "Guardado en inventario"
                } else {
                    "Sin texto importado"
                }
                .to_string(),
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}
