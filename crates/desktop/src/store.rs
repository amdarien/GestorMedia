use super::{model, ScanResult};
use gestormedia_core::{history, parser, scanner::ScannedFile};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub directory: String,
    pub nfo: Option<bool>,
    pub prefix: String,
    pub suffix: String,
    #[serde(default)]
    pub first: u32,
    pub pattern: String,
    pub seq: bool,
    pub subtitles: bool,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub appearance: super::appearance::AppearanceSettings,
    pub profiles: BTreeMap<String, Profile>,
    pub exclusions: Vec<String>,
    pub motion: bool,
    pub updates: bool,
    pub beta_updates: bool,
    pub show_gaps: bool,
    pub write_gaps: bool,
    pub prefer_list: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Default::default(),
            profiles: BTreeMap::new(),
            exclusions: vec!["Animados".into()],
            motion: true,
            updates: true,
            beta_updates: false,
            show_gaps: true,
            write_gaps: true,
            prefer_list: false,
        }
    }
}
/// Lowercase text without accents, so a search for "pelicula" finds "Película".
pub fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            c => c,
        })
        .collect()
}
/// Title of the saved details, or the one from the file name if they have none.
pub fn title<'a>(w: &'a model::Work, meta: Option<&'a Meta>) -> &'a str {
    meta.map(|m| m.title.as_str())
        .filter(|t| !t.trim().is_empty())
        .unwrap_or(&w.title)
}
fn norm(value: &str) -> String {
    value
        .trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}
impl Settings {
    pub fn local(&self, path: &str) -> bool {
        let path = norm(path);
        self.exclusions.iter().any(|raw| {
            let v = norm(raw);
            if v.contains('\\') || v.ends_with(':') {
                path == v || path.starts_with(&format!("{v}\\"))
            } else {
                !v.is_empty() && path.split('\\').any(|part| part == v)
            }
        })
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Meta {
    pub title: String,
    pub poster: String,
    pub original: String,
    pub genre: String,
    pub cast: String,
    pub plot: String,
    pub imdb: String,
    pub source: String,
    pub year: String,
}
pub fn db(dir: &Path) -> Result<Connection> {
    std::fs::create_dir_all(dir)?;
    let db = Connection::open(dir.join("coleccion.sqlite3"))?;
    db.busy_timeout(std::time::Duration::from_secs(3))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS files(path TEXT PRIMARY KEY,parent TEXT NOT NULL,json TEXT NOT NULL);
 CREATE INDEX IF NOT EXISTS directory ON files(parent);
 CREATE TABLE IF NOT EXISTS prefs(id INTEGER PRIMARY KEY,json TEXT NOT NULL);
 CREATE TABLE IF NOT EXISTS meta(id TEXT PRIMARY KEY,json TEXT NOT NULL);")?;
    Ok(db)
}
/// If the saved row cannot be read, it is copied to row 2 before any change replaces it.
pub fn preferences(db: &Connection) -> Result<(Settings, Option<String>)> {
    let s: Option<String> = db
        .query_row("SELECT json FROM prefs WHERE id=1", [], |r| r.get(0))
        .optional()?;
    let Some(raw) = s else {
        return Ok(Default::default());
    };
    if let Ok(saved) = serde_json::from_str(&raw) {
        return Ok((saved, None));
    }
    db.execute("INSERT OR REPLACE INTO prefs VALUES(2,?)", [&raw])?;
    Ok((
        Settings::default(),
        Some("No se pudieron leer tus preferencias. Se usan las iniciales y se guardó una copia de las anteriores.".into()),
    ))
}
pub fn save(settings: &Settings) -> Result<()> {
    db(&super::data())?.execute(
        "INSERT OR REPLACE INTO prefs VALUES(1,?)",
        [serde_json::to_string(settings)?],
    )?;
    Ok(())
}
pub fn key(w: &model::Work) -> String {
    format!("{}:{}", w.series, w.title.to_lowercase())
}
#[derive(Default)]
pub struct Collection {
    pub paths: Vec<String>,
    pub search: Vec<String>,
    pub files: Vec<ScannedFile>,
    pub info: BTreeMap<String, Meta>,
    pub works: Vec<model::Work>,
    /// Rows that could not be read. They stay in the database.
    pub damaged: usize,
}
pub enum Update {
    Full(Collection),
    Delta(std::collections::HashSet<String>, Vec<ScannedFile>),
}
impl Collection {
    pub fn has_gap(&self, w: &model::Work) -> bool {
        w.series
            && w.seasons.values().any(|ids| {
                let mut last = None::<u32>;
                for &id in ids {
                    let f = &self.files[id];
                    if let Some(n) = f.detected.episode {
                        if last.is_some_and(|v| n > v.saturating_add(1)) {
                            return true;
                        }
                        last = Some(last.unwrap_or_default().max(f.episode_end.unwrap_or(n)));
                    }
                }
                false
            })
    }
    pub fn reindex(&mut self) {
        self.search = self
            .works
            .iter()
            .map(|w| {
                let mut text = fold(&w.title);
                if let Some(m) = self.info.get(&key(w)) {
                    for t in [&m.genre, &m.cast, &m.title, &m.year, &m.imdb, &m.original] {
                        text.push('\n');
                        text.push_str(&fold(t));
                    }
                }
                text
            })
            .collect();
    }
    pub fn update(&mut self, change: Update) {
        let Update::Delta(mut remove, added) = change else {
            if let Update::Full(c) = change {
                *self = c;
            }
            return;
        };
        remove.extend(added.iter().map(|f| norm(&f.full_path)));
        if remove.is_empty() {
            return;
        }
        let mut remap = Vec::with_capacity(self.paths.len());
        let mut kept = 0;
        self.paths.retain(|p| {
            let keep = !remove.contains(p);
            remap.push(keep.then_some(kept));
            kept += usize::from(keep);
            keep
        });
        let mut i = 0;
        self.files.retain(|_| {
            i += 1;
            remap[i - 1].is_some()
        });
        self.works.retain_mut(|w| {
            w.seasons.retain(|_, ids| {
                ids.retain_mut(|i| {
                    if let Some(new) = remap[*i] {
                        *i = new;
                        true
                    } else {
                        false
                    }
                });
                !ids.is_empty()
            });
            !w.seasons.is_empty()
        });
        let mut incoming = model::group(&added);
        self.paths.extend(added.iter().map(|f| norm(&f.full_path)));
        self.files.extend(added);
        for w in &mut incoming {
            for id in w.seasons.values_mut().flatten() {
                *id += kept
            }
        }
        if !incoming.is_empty() {
            let mut combined = std::collections::BTreeMap::new();
            for w in self.works.drain(..).chain(incoming) {
                let k = (w.title.to_lowercase(), w.series);
                match combined.entry(k) {
                    std::collections::btree_map::Entry::Vacant(e) => {
                        e.insert(w);
                    }
                    std::collections::btree_map::Entry::Occupied(mut e) => {
                        for (season, mut ids) in w.seasons {
                            let dst = e.get_mut().seasons.entry(season).or_default();
                            dst.append(&mut ids);
                            dst.sort_by(|&a, &b| {
                                self.files[a]
                                    .detected
                                    .episode
                                    .cmp(&self.files[b].detected.episode)
                                    .then_with(|| self.paths[a].cmp(&self.paths[b]))
                            });
                        }
                    }
                }
            }
            self.works = model::sorted(combined.into_values().collect());
        }
        self.reindex();
    }
    pub fn local(&self, w: &model::Work, prefs: &Settings) -> bool {
        w.seasons
            .values()
            .flatten()
            .any(|i| prefs.local(&self.files[*i].parent_dir))
    }
}
pub fn load(db: &Connection) -> Result<Collection> {
    let mut out = Collection::default();
    let mut q = db.prepare("SELECT json FROM files ORDER BY path")?;
    for row in q.query_map([], |r| r.get::<_, String>(0))? {
        match serde_json::from_str(&row?) {
            Ok(file) => out.files.push(file),
            Err(_) => out.damaged += 1,
        }
    }
    out.works = model::group(&out.files);
    let mut m = db.prepare("SELECT id,json FROM meta")?;
    for row in m.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (id, text) = row?;
        match serde_json::from_str(&text) {
            Ok(info) => {
                out.info.insert(id, info);
            }
            Err(_) => out.damaged += 1,
        }
    }
    out.paths = out.files.iter().map(|f| norm(&f.full_path)).collect();
    out.reindex();
    Ok(out)
}
pub fn record(db: &Connection, id: &str, info: &Meta) -> Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO meta VALUES(?,?)",
        params![id, serde_json::to_string(info)?],
    )?;
    Ok(())
}
#[cfg(test)]
pub fn index(db: &mut Connection, scan: &ScanResult, recursive: bool) -> Result<Update> {
    index_scopes(db, scan, recursive, std::slice::from_ref(&scan.directory))
}
pub fn index_scopes(
    db: &mut Connection,
    scan: &ScanResult,
    recursive: bool,
    folders: &[String],
) -> Result<Update> {
    let tx = db.transaction()?;
    let mut removed = std::collections::HashSet::new();
    if scan.warnings.is_empty() {
        for folder in folders {
            let root = norm(folder);
            if !recursive {
                let mut q = tx.prepare("SELECT path FROM files WHERE parent=?")?;
                for r in q.query_map([&root], |r| r.get::<_, String>(0))? {
                    removed.insert(r?);
                }
            }
            tx.execute(
                "DELETE FROM files WHERE parent=?1 OR (?2 AND instr(parent,?3)=1)",
                params![root, recursive, format!("{root}\\")],
            )?;
        }
    }
    {
        let mut put = tx.prepare("INSERT OR REPLACE INTO files VALUES(?,?,?)")?;
        for f in &scan.files {
            put.execute(params![
                norm(&f.full_path),
                norm(&f.parent_dir),
                serde_json::to_string(f)?
            ])?;
        }
    }
    tx.commit()?;
    if recursive || scan.files.len() > 512 {
        load(db).map(Update::Full)
    } else {
        Ok(Update::Delta(removed, scan.files.clone()))
    }
}
pub fn moved(db: &mut Connection, paths: &[(String, String)]) -> Result<Update> {
    let mut removed = std::collections::HashSet::new();
    let tx = db.transaction()?;
    let mut pending = vec![];
    for (a, b) in paths {
        let old = norm(a);
        let row: Option<String> = tx
            .query_row("SELECT json FROM files WHERE path=?", [&old], |r| r.get(0))
            .optional()?;
        if let Some(json) = row {
            let mut f: ScannedFile = serde_json::from_str(&json)?;
            let path = Path::new(b);
            f.full_path = b.clone();
            f.file_name = path
                .file_name()
                .ok_or("Archivo inválido")?
                .to_string_lossy()
                .into();
            f.parent_dir = path
                .parent()
                .ok_or("Carpeta inválida")?
                .display()
                .to_string();
            f.stem = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into();
            f.detected = parser::parse_media_filename(path);
            f.episode_end = parser::episode_range(&f.stem).map(|r| r.1);
            f.signature = history::signature(path)?;
            tx.execute("DELETE FROM files WHERE path=?", [&old])?;
            removed.insert(old);
            pending.push(f);
        }
    }
    for f in &pending {
        tx.execute(
            "INSERT OR REPLACE INTO files VALUES(?,?,?)",
            params![
                norm(&f.full_path),
                norm(&f.parent_dir),
                serde_json::to_string(&f)?
            ],
        )?;
    }
    tx.commit()?;
    Ok(Update::Delta(removed, pending))
}
// The previous catalogue remains readable by the 1.x installation.
pub fn import_previous(db: &mut Connection, dir: &Path) -> Result<()> {
    let Some(parent) = dir.parent() else {
        return Ok(());
    };
    let path = parent.join("catalog.sqlite3");
    if !path.try_exists()? || db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? >= 1
    {
        return Ok(());
    }
    let old = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let tx = db.transaction()?;
    let extensions = gestormedia_core::scanner::default_video_extensions();
    {
        let mut insert = tx.prepare("INSERT OR IGNORE INTO files VALUES(?,?,?)")?;
        let mut query = old.prepare("SELECT payload FROM indexed WHERE pending=0")?;
        for row in query.query_map([], |r| r.get::<_, String>(0))? {
            let entry: gestormedia_core::inventory::Entry = serde_json::from_str(&row?)?;
            let f = entry.file;
            if entry.pending
                || !extensions.contains(&f.extension.to_lowercase())
                || norm(&f.parent_dir).contains(".gestormedia-cuarentena")
            {
                continue;
            }
            insert.execute(params![
                norm(&f.full_path),
                norm(&f.parent_dir),
                serde_json::to_string(&f)?
            ])?;
        }
    }
    let mut q = old.prepare("SELECT id,data FROM metadata")?;
    for row in q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
        let (id, raw) = row?;
        let Ok((series, name, year)) = serde_json::from_str::<(bool, String, String)>(&id) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let Ok(info) = serde_json::from_value::<Meta>(value.get("info").unwrap_or(&value).clone())
        else {
            continue;
        };
        if info.title.trim().is_empty() {
            continue;
        }
        let title = if !series && !year.is_empty() {
            format!("{name} ({year})")
        } else {
            name
        };
        tx.execute(
            "INSERT OR IGNORE INTO meta VALUES(?,?)",
            params![
                format!("{series}:{}", title.to_lowercase()),
                serde_json::to_string(&info)?
            ],
        )?;
    }
    tx.execute_batch("PRAGMA user_version=1")?;
    tx.commit()?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use gestormedia_core::{cleanup, inventory, scanner, transfer};
    use std::fs;
    #[test]
    fn exclusions() {
        let mut prefs = Settings::default();
        assert!(prefs.local("Media/animados/Extras"));
        assert!(!prefs.local("Media/Animados largos"));
        prefs.exclusions = vec!["Media/Local".into()];
        assert!(prefs.local("Media/LOCAL/T1"));
        assert!(!prefs.local("Media/Locales"));
    }
    #[test]
    fn damaged_rows_do_not_block_the_library_or_erase_preferences() -> Result<()> {
        let db = Connection::open_in_memory()?;
        db.execute_batch(
            "CREATE TABLE files(path TEXT,parent TEXT,json TEXT);
             CREATE TABLE prefs(id INTEGER PRIMARY KEY,json TEXT NOT NULL);
             CREATE TABLE meta(id TEXT,json TEXT);
             INSERT INTO files VALUES('a','','{');
             INSERT INTO meta VALUES('x','{'),('y','{\"title\":\"Mar\"}');",
        )?;
        let library = load(&db)?;
        assert_eq!((library.files.len(), library.damaged), (0, 2));
        assert_eq!(library.info["y"].title, "Mar");

        assert!(preferences(&db)?.1.is_none());
        let saved = Settings {
            prefer_list: true,
            ..Default::default()
        };
        db.execute(
            "INSERT INTO prefs VALUES(1,?)",
            [serde_json::to_string(&saved)?],
        )?;
        let (prefs, notice) = preferences(&db)?;
        assert!(prefs.prefer_list && notice.is_none());
        db.execute("UPDATE prefs SET json='{\"motion\":7}' WHERE id=1", [])?;
        let (prefs, notice) = preferences(&db)?;
        assert!(!prefs.prefer_list && notice.is_some());
        let copy: String = db.query_row("SELECT json FROM prefs WHERE id=2", [], |r| r.get(0))?;
        assert_eq!(copy, "{\"motion\":7}");
        Ok(())
    }
    #[test]
    fn search_ignores_accents_and_sorts_them_in_place() {
        assert_eq!(fold("PELÍCULA Ñandú"), "pelicula nandu");
        assert_eq!(fold("pel\u{ed}cula"), fold("peli\u{301}cula"));
        let work = |title: &str| model::Work {
            title: title.into(),
            series: false,
            seasons: Default::default(),
        };
        let titles: Vec<_> = model::sorted(vec![work("Zorro"), work("Élite"), work("Duna")])
            .into_iter()
            .map(|w| w.title)
            .collect();
        assert_eq!(titles, ["Duna", "Élite", "Zorro"]);
        let w = work("Duna");
        let mut meta = Meta::default();
        assert_eq!(title(&w, Some(&meta)), "Duna");
        meta.title = "Dune".into();
        assert_eq!(title(&w, Some(&meta)), "Dune");
    }
    #[test]
    fn reopen_relocate_quarantine() -> Result<()> {
        let dir = std::env::current_dir()?.join(format!(
            "gm-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::create_dir(&dir)?;
        let data = dir.join("datos");
        let first = dir.join("Puerto T1");
        let other = dir.join("Peliculas");
        let dest = dir.join("destino");
        fs::create_dir_all(&first)?;
        fs::create_dir(&other)?;
        fs::create_dir(&dest)?;
        let episode = first.join("1x01 - Inicio.mp4");
        let film = other.join("211 [2018].mpg");
        let note = first.join("serie.nfo");
        for f in [&episode, &film, &note] {
            fs::write(f, b"test")?
        }
        let scan = |path: &Path| {
            scanner::scan_directory(&scanner::ScanOptions {
                directory: path.display().to_string(),
                recursive: true,
                extensions: scanner::default_video_extensions(),
            })
        };
        let old_dir = dir.join("old");
        fs::create_dir(&old_dir)?;
        let old = Connection::open(old_dir.join("catalog.sqlite3"))?;
        old.execute_batch("CREATE TABLE indexed(payload TEXT,pending INTEGER); CREATE TABLE metadata(id TEXT,data TEXT);")?;
        let entry = inventory::Entry {
            pending: false,
            file: scan(&first)?.files.remove(0),
            nfo: None,
        };
        old.execute(
            "INSERT INTO indexed VALUES(?,0)",
            [serde_json::to_string(&entry)?],
        )?;
        old.execute(
            "INSERT INTO metadata VALUES(?,?)",
            params![r#"[true,"costa", ""]"#, r#"{"info":{"title":"Costa"}}"#],
        )?;
        let native = old_dir.join("Nativo");
        let mut target = db(&native)?;
        import_previous(&mut target, &native)?;
        assert_eq!(load(&target)?.files.len(), 1);
        assert_eq!(load(&target)?.info["true:costa"].title, "Costa");
        target.execute("DELETE FROM files", [])?;
        import_previous(&mut target, &native)?;
        assert!(load(&target)?.files.is_empty());
        drop(target);
        drop(old);
        let mut conn = db(&data)?;
        let mut a = Collection::default();
        a.update(index(&mut conn, &scan(&first)?, false)?);
        assert_eq!(a.works.len(), load(&conn)?.works.len());
        let id = key(&a.works[0]);
        record(
            &conn,
            &id,
            &Meta {
                title: "Puerto".into(),
                genre: "Drama".into(),
                ..Default::default()
            },
        )?;
        index(&mut conn, &scan(&other)?, true)?;
        drop(conn);
        let mut conn = db(&data)?;
        let mut both = load(&conn)?;
        assert_eq!(both.works.len(), 2);
        assert_eq!(both.info[&id].genre, "Drama");
        let hit = cleanup::search(&first, vec![".nfo".into()], &|| true, &|_, _, _| {})?
            .rows
            .remove(0);
        assert!(inventory::clean(&data, vec![(hit.path, hit.stamp)], "stage")?.is_empty());
        assert!(!note.exists());
        assert!(episode.exists());
        let b = inventory::bins(&data)?.remove(0);
        assert!(inventory::clean(&data, vec![(b.id, String::new())], "restore")?.is_empty());
        assert_eq!(fs::read(&note)?, b"test");
        let to = dest.join(film.file_name().unwrap());
        let item = transfer::Item {
            from: film.clone(),
            to: to.clone(),
            stamp: history::signature(&film)?,
        };
        transfer::run(&data, vec![item], String::new(), "start".into(), &|| true)?;
        both.update(moved(
            &mut conn,
            &[(film.display().to_string(), to.display().to_string())],
        )?);
        assert_eq!(both.search, load(&conn)?.search);
        assert!(both.files.iter().any(|f| Path::new(&f.full_path) == to));
        assert!(load(&conn)?
            .files
            .iter()
            .any(|f| Path::new(&f.full_path) == to));
        let job = transfer::jobs(&data)?.remove(0);
        transfer::run(&data, vec![], job.id, "undo".into(), &|| true)?;
        moved(
            &mut conn,
            &[(to.display().to_string(), film.display().to_string())],
        )?;
        assert!(load(&conn)?
            .files
            .iter()
            .any(|f| Path::new(&f.full_path) == film));
        drop(conn);
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
#[cfg(test)]
#[test]
fn incremental_catalogue_matches_full_load() -> Result<()> {
    let root = std::env::temp_dir().join(format!("gm-delta-{}", std::process::id()));
    let mut conn = db(&root)?;
    let mut scan = ScanResult {
        directory: "Media".into(),
        folder_name: "Media".into(),
        files: Vec::new(),
        warnings: Vec::new(),
        suggested_title: String::new(),
        suggested_season: 1,
    };
    for i in 0..20000 {
        let stem = format!("Colección {i:05}");
        let name = format!("{stem}.mp4");
        scan.files.push(ScannedFile {
            id: i.to_string(),
            full_path: format!("Media/{name}"),
            parent_dir: "Media".into(),
            file_name: name,
            stem: stem.clone(),
            extension: "mp4".into(),
            signature: String::new(),
            episode_end: None,
            modified: 0,
            size_bytes: 0,
            detected: parser::ParsedMediaInfo {
                name: stem,
                season: None,
                episode: None,
            },
        });
    }
    let mut live = Collection::default();
    live.update(index(&mut conn, &scan, true)?);
    scan.files.truncate(20);
    scan.warnings.push("Lectura parcial".into());
    let start = std::time::Instant::now();
    live.update(index(&mut conn, &scan, false)?);
    let delta = start.elapsed();
    let start = std::time::Instant::now();
    let fresh = load(&conn)?;
    eprintln!(
        "20/20000 incremental {:?}, recarga {:?}",
        delta,
        start.elapsed()
    );
    assert_eq!(live.search, fresh.search);
    assert_eq!(live.files.len(), 20000);
    scan.warnings.clear();
    live.update(index(&mut conn, &scan, false)?);
    assert_eq!(live.search, load(&conn)?.search);
    assert_eq!(live.files.len(), 20);
    drop(conn);
    std::fs::remove_dir_all(root)?;
    Ok(())
}
