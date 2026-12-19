use crate::{
    history::signature,
    inventory::{check_link, protected, safe},
    shelf,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Serialize)]
pub struct Hit {
    pub id: String,
    pub path: String,
    pub stamp: String,
    pub bytes: u64,
    pub modified: u64,
    pub files: Option<usize>,
}
#[derive(Serialize, Default)]
pub struct Report {
    pub rows: Vec<Hit>,
    pub warnings: Vec<String>,
}
fn trick(p: &Path) -> bool {
    p.file_name()
        .is_some_and(|n| n.to_string_lossy().to_lowercase().ends_with(".trickplay"))
}
pub fn safe_input(p: &Path) -> Result<()> {
    if trick(p) {
        safe(p.parent().ok_or("Ruta no válida")?)?;
        check_link(p)?;
        shelf::outside(p)?;
        Ok(())
    } else {
        safe(p)
    }
}
struct Tree {
    hash: Sha256,
    bytes: u64,
    files: Vec<(PathBuf, String)>,
    dirs: Vec<PathBuf>,
}
impl Tree {
    fn walk(&mut self, root: &Path, dir: &Path, active: &dyn Fn() -> bool) -> Result<()> {
        if shelf::installation(dir) {
            return Err("Contiene una instalación protegida".into());
        }
        check_link(dir)?;
        let mut entries = fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            if !active() {
                return Err("Cancelado".into());
            }
            let path = e.path();
            if protected(&path) || e.file_name().to_string_lossy().starts_with('.') {
                return Err("Contiene datos protegidos".into());
            }
            check_link(&path)?;
            let rel = path
                .strip_prefix(root)?
                .to_str()
                .ok_or("Nombre incompatible")?;
            self.hash.update(rel.as_bytes());
            self.hash.update([0]);
            let meta = e.metadata()?;
            if meta.is_dir() {
                self.walk(root, &path, active)?
            } else {
                let ext = path
                    .extension()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_lowercase();
                if ![
                    "jpg",
                    "jpeg",
                    "png",
                    "webp",
                    "bif",
                    "avif",
                    "jxl",
                    "trickplay",
                ]
                .contains(&ext.as_str())
                {
                    return Err(
                        format!("Contenido ajeno a las miniaturas · {}", path.display()).into(),
                    );
                }
                let sig = signature(&path)?;
                self.hash.update(sig.as_bytes());
                self.hash.update([0]);
                self.bytes += meta.len();
                self.files.push((path, sig))
            }
        }
        self.dirs.push(dir.to_owned());
        Ok(())
    }
    fn read(p: &Path, active: &dyn Fn() -> bool) -> Result<Self> {
        let mut tree = Self {
            hash: Sha256::new(),
            bytes: 0,
            files: vec![],
            dirs: vec![],
        };
        tree.walk(p, p, active)?;
        Ok(tree)
    }
    fn stamp(&self) -> String {
        let digest: String = self
            .hash
            .clone()
            .finalize()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!("trick:{}:{digest}", self.files.len())
    }
}
pub fn measure(path: &Path, active: &dyn Fn() -> bool) -> Result<(String, u64, Option<usize>)> {
    if path.is_dir() {
        let tree = Tree::read(path, active)?;
        Ok((tree.stamp(), tree.bytes, Some(tree.files.len())))
    } else {
        Ok((signature(path)?, path.metadata()?.len(), None))
    }
}
pub fn purge(p: &Path, stamp: &str) -> Result<()> {
    if !stamp.starts_with("trick:") {
        fs::remove_file(p)?;
        return Ok(());
    }
    let tree = Tree::read(p, &|| true)?;
    if tree.stamp() != stamp {
        return Err("La carpeta cambió".into());
    }
    for (path, sig) in tree.files {
        for parent in path.ancestors().take_while(|a| a.starts_with(p)) {
            check_link(parent)?
        }
        if signature(&path)? != sig {
            return Err("La miniatura cambió".into());
        }
        fs::remove_file(path)?;
    }
    for dir in tree.dirs {
        fs::remove_dir(dir)?
    }
    Ok(())
}
pub fn search(
    root: &Path,
    patterns: Vec<String>,
    active: &dyn Fn() -> bool,
    progress: &dyn Fn(&Path, usize, usize),
) -> Result<Report> {
    safe(root)?;
    let mut filters = vec![];
    for raw in patterns {
        let pattern = raw.trim().to_lowercase();
        let text = pattern.trim_start_matches('*');
        if text.is_empty()
            || text == "."
            || text.len() > 180
            || text.contains(['*', '?', '/', '\\', ':', '|', '<', '>'])
            || pattern.starts_with("**")
        {
            return Err("Usa .nfo, thumb.jpg o *-thumb.jpg".into());
        }
        let suffix = pattern.starts_with('*') || text.starts_with('.') || !text.contains('.');
        let value = if !text.contains('.') && !pattern.starts_with('*') {
            format!(".{text}")
        } else {
            text.to_string()
        };
        filters.push((suffix, value));
    }
    if filters.is_empty() {
        return Err("Indica un nombre o extensión".into());
    }
    let folders = filters.iter().any(|(_, v)| v == ".trickplay");
    let mut report = Report::default();
    let mut queue = vec![root.to_owned()];
    let mut count = 0;
    while let Some(dir) = queue.pop() {
        if !active() {
            return Err("Cancelado".into());
        }
        if shelf::installation(&dir) {
            continue;
        }
        let entries = match fs::read_dir(&dir) {
            Ok(v) => v,
            Err(e) => {
                report.warnings.push(format!("{} · {e}", dir.display()));
                continue;
            }
        };
        for ent in entries {
            if !active() {
                return Err("Cancelado".into());
            }
            count += 1;
            if count % 256 == 0 {
                progress(&dir, count, report.rows.len())
            }
            let e = match ent {
                Ok(e) => e,
                Err(e) => {
                    report.warnings.push(e.to_string());
                    continue;
                }
            };
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_lowercase();
            if protected(&p) || (name.starts_with('.') && !(folders && name == ".trickplay")) {
                continue;
            }
            if check_link(&p).is_err() {
                continue;
            }
            if p.is_dir() {
                if !trick(&p) {
                    queue.push(p);
                    continue;
                }
                if !folders {
                    continue;
                }
            } else if !filters.iter().any(|(suffix, pattern)| {
                if *suffix {
                    name.ends_with(pattern)
                } else {
                    name == *pattern
                }
            }) {
                continue;
            }
            let add = || -> Result<Hit> {
                let path = p.to_str().ok_or("Ruta incompatible")?.to_string();
                let (stamp, bytes, files) = measure(&p, active)?;
                let modified = p
                    .metadata()?
                    .modified()?
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                Ok(Hit {
                    id: path.clone(),
                    path,
                    stamp,
                    bytes,
                    modified,
                    files,
                })
            };
            match add() {
                Ok(hit) => report.rows.push(hit),
                Err(e) => report.warnings.push(format!("{} · {e}", p.display())),
            }
        }
    }
    report.rows.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(report)
}
#[test]
fn exact_and_cache_roundtrip() -> Result<()> {
    use crate::inventory::{bins, clean};
    let root = std::env::current_dir()?.join(uuid::Uuid::new_v4().to_string());
    let dir = root.join("media");
    let cache = dir.join("A.trickplay");
    fs::create_dir_all(cache.join("320"))?;
    fs::write(cache.join("320/0.jpg"), "test")?;
    fs::create_dir(dir.join("B.trickplay"))?;
    fs::write(dir.join("B.trickplay/video.mp4"), "protected")?;
    for name in ["THUMB.jpg", "A-thumb.jpg", "tvshow.nfo.bak", "A.NFO"] {
        fs::write(dir.join(name), "test")?;
    }
    let scan = || {
        search(
            &dir,
            vec!["thumb.jpg".into(), ".trickplay".into(), "*.nfo".into()],
            &|| true,
            &|_, _, _| {},
        )
    };
    let result = scan()?;
    assert_eq!(result.rows.len(), 3);
    assert_eq!(result.warnings.len(), 1);
    let item = result.rows.iter().find(|h| h.files == Some(1)).unwrap();
    fs::write(cache.join("320/1.jpg"), "test")?;
    assert_eq!(
        clean(
            &root,
            vec![(item.path.clone(), item.stamp.clone())],
            "stage"
        )?
        .len(),
        1
    );
    for action in ["restore", "purge"] {
        let item = scan()?
            .rows
            .into_iter()
            .find(|h| h.files == Some(2))
            .unwrap();
        assert!(clean(&root, vec![(item.path, item.stamp)], "stage")?.is_empty());
        assert!(!cache.exists());
        let bin = bins(&root)?.pop().unwrap();
        assert_eq!(bin.files, Some(2));
        assert!(clean(&root, vec![(bin.id, String::new())], action)?.is_empty());
        assert_eq!(cache.exists(), action == "restore");
    }
    assert!(dir.join("B.trickplay/video.mp4").exists());
    fs::remove_dir_all(root)?;
    Ok(())
}
