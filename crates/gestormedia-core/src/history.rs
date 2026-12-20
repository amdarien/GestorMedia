#[path="episode_files.rs"]
mod episode_files;
pub use episode_files::missing_notes;
use super::renamer::{
    build_preview, move_new, prepare, run_moves, ApplyRenameResult, RenameBatchRecord,
    RenamePreviewRequest,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub fn signature(path: &Path) -> io::Result<String> {
    if crate::shelf::inside(path) {
        return Err(io::Error::other("Instalación protegida"));
    }
    let file = fs::File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(io::Error::other("No es un archivo regular"));
    }
    #[cfg(windows)]
    let key = {
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::Storage::FileSystem::{
            GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        };
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // The file is open and info is writable for the duration of the call.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // Windows can inherit the previous destination's creation time on a swap.
        format!(
            "{}:{}:{}",
            info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
        )
    };
    #[cfg(unix)]
    let key = {
        use std::os::unix::fs::MetadataExt;
        format!("{}:{}", meta.dev(), meta.ino())
    };
    let modified = meta
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as i128)
        .unwrap_or_else(|e| -(e.duration().as_nanos() as i128));
    Ok(format!("{key}:{}:{modified}", meta.len()))
}

#[derive(Serialize, Deserialize)]
struct Pending {
    id: String,
    undo: bool,
    paths: Vec<(PathBuf, PathBuf, PathBuf)>,
    stamps: Vec<String>,
}

fn save(path: &Path, data: &impl Serialize) -> io::Result<()> {
    let tmp = path.with_extension("new");
    let mut f = fs::File::create(&tmp)?;
    f.write_all(&serde_json::to_vec(data)?)?;
    f.sync_all()?;
    drop(f);
    fs::rename(tmp, path)
}

pub struct Store {
    _lock: fs::File,
    db: rusqlite::Connection,
    journal: PathBuf,
    indexed: bool,
    pub records: Vec<RenameBatchRecord>,
}

impl Store {
    pub fn open(dir: &Path) -> io::Result<Self> {
        Self::connect(dir, true)
    }

    // Each desktop command opens a new connection. Keep old payloads on disk.
    pub fn for_command(dir: &Path) -> io::Result<Self> {
        Self::connect(dir, false)
    }

    fn connect(dir: &Path, full: bool) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let lock = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("changes.lock"))?;
        lock.try_lock()
            .map_err(|_| io::Error::other("Hay otra operación en curso. Vuelve a intentarlo."))?;
        let history = dir.join("rename_history.json");
        let journal = dir.join("pending.json");
        let mut db =
            rusqlite::Connection::open(dir.join("library.sqlite3")).map_err(io::Error::other)?;
        db.execute_batch("PRAGMA synchronous=FULL; CREATE TABLE IF NOT EXISTS batches(seq INTEGER PRIMARY KEY, id TEXT UNIQUE NOT NULL, payload TEXT NOT NULL);").map_err(io::Error::other)?;
        let version: i64 = db
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .map_err(io::Error::other)?;
        if version > 1 {
            return Err(io::Error::other(
                "La base pertenece a una versión posterior",
            ));
        }
        if version == 0 {
            let records: Vec<RenameBatchRecord> = match fs::read(&history) {
                Ok(data) => serde_json::from_slice(&data).map_err(|_| {
                    io::Error::other(format!(
                        "Historial dañado. Se conserva sin cambios en {}",
                        history.display()
                    ))
                })?,
                Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
                Err(e) => return Err(e),
            };
            let tx = db.transaction().map_err(io::Error::other)?;
            for b in records {
                tx.execute(
                    "INSERT INTO batches(id,payload) VALUES(?1,?2)",
                    rusqlite::params![b.batch_id, serde_json::to_string(&b)?],
                )
                .map_err(io::Error::other)?;
            }
            tx.execute_batch("PRAGMA user_version=1")
                .map_err(io::Error::other)?;
            tx.commit().map_err(io::Error::other)?;
        }
        let mut records = Vec::<RenameBatchRecord>::new();
        if full {
            let mut stmt = db
                .prepare("SELECT payload FROM batches ORDER BY seq")
                .map_err(io::Error::other)?;
            let rows = stmt
                .query_map([], |row| row.get::<_, String>(0))
                .map_err(io::Error::other)?;
            for row in rows {
                records.push(serde_json::from_str(&row.map_err(io::Error::other)?)?);
            }
        }
        let store = Self {
            indexed: false,
            _lock: lock,
            db,
            journal,
            records,
        };
        if store.journal.try_exists()? {
            let pending: Pending = serde_json::from_slice(&fs::read(&store.journal)?)?;
            let present: bool = store
                .db
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM batches WHERE id=?1)",
                    [&pending.id],
                    |r| r.get(0),
                )
                .map_err(io::Error::other)?;
            if present == pending.undo {
                pending.restore().map_err(|e| {
                    io::Error::other(format!(
                        "Recuperación pendiente. Comprueba las unidades y permisos. {} · {e}",
                        store.journal.display()
                    ))
                })?;
            }
            fs::remove_file(&store.journal)?;
        }
        Ok(store)
    }

    pub fn page(&self, offset: usize, limit: usize) -> io::Result<(usize, Vec<RenameBatchRecord>)> {
        let total = self
            .db
            .query_row("SELECT count(*) FROM batches", [], |r| r.get(0))
            .map_err(io::Error::other)?;
        let mut stmt = self
            .db
            .prepare("SELECT payload FROM batches ORDER BY seq DESC LIMIT ? OFFSET ?")
            .map_err(io::Error::other)?;
        let rows = stmt
            .query_map([limit.clamp(1, 20), offset], |r| r.get::<_, String>(0))
            .map_err(io::Error::other)?;
        let mut records = Vec::new();
        for row in rows {
            records.push(serde_json::from_str(&row.map_err(io::Error::other)?)?);
        }
        Ok((total, records))
    }

    pub fn apply(&mut self, req: &RenamePreviewRequest) -> io::Result<ApplyRenameResult> {
        self.apply_checked(req, None)
    }
    pub fn apply_checked(
        &mut self,
        req: &RenamePreviewRequest,
        expected: Option<&super::renamer::RenamePreviewResult>,
    ) -> io::Result<ApplyRenameResult> {
        let actual = build_preview(req);
        if let Some(preview) = expected {
            if !actual.can_apply
                || actual
                    .items
                    .iter()
                    .map(|f| (&f.target_path, &f.status))
                    .ne(preview.items.iter().map(|f| (&f.target_path, &f.status)))
            {
                return Err(io::Error::other(
                    "La carpeta cambió. Repite la vista previa.",
                ));
            }
        }
        let mut result = prepare(&actual, &req.pattern).map_err(io::Error::other)?;
        let signatures: HashMap<_, _> = req
            .items
            .iter()
            .map(|i| (&i.source_path, &i.signature))
            .collect();
        for op in &mut result.batch.operations {
            op.signature = signatures[&op.from_path].clone();
        }
        self.commit(&result.batch, false)?;
        Ok(result)
    }

    pub fn undo(&mut self, id: &str) -> io::Result<usize> {
        let batch: RenameBatchRecord = self
            .db
            .query_row(
                "SELECT payload FROM batches WHERE seq=(SELECT max(seq) FROM batches) AND id=?",
                [id],
                |r| r.get::<_, String>(0),
            )
            .map_err(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => {
                    io::Error::other("El historial ha cambiado. Revisa el último lote.")
                }
                other => io::Error::other(other),
            })
            .and_then(|json| Ok(serde_json::from_str(&json)?))?;
        if batch.batch_id != id {
            return Err(io::Error::other("El historial no coincide con el lote."));
        }
        self.commit(&batch, true)?;
        self.undo_notes(id);
        Ok(batch.operations.len())
    }

    pub fn quarantine(&mut self, path: &str, keep: &str) -> io::Result<String> {
        use std::io::Read;
        let src = Path::new(path);
        let other = Path::new(keep);
        let stamp = signature(src)?;
        let retained = signature(other)?;
        if stamp == retained || !fs::symlink_metadata(other)?.is_file() || !other.is_absolute() {
            return Err(io::Error::other("Se requieren dos archivos independientes"));
        }
        let mut a = fs::File::open(src)?;
        let mut b = fs::File::open(other)?;
        let mut left = a.metadata()?.len();
        if left == 0 || left != b.metadata()?.len() {
            return Err(io::Error::other("Tamaños distintos o vacíos"));
        }
        let mut x = vec![0; 262144];
        let mut y = x.clone();
        while left > 0 {
            let n = left.min(x.len() as u64) as usize;
            a.read_exact(&mut x[..n])?;
            b.read_exact(&mut y[..n])?;
            if x[..n] != y[..n] {
                return Err(io::Error::other("Las copias ya no coinciden"));
            }
            left -= n as u64;
        }
        if signature(other)? != retained {
            return Err(io::Error::other("La copia conservada ha cambiado"));
        }
        let dst = src.with_file_name(".GestorMedia-Cuarentena").join(
            src.file_name()
                .ok_or_else(|| io::Error::other("Nombre inválido"))?,
        );
        if dst.try_exists()? {
            return Err(io::Error::other(
                "Ya existe una copia en cuarentena con ese nombre",
            ));
        }
        let id = Uuid::new_v4().to_string();
        let batch = RenameBatchRecord {
            batch_id: id.clone(),
            pattern: "Cuarentena".into(),
            timestamp_unix: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            operations: vec![crate::renamer::RenameOperation {
                from_path: path.into(),
                to_path: dst.to_string_lossy().into_owned(),
                signature: stamp,
            }],
        };
        self.commit(&batch, false)?;
        Ok(id)
    }

    fn commit(&mut self, batch: &RenameBatchRecord, undo: bool) -> io::Result<()> {
        if self.journal.try_exists()? {
            return Err(io::Error::other(
                "Reabre el historial para recuperar el lote pendiente.",
            ));
        }
        for op in &batch.operations {
            crate::shelf::outside(Path::new(&op.from_path))?;
            crate::shelf::outside(Path::new(&op.to_path))?;
        }
        let dir = self.journal.parent().unwrap();
        let catalog = dir.join("catalog.sqlite3");
        if !self.indexed && catalog.try_exists()? {
            drop(crate::inventory::db(dir).map_err(io::Error::other)?);
            self.db
                .execute("ATTACH DATABASE ? AS media", [catalog.to_string_lossy()])
                .map_err(io::Error::other)?;
            self.indexed = true;
        }
        let pending = Pending::new(batch, undo)?;
        save(&self.journal, &pending)?;
        if let Err(err) = run_moves(&pending.paths, move_new) {
            pending.restore()?;
            fs::remove_file(&self.journal)?;
            return Err(err);
        }
        if undo {
            self.records.pop();
        } else {
            self.records.push(batch.clone());
        }
        let update = (|| -> io::Result<()> {
            let tx = self.db.transaction().map_err(io::Error::other)?;
            if undo {
                tx.execute("DELETE FROM batches WHERE id=?1", [&batch.batch_id])
                    .map_err(io::Error::other)?;
            } else {
                tx.execute(
                    "INSERT INTO batches(id,payload) VALUES(?1,?2)",
                    rusqlite::params![batch.batch_id, serde_json::to_string(batch)?],
                )
                .map_err(io::Error::other)?;
            }
            if self.indexed {
                update_inventory(&tx, &pending).map_err(io::Error::other)?;
            }
            tx.commit().map_err(io::Error::other)
        })();
        if let Err(e) = update {
            if undo {
                self.records.push(batch.clone());
            } else {
                self.records.pop();
            }
            pending.restore()?;
            fs::remove_file(&self.journal)?;
            return Err(io::Error::other(format!(
                "Cambios revertidos. No se pudo guardar el historial: {e}"
            )));
        }
        // A committed journal is discarded on the next open if cleanup fails.
        let _ = fs::remove_file(&self.journal);
        Ok(())
    }
}

fn verify_folder(from: &Path, to: &Path, undo: bool) -> io::Result<()> {
    let (base, child) = if undo {
        (to.parent(), from.parent())
    } else {
        (from.parent(), to.parent())
    };
    if base == child {
        return Ok(());
    }
    let child = child.ok_or_else(|| io::Error::other("Ruta sin carpeta"))?;
    let valid = child
        .file_name()
        .and_then(|v| v.to_str())
        .and_then(|v| v.strip_prefix("Temporada "))
        .is_some_and(|n| n.len() >= 2 && n.bytes().all(|c| c.is_ascii_digit()));
    if child.parent() != base || (!valid && !child.ends_with(".GestorMedia-Cuarentena") && !child.ends_with("Error")) {
        return Err(io::Error::other("Destino fuera de la carpeta de temporada"));
    }
    if !undo && !child.try_exists()? {
        fs::create_dir(child)?;
    }
    let meta = fs::symlink_metadata(child)?;
    if !meta.is_dir() || meta.is_symlink() {
        return Err(io::Error::other("Carpeta de temporada no válida"));
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other("La carpeta es un enlace"));
        }
    }
    Ok(())
}

impl Pending {
    fn new(batch: &RenameBatchRecord, undo: bool) -> io::Result<Self> {
        let mut paths = vec![];
        let mut stamps = vec![];
        let mut seen = HashSet::new();
        for op in &batch.operations {
            let (a, b) = if undo {
                (&op.to_path, &op.from_path)
            } else {
                (&op.from_path, &op.to_path)
            };
            let src = PathBuf::from(a);
            let dst = PathBuf::from(b);
            if op.signature.is_empty() {
                return Err(io::Error::other(
                    "Lote antiguo sin datos de identidad. Solo se puede consultar.",
                ));
            }
            if !src.is_absolute()
                || !dst.is_absolute()
                || !fs::symlink_metadata(&src)?.is_file()
                || signature(&src)? != op.signature
                || !seen.insert(&op.signature)
            {
                return Err(io::Error::other(format!(
                    "Archivo modificado, repetido o ruta no válida. Vuelve a escanear: {a}"
                )));
            }
            verify_folder(&src, &dst, undo)?;
            let tmp = src.with_file_name(format!(".__gestormedia_tmp_{}", Uuid::new_v4().simple()));
            paths.push((src, tmp, dst));
            stamps.push(op.signature.clone());
        }
        Ok(Self {
            id: batch.batch_id.clone(),
            undo,
            paths,
            stamps,
        })
    }

    fn restore(&self) -> io::Result<()> {
        if self.paths.len() != self.stamps.len() {
            return Err(io::Error::other("Registro incompleto"));
        }
        let mut remaining = vec![];
        for ((src, tmp, dst), stamp) in self.paths.iter().zip(&self.stamps) {
            verify_folder(src, dst, self.undo)?;
            let matches = |path: &Path| signature(path).is_ok_and(|s| s == *stamp);
            if matches(src) {
                continue;
            }
            if !matches(tmp) {
                if !matches(dst) {
                    return Err(io::Error::other(format!(
                        "No se identifica {}",
                        src.display()
                    )));
                }
                move_new(dst, tmp)?;
            }
            remaining.push((tmp, src));
        }
        for (tmp, src) in remaining {
            move_new(tmp, src)?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::renamer::RenameOperation;
    #[test]
    #[ignore = "timing fixture"]
    fn rename_timing() -> io::Result<()> {
        let root = std::env::current_dir()?.join(Uuid::new_v4().to_string());
        fs::create_dir(&root)?;
        let mut operations = vec![];
        for i in 1..=100 {
            let path = root.join(format!("Test S01E{i:03}.mp4"));
            fs::write(&path, b"test")?;
            operations.push(RenameOperation {
                from_path: path.to_string_lossy().into(),
                to_path: root
                    .join(format!("01-{i:03}-Test.mp4"))
                    .to_string_lossy()
                    .into(),
                signature: signature(&path)?,
            });
        }
        crate::inventory::scan(
            &root,
            root.to_string_lossy().into(),
            vec!["mp4".into()],
            true,
            &|| true,
        )
        .map_err(io::Error::other)?;
        crate::inventory::db(&root).unwrap().execute_batch("WITH RECURSIVE n(x) AS (SELECT 1 UNION ALL SELECT x+1 FROM n WHERE x<50000) INSERT INTO indexed SELECT 'demo','path/'||x,'stamp/'||x,0,'{}' FROM n").unwrap();
        let batch = RenameBatchRecord {
            batch_id: "timing".into(),
            pattern: "test".into(),
            timestamp_unix: 1,
            operations,
        };
        let start = std::time::Instant::now();
        Store::open(&root)?.commit(&batch, false)?;
        let applied = start.elapsed();
        let start = std::time::Instant::now();
        Store::open(&root)?.undo("timing")?;
        eprintln!(
            "100 files, 50k other entries: rename {:?}, undo {:?}",
            applied,
            start.elapsed()
        );
        for op in batch.operations {
            assert_eq!(signature(Path::new(&op.from_path))?, op.signature)
        }
        fs::remove_dir_all(root)
    }

    #[test]
    fn history_pages_and_repeated_folders() -> io::Result<()> {
        let root = std::env::current_dir()?.join(Uuid::new_v4().to_string());
        fs::create_dir(&root)?;
        let mut store = Store::for_command(&root)?;
        let mut ids = vec![];
        for n in 0..24 {
            let dir = root.join(n.to_string());
            fs::create_dir(&dir)?;
            let path = dir.join("episode.mp4");
            fs::write(&path, b"test")?;
            let batch = RenameBatchRecord {
                batch_id: format!("folder{n}"),
                pattern: "episode".into(),
                timestamp_unix: n,
                operations: vec![RenameOperation {
                    from_path: path.to_string_lossy().into(),
                    to_path: dir.join("renamed.mp4").to_string_lossy().into(),
                    signature: signature(&path)?,
                }],
            };
            store.commit(&batch, false)?;
            ids.push(batch.batch_id);
            drop(store);
            store = Store::for_command(&root)?;
            assert!(store.records.is_empty());
        }
        let (total, page) = store.page(0, 100)?;
        assert_eq!((total, page.len()), (24, 20));
        assert_eq!(page[0].batch_id, ids[23]);
        assert_eq!(store.page(20, 20)?.1.len(), 4);
        assert!(store.undo(&ids[0]).is_err());
        for id in ids.iter().rev() {
            assert_eq!(store.undo(id)?, 1)
        }
        assert_eq!(store.page(0, 1)?.0, 0);
        drop(store);
        fs::remove_dir_all(root)
    }

    #[test]
    #[ignore = "performance comparison"]
    fn accumulated_history_timing() -> io::Result<()> {
        let root = std::env::current_dir()?.join(Uuid::new_v4().to_string());
        fs::create_dir(&root)?;
        let mut operations = vec![];
        for n in 0..20 {
            let path = root.join(format!("original{n}.mp4"));
            fs::write(&path, b"test")?;
            operations.push(RenameOperation {
                from_path: path.to_string_lossy().into(),
                to_path: root
                    .join(format!("renamed{n}.mp4"))
                    .to_string_lossy()
                    .into(),
                signature: signature(&path)?,
            })
        }
        let mut batch = RenameBatchRecord {
            batch_id: "active".into(),
            pattern: "episode".into(),
            timestamp_unix: 0,
            operations,
        };
        for prior in [0, 1000] {
            let mut store = Store::for_command(&root)?;
            let tx = store.db.transaction().unwrap();
            for i in 0..prior {
                batch.batch_id = format!("previous{i}");
                tx.execute(
                    "INSERT INTO batches(id,payload) VALUES(?,?)",
                    rusqlite::params![batch.batch_id, serde_json::to_string(&batch)?],
                )
                .unwrap();
            }
            tx.commit().unwrap();
            drop(store);
            batch.batch_id = "active".into();
            for fast in [false, true] {
                let mut times = vec![];
                for _ in 0..5 {
                    let start = std::time::Instant::now();
                    let mut store = if fast {
                        Store::for_command(&root)?
                    } else {
                        Store::open(&root)?
                    };
                    store.commit(&batch, false)?;
                    drop(store);
                    times.push(start.elapsed());
                    Store::for_command(&root)?.undo("active")?;
                }
                times.sort();
                eprintln!("prior={prior} fast={fast} median={:?}", times[2]);
            }
        }
        fs::remove_dir_all(root)
    }

    #[test]
    fn indexed_swap_undo() -> io::Result<()> {
        let root = std::env::current_dir()?.join(Uuid::new_v4().to_string());
        fs::create_dir(&root)?;
        let a = root.join("Test S01E01.mp4");
        let b = root.join("Test S01E02.mp4");
        fs::write(&a, b"one")?;
        fs::write(&b, b"two")?;
        let original = signature(&a)?;
        crate::inventory::scan(
            &root,
            root.to_string_lossy().into(),
            vec!["mp4".into()],
            true,
            &|| true,
        )
        .map_err(io::Error::other)?;
        let ops = [(&a, &b), (&b, &a)]
            .into_iter()
            .map(|(f, t)| RenameOperation {
                from_path: f.to_string_lossy().into(),
                to_path: t.to_string_lossy().into(),
                signature: signature(f).unwrap(),
            })
            .collect();
        let batch = RenameBatchRecord {
            batch_id: "swap".into(),
            pattern: "test".into(),
            timestamp_unix: 1,
            operations: ops,
        };
        let check = |path: &Path| {
            let catalog = crate::inventory::load(&root).unwrap();
            assert_eq!(catalog[0].entries.len(), 2);
            let entry = catalog[0]
                .entries
                .iter()
                .find(|e| e.file.signature == original)
                .unwrap();
            assert_eq!(Path::new(&entry.file.full_path), path);
            assert_eq!(entry.file.signature, signature(path).unwrap());
        };
        Store::open(&root)?.commit(&batch, false)?;
        check(&b);
        Store::open(&root)?.undo("swap")?;
        check(&a);
        fs::remove_dir_all(root)
    }
    struct Demo(PathBuf);
    impl Demo {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(Uuid::new_v4().to_string());
            fs::create_dir(&dir).unwrap();
            fs::write(dir.join("a"), b"uno").unwrap();
            fs::write(dir.join("b"), b"dos").unwrap();
            Self(dir)
        }
        fn batch(&self) -> RenameBatchRecord {
            let operations = [("a", "b"), ("b", "a")]
                .iter()
                .map(|(a, b)| RenameOperation {
                    from_path: self.0.join(a).to_string_lossy().into_owned(),
                    to_path: self.0.join(b).to_string_lossy().into_owned(),
                    signature: signature(&self.0.join(a)).unwrap(),
                })
                .collect();
            RenameBatchRecord {
                batch_id: "swap".into(),
                pattern: "demo".into(),
                timestamp_unix: 1,
                operations,
            }
        }
        fn check(&self, swapped: bool) {
            let (a, b) = if swapped {
                ("dos", "uno")
            } else {
                ("uno", "dos")
            };
            assert_eq!(fs::read_to_string(self.0.join("a")).unwrap(), a);
            assert_eq!(fs::read_to_string(self.0.join("b")).unwrap(), b);
        }
    }
    impl Drop for Demo {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    #[test]
    fn interrupted_apply_and_undo_recover_at_every_step() {
        for undo in [false, true] {
            for count in 0..=4 {
                let d = Demo::new();
                let batch = d.batch();
                let mut store = Store::open(&d.0).unwrap();
                if undo {
                    store.commit(&batch, false).unwrap();
                }
                let p = Pending::new(&batch, undo).unwrap();
                save(&store.journal, &p).unwrap();
                for (a, b) in p
                    .paths
                    .iter()
                    .map(|(a, t, _)| (a, t))
                    .chain(p.paths.iter().map(|(_, t, b)| (t, b)))
                    .take(count)
                {
                    move_new(a, b).unwrap();
                }
                drop(store);
                assert_eq!(Store::open(&d.0).unwrap().records.len(), usize::from(undo));
                d.check(undo);
                assert!(!d.0.join("pending.json").exists());
            }
        }
    }
    #[test]
    fn committed_journal_does_not_roll_back() {
        let d = Demo::new();
        let batch = d.batch();
        let pending = Pending::new(&batch, false).unwrap();
        let mut store = Store::open(&d.0).unwrap();
        store.commit(&batch, false).unwrap();
        save(&store.journal, &pending).unwrap();
        drop(store);
        let mut reopened = Store::open(&d.0).unwrap();
        d.check(true);
        assert!(reopened.undo("stale").is_err());
        assert_eq!(reopened.undo("swap").unwrap(), 2);
        d.check(false);
    }
    #[test]
    fn replaced_files_and_concurrent_writers_are_blocked() {
        let d = Demo::new();
        let mut store = Store::open(&d.0).unwrap();
        assert!(Store::open(&d.0).is_err());
        store.commit(&d.batch(), false).unwrap();
        fs::rename(d.0.join("a"), d.0.join("old")).unwrap();
        fs::write(d.0.join("a"), "new").unwrap();
        assert!(store.undo("swap").is_err());
        assert_eq!(fs::read_to_string(d.0.join("a")).unwrap(), "new");
    }
    #[test]
    fn migration_and_quarantine() {
        let d = Demo::new();
        let json = d.0.join("rename_history.json");
        save(&json, &vec![d.batch()]).unwrap();
        let mut store = Store::open(&d.0).unwrap();
        assert_eq!(store.records.len(), 1);
        let a = d.0.join("a");
        let b = d.0.join("b");
        assert!(store
            .quarantine(a.to_str().unwrap(), b.to_str().unwrap())
            .is_err());
        fs::write(&b, "uno").unwrap();
        let id = store
            .quarantine(a.to_str().unwrap(), b.to_str().unwrap())
            .unwrap();
        assert!(!a.exists() && b.exists());
        drop(store);
        let mut store = Store::open(&d.0).unwrap();
        assert_eq!(store.records.len(), 2);
        store.undo(&id).unwrap();
        assert!(json.exists() && a.exists() && b.exists());
    }
    #[test]
    fn bad_history_is_not_overwritten() {
        let d = Demo::new();
        let path = d.0.join("rename_history.json");
        fs::write(&path, "broken").unwrap();
        assert!(Store::open(&d.0).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), "broken");
    }
}
fn update_inventory(tx: &rusqlite::Transaction<'_>, p: &Pending) -> rusqlite::Result<()> {
    let mut changed = std::collections::HashSet::new();
    // Stage every key before writing destinations so swaps do not lose a row.
    let mut stage =
        tx.prepare("UPDATE media.indexed SET path=?1 WHERE path=?2 AND stamp=?3 RETURNING source")?;
    let mut staged = Vec::new();
    for ((from, temp, to), stamp) in p.paths.iter().zip(&p.stamps) {
        let sources = stage.query_map(
            rusqlite::params![temp.to_string_lossy(), from.to_string_lossy(), stamp],
            |row| row.get::<_, String>(0),
        )?;
        for s in sources {
            let source = s?;
            changed.insert(source.clone());
            staged.push((source, temp, to));
        }
    }
    if changed.is_empty() {
        return Ok(());
    }
    let mut finish=tx.prepare("UPDATE media.indexed SET path=?1,payload=json_set(payload,'$.file.fullPath',?1,'$.file.parentDir',?2,'$.file.fileName',?3,'$.file.stem',?4,'$.file.extension',?5) WHERE source=?7 AND path=?6")?;
    // Use the complete primary key instead of scanning the catalog for every temporary name.
    for (source, temp, to) in staged {
        finish.execute(rusqlite::params![
            to.to_string_lossy(),
            to.parent().unwrap().to_string_lossy(),
            to.file_name().unwrap().to_string_lossy(),
            to.file_stem().unwrap_or_default().to_string_lossy(),
            to.extension().unwrap_or_default().to_string_lossy(),
            temp.to_string_lossy(),
            source
        ])?;
    }
    for id in changed {
        tx.execute(
            "UPDATE media.sources SET data=json_set(data,'$.updated',unixepoch()) WHERE id=?",
            [id],
        )?;
    }
    Ok(())
}
