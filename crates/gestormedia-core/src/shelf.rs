use crate::history::signature;
use crate::inventory::{safe, Snapshot};
use crate::transfer::{self, Item};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::OnceLock,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

static ROOT: OnceLock<(String, String)> = OnceLock::new();
fn key(p: &Path) -> String {
    p.to_string_lossy()
        .replace('/', "\\")
        .trim_start_matches("\\\\?\\")
        .trim_end_matches('\\')
        .to_lowercase()
}
pub fn protect(path: &Path) -> io::Result<()> {
    let roots = (key(path), key(&path.canonicalize()?));
    ROOT.set(roots)
        .map_err(|_| io::Error::other("Ya se configuró la instalación"))
}
pub fn inside(p: &Path) -> bool {
    let Some((a, b)) = ROOT.get() else {
        return false;
    };
    let name = key(p);
    [a, b].iter().any(|base| {
        name.strip_prefix(base.as_str())
            .is_some_and(|tail| tail.is_empty() || tail.starts_with('\\'))
    })
}
// Also protect inactive portable copies, including installations from 1.8.0.
pub fn installation(path: &Path) -> bool {
    (path.join("GestorMedia.exe").is_file()
        || path.join("gestormedia-app.exe").is_file()
        || path.join("GestorMedia-Prueba.exe").is_file())
        && (path.join("Datos").is_dir()
            || path.join("Biblioteca").is_dir()
            || path.join("uninstall.exe").is_file())
}
fn under_install(path: &Path) -> bool {
    inside(path) || path.ancestors().any(installation)
}
pub fn outside(path: &Path) -> io::Result<()> {
    if under_install(path)
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        || path
            .ancestors()
            .find(|p| p.exists())
            .map(|p| {
                p.canonicalize()
                    .map(|v| inside(&v) || (v != p && v.ancestors().any(installation)))
            })
            .transpose()?
            .unwrap_or(false)
    {
        return Err(io::Error::other("La carpeta de instalación está protegida"));
    }
    Ok(())
}
fn plain(path: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("No se admiten puntos de montaje ni enlaces en la biblioteca".into());
        }
    }
    if meta.is_symlink() {
        return Err("Enlace excluido".into());
    }
    Ok(())
}
fn folder(path: &Path) -> Result<()> {
    if !path.try_exists()? {
        fs::create_dir(path)?
    }
    plain(path)?;
    if !path.is_dir() {
        return Err("El destino no es una carpeta".into());
    }
    Ok(())
}
pub fn initialize(home: &Path, legacy: &Path) -> Result<PathBuf> {
    let data = home.join("Datos");
    let library = home.join("Biblioteca");
    folder(&library)?;
    if !data.try_exists()? {
        let temp = home.join(format!(".datos-{}", uuid::Uuid::new_v4()));
        folder(&temp)?;
        if legacy.is_dir() {
            if legacy.join("pending.json").try_exists()? {
                return Err("Hay un renombrado pendiente en la versión anterior. Recupéralo antes de migrar.".into());
            }
            let _lock = crate::inventory::changes_lock(legacy)?;
            for file in ["library.sqlite3", "catalog.sqlite3"] {
                let p = legacy.join(file);
                if p.is_file() {
                    let c = rusqlite::Connection::open_with_flags(
                        p,
                        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                    )?;
                    c.execute("VACUUM INTO ?", [temp.join(file).to_string_lossy()])?;
                }
            }
            if legacy.join("rename_history.json").is_file() {
                fs::copy(
                    legacy.join("rename_history.json"),
                    temp.join("rename_history.json"),
                )?;
            }
        }
        fs::rename(temp, &data)?;
    }
    plain(&data)?;
    for name in [
        "catalog.sqlite3",
        "library.sqlite3",
        "changes.lock",
        "pending.json",
    ] {
        let p = data.join(name);
        if p.try_exists()? {
            plain(&p)?
        }
    }
    Ok(data)
}
fn write_once(file: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = fs::File::create_new(file)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}
fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn versioned(file: &Path, bytes: &[u8]) -> Result<()> {
    if file.try_exists()? {
        plain(file)?;
        if file.metadata()?.len() == bytes.len() as u64 && fs::read(file)? == bytes {
            return Ok(());
        }
        if !file.is_file() {
            return Err("Conflicto de nombres".into());
        }
        let prior = file.with_file_name(format!(
            "{}.{}.bak",
            file.file_name().unwrap().to_string_lossy(),
            uuid::Uuid::new_v4()
        ));
        fs::copy(file, prior)?;
    }
    let tmp = file.with_file_name(format!(".{}.tmp", uuid::Uuid::new_v4()));
    write_once(&tmp, bytes)?;
    fs::rename(tmp, file)?;
    Ok(())
}
pub fn archive(library: &Path, snap: &Snapshot) -> Result<usize> {
    folder(library)?;
    let original = library.join("Originales");
    let mut count = 0;
    for e in &snap.entries {
        if let Some(text) = &e.nfo {
            folder(&original)?;
            let id = hash(format!("{}\n{}", e.file.full_path, hash(text.as_bytes())).as_bytes());
            let dir = original.join(&id[..2]);
            folder(&dir)?;
            let path = dir.join(format!("{id}.nfo"));
            versioned(&path, text.as_bytes())?;
            versioned(
                &path.with_extension("json"),
                serde_json::to_vec(
                    &serde_json::json!({"ruta":e.file.full_path,"firma":e.file.signature}),
                )?
                .as_slice(),
            )?;
            count += 1;
        }
    }
    Ok(count)
}
#[derive(Deserialize, Serialize, Clone)]
pub struct Location {
    pub path: PathBuf,
    pub stamp: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}
#[derive(Deserialize, Clone)]
pub struct Request {
    pub id: String,
    pub series: bool,
    pub title: String,
    pub original: String,
    pub year: String,
    pub genre: String,
    pub cast: String,
    pub director: String,
    pub plot: String,
    pub imdb: String,
    #[serde(default)]
    pub artwork_url: String,
    pub locations: Vec<Location>,
    pub keep: bool,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub folder: PathBuf,
    pub nfo: PathBuf,
    pub poster: Option<PathBuf>,
    pub refresh_poster: bool,
    pub moves: Vec<Item>,
    pub routes: Option<PathBuf>,
    pub existing: bool,
    pub fingerprint: String,
}
fn label(text: &str) -> String {
    let s = text
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                ' '
            } else {
                c
            }
        })
        .collect::<String>();
    let cleaned = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = cleaned.chars().take(90).collect::<String>();
    let name = cleaned.trim_matches([' ', '.']);
    if ["CON", "AUX", "NUL", "PRN", "ORIGINALES", "COM1", "LPT1"]
        .contains(&name.to_ascii_uppercase().as_str())
    {
        format!("_{name}")
    } else {
        name.into()
    }
}
fn xml(value: &str) -> String {
    value
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t'))
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn nfo(r: &Request) -> String {
    let tag = if r.series { "tvshow" } else { "movie" };
    let mut out = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<{tag}>\n");
    for (key, value) in [
        ("title", &r.title),
        ("originaltitle", &r.original),
        ("year", &r.year),
        ("plot", &r.plot),
        ("imdbid", &r.imdb),
    ] {
        if !value.is_empty() {
            out.push_str(&format!("  <{key}>{}</{key}>\n", xml(value)))
        }
    }
    for (key, values) in [
        ("genre", &r.genre),
        ("director", &r.director),
        ("actor", &r.cast),
    ] {
        for v in values.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            let mut x = xml(v);
            if key == "actor" {
                x = format!("<name>{x}</name>")
            }
            out.push_str(&format!("  <{key}>{x}</{key}>\n"))
        }
    }
    out + &format!("</{tag}>\n")
}
fn is_video(p: &Path) -> bool {
    crate::scanner::default_video_extensions().contains(
        &p.extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase(),
    )
}
fn artwork(dir: &Path, stem: &str, single: bool) -> Option<PathBuf> {
    for base in [
        format!("{stem}-poster"),
        stem.into(),
        "poster".into(),
        "folder".into(),
        "cover".into(),
    ]
    .iter()
    .take(if single { 5 } else { 2 })
    {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let path = dir.join(format!("{base}.{ext}"));
            if path.is_file() && plain(&path).is_ok() {
                return Some(path);
            }
        }
    }
    None
}
fn owns(dir: &Path, id: &str) -> bool {
    let marker = dir.join("serie.id");
    plain(dir).is_ok()
        && plain(&marker).is_ok()
        && marker.metadata().is_ok_and(|m| m.len() <= 8192)
        && fs::read_to_string(marker).ok().as_deref() == Some(id)
}
type SeriesMap = std::collections::HashMap<String, PathBuf>;
fn known_series(library: &Path, id: &str, remember: Option<&Path>) -> Result<Option<PathBuf>> {
    static INDEX: OnceLock<std::sync::Mutex<std::collections::HashMap<PathBuf, SeriesMap>>> =
        OnceLock::new();
    if !library.try_exists()? {
        return Ok(None);
    }
    plain(library)?;
    let mut index = INDEX
        .get_or_init(Default::default)
        .lock()
        .map_err(|_| "Índice de series ocupado")?;
    if !index.contains_key(library) {
        let mut paths = SeriesMap::new();
        for entry in fs::read_dir(library)? {
            let path = entry?.path();
            if plain(&path).is_err() || !path.is_dir() {
                continue;
            }
            let marker = path.join("serie.id");
            if plain(&marker).is_err() || !marker.metadata().is_ok_and(|m| m.len() <= 8192) {
                continue;
            }
            if let Ok(key) = fs::read_to_string(marker) {
                paths
                    .entry(key)
                    .and_modify(|old| {
                        if path < *old {
                            *old = path.clone()
                        }
                    })
                    .or_insert(path);
            }
        }
        index.insert(library.to_owned(), paths);
    }
    let paths = index.get_mut(library).unwrap();
    if let Some(dir) = remember {
        paths.insert(id.to_owned(), dir.to_owned());
    }
    Ok(paths.get(id).filter(|p| owns(p, id)).cloned())
}

pub fn local_poster(
    library: &Path,
    id: &str,
    video: Option<&Path>,
    stamp: &str,
    single: bool,
) -> Result<Option<String>> {
    let file = if let Some(p) = video {
        safe(p)?;
        if !is_video(p) || signature(p)? != stamp {
            return Ok(None);
        }
        artwork(
            p.parent().ok_or("Ruta inválida")?,
            p.file_stem()
                .and_then(|s| s.to_str())
                .ok_or("Nombre inválido")?,
            single,
        )
    } else {
        known_series(library, id, None)?.and_then(|dir| artwork(&dir, "poster", true))
    };
    let Some(file) = file else { return Ok(None) };
    plain(&file)?;
    use std::io::Read;
    let mut buf = Vec::new();
    fs::File::open(file)?
        .take(12 * 1024 * 1024 + 1)
        .read_to_end(&mut buf)?;
    let ext = image_ext(&buf)?;
    let mime = if ext == "jpg" { "jpeg" } else { ext };
    Ok(Some(format!(
        "data:image/{mime};base64,{}",
        STANDARD.encode(buf)
    )))
}

pub fn plan(library: &Path, r: &Request) -> Result<Plan> {
    let first = r.locations.first().ok_or("Sin ubicaciones")?;
    let title = label(&r.title);
    if title.is_empty() || r.id.is_empty() {
        return Err("Título o identificador vacío".into());
    }
    let mut moves = vec![];
    let mut routes = None;
    let folder_path;
    let nfo_path;
    let mut poster;
    if r.series {
        let mut dir = known_series(library, &r.id, None)?.unwrap_or_else(|| library.join(&title));
        if dir.try_exists()? {
            plain(&dir)?;
            if !owns(&dir, &r.id) {
                dir = library.join(format!("{} - {}", title, &hash(r.id.as_bytes())[..10]));
                if dir.try_exists()? {
                    plain(&dir)?;
                    if !owns(&dir, &r.id) {
                        return Err("Carpeta de otra serie".into());
                    }
                }
            }
        }
        routes = Some(dir.join("rutas.json"));
        nfo_path = dir.join("tvshow.nfo");
        poster = artwork(&dir, "poster", true);
        if poster.is_none() {
            for loc in &r.locations {
                let Some(parent) = loc.path.parent() else {
                    continue;
                };
                if safe(parent).is_err() {
                    continue;
                }
                poster = artwork(parent, "tvshow", true);
                if poster.is_none()
                    && parent.file_name().is_some_and(|s| {
                        ["temporada", "season"]
                            .iter()
                            .any(|k| s.to_string_lossy().to_lowercase().starts_with(*k))
                    })
                {
                    if let Some(up) = parent.parent() {
                        poster = artwork(up, "tvshow", true)
                    }
                }
                if poster.is_some() {
                    break;
                }
            }
        }
        folder_path = dir;
    } else {
        if r.locations.len() != 1 {
            return Err("Selecciona una versión".into());
        }
        let video = &first.path;
        safe(video)?;
        if !is_video(video) || signature(video)? != first.stamp {
            return Err("El vídeo ha cambiado. Actualiza el inventario.".into());
        }
        let dir = video.parent().ok_or("Carpeta inválida")?;
        let stem = video
            .file_stem()
            .and_then(|v| v.to_str())
            .ok_or("Nombre inválido")?;
        let orig = label(if r.original.is_empty() {
            stem
        } else {
            &r.original
        });
        let name = if orig.eq_ignore_ascii_case(&title) || orig.is_empty() {
            title.clone()
        } else {
            label(&format!("{orig} - {title}"))
        };
        let parent = dir
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        let dedicated = [&name, &orig, &title].iter().any(|n| {
            !n.is_empty()
                && [
                    n.to_lowercase(),
                    format!("{} ({})", n.to_lowercase(), r.year),
                ]
                .contains(&parent)
        }) || stem.to_lowercase() == parent;
        let dest = if r.keep || dedicated {
            dir.to_owned()
        } else {
            dir.join(name)
        };
        if dest.try_exists()? {
            safe(&dest)?;
            if !dest.is_dir() {
                return Err("Destino ocupado".into());
            }
        }
        let mut related = vec![];
        let mut videos = 0;
        let mut same = 0;
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if is_video(&path) {
                videos += 1;
                if path.file_stem() == video.file_stem() {
                    same += 1
                }
            }
            let base = path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            let ext = path
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if ["srt", "ass", "ssa", "sub", "idx", "vtt"].contains(&ext.as_str())
                && (base == stem.to_lowercase()
                    || base
                        .strip_prefix(&(stem.to_lowercase() + "."))
                        .is_some_and(|v| {
                            v.len() < 36
                                && v.chars()
                                    .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
                        }))
            {
                related.push(path)
            }
        }
        if same > 1 && dest != dir {
            return Err(
                "Varias versiones comparten nombre. Revisa sus anexos antes de mover.".into(),
            );
        }
        let local = dir.join(format!("{stem}.nfo"));
        let old = if local.is_file() {
            Some(local)
        } else if videos == 1 && dir.join("movie.nfo").is_file() {
            Some(dir.join("movie.nfo"))
        } else {
            None
        };
        poster = artwork(dir, stem, videos == 1);
        nfo_path = dest.join(
            old.as_ref()
                .and_then(|v| v.file_name())
                .unwrap_or_else(|| std::ffi::OsStr::new("movie.nfo")),
        );
        if dest != dir {
            if dest.exists() && fs::read_dir(&dest)?.next().is_some() {
                return Err(
                    "La carpeta de destino ya contiene archivos. Revisa la ubicación.".into(),
                );
            }
            related.push(video.clone());
            if let Some(file) = old {
                related.push(file)
            }
            if let Some(file) = poster.clone() {
                related.push(file)
            }
            related.sort();
            related.dedup();
            for from in related {
                safe(&from)?;
                moves.push(Item {
                    to: dest.join(from.file_name().unwrap()),
                    stamp: signature(&from)?,
                    from,
                })
            }
            transfer::preview(moves.clone())?;
        } else if videos > 1 && !nfo_path.exists() {
            return Err(
                "Hay varias películas. Usa una carpeta propia para evitar mezclar fichas.".into(),
            );
        }
        folder_path = dest;
    }
    let existing = nfo_path.try_exists()? || moves.iter().any(|i| i.to == nfo_path);
    let refresh_poster = r.series
        && !r.artwork_url.is_empty()
        && poster
            .as_ref()
            .is_some_and(|p| p.parent() == Some(&folder_path) && managed_poster(p, &r.artwork_url));
    let fingerprint = hash(&serde_json::to_vec(&(
        refresh_poster,
        &folder_path,
        &moves,
        &nfo_path,
        &poster,
        existing,
    ))?);
    Ok(Plan {
        refresh_poster,
        folder: folder_path,
        nfo: nfo_path,
        poster,
        moves,
        routes,
        existing,
        fingerprint,
    })
}
// Only replace an unmodified image downloaded by this application.
fn managed_poster(file: &Path, url: &str) -> bool {
    let marker = file.with_file_name("poster.source");
    let read = || -> Result<bool> {
        plain(&marker)?;
        plain(file)?;
        if marker.metadata()?.len() > 160 || file.metadata()?.len() > 12 * 1024 * 1024 {
            return Ok(false);
        }
        let data = fs::read_to_string(marker)?;
        Ok(data.split_once(':').is_some_and(|(previous, content)| {
            previous != hash(url.as_bytes()) && fs::read(file).is_ok_and(|v| hash(&v) == content)
        }))
    };
    read().unwrap_or(false)
}
fn image_ext(data: &[u8]) -> Result<&'static str> {
    if data.len() > 12 * 1024 * 1024 {
        return Err("Póster demasiado grande".into());
    }
    if data.starts_with(&[255, 216, 255]) {
        Ok("jpg")
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Ok("png")
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        Ok("webp")
    } else {
        Err("Formato de póster no compatible".into())
    }
}
pub fn apply(
    data: &Path,
    library: &Path,
    r: &Request,
    fingerprint: &str,
    image: Option<String>,
) -> Result<Plan> {
    folder(library)?;
    let p = plan(library, r)?;
    if p.fingerprint != fingerprint {
        return Err("La vista previa cambió. Vuelve a revisarla.".into());
    }
    let downloaded = image.is_some() && (p.poster.is_none() || p.refresh_poster);
    let bytes = if let Some(local) = p.poster.as_ref().filter(|_| !p.refresh_poster) {
        if r.series && !local.starts_with(library) {
            safe(local)?;
            if local.metadata()?.len() > 12 * 1024 * 1024 {
                return Err("Póster demasiado grande".into());
            }
            Some(fs::read(local)?)
        } else {
            None
        }
    } else if let Some(raw) = image {
        if raw.len() > 17 * 1024 * 1024 {
            return Err("Imagen demasiado grande".into());
        }
        Some(STANDARD.decode(raw)?)
    } else {
        None
    };
    let extension = bytes.as_deref().map(image_ext).transpose()?;
    if !p.moves.is_empty() {
        transfer::run(
            data,
            p.moves.clone(),
            String::new(),
            "start".into(),
            &|| true,
        )?;
    }
    let _lock = crate::inventory::changes_lock(data)?;
    if r.series {
        folder(&p.folder)?;
        let id = p.folder.join("serie.id");
        if !id.try_exists()? {
            write_once(&id, r.id.as_bytes())?
        }
        plain(&id)?;
        if fs::read_to_string(&id)? != r.id {
            return Err("Identidad de serie distinta".into());
        }
        known_series(library, &r.id, Some(&p.folder))?;
        versioned(&p.nfo, nfo(r).as_bytes())?;
        versioned(
            p.routes.as_ref().unwrap(),
            &serde_json::to_vec_pretty(&r.locations)?,
        )?;
    } else {
        safe(&p.folder)?;
        if !p.existing {
            write_once(&p.nfo, nfo(r).as_bytes())?
        }
    }
    if let (Some(bytes), Some(ext)) = (bytes, extension) {
        let target = p.folder.join(format!("poster.{ext}"));
        if downloaded && r.series && !r.artwork_url.is_empty() {
            if let Some(old) = &p.poster {
                if !managed_poster(old, &r.artwork_url) {
                    return Err("El póster local ha cambiado".into());
                }
                if old == &target {
                    versioned(&target, &bytes)?
                } else {
                    write_once(&target, &bytes)?;
                    fs::rename(
                        old,
                        old.with_extension(format!("{}.bak", uuid::Uuid::new_v4())),
                    )?
                }
            } else {
                write_once(&target, &bytes)?
            }
            versioned(
                &p.folder.join("poster.source"),
                format!("{}:{}", hash(r.artwork_url.as_bytes()), hash(&bytes)).as_bytes(),
            )?
        } else if !target.try_exists()? {
            write_once(&target, &bytes)?
        }
    }
    Ok(p)
}

// Resolve only the destinations actually present in the local inventory.
pub type RouteChange = (String, PathBuf, PathBuf);
pub fn renamed_entries(
    data: &Path,
    changes: Vec<RouteChange>,
) -> Result<Vec<crate::inventory::Entry>> {
    if !data.join("catalog.sqlite3").try_exists()? {
        return Ok(vec![]);
    }
    let db = crate::inventory::db(data)?;
    let mut query = db.prepare("SELECT payload FROM indexed WHERE stamp=? AND path=? LIMIT 1")?;
    let mut entries = vec![];
    for (stamp, _, to) in changes {
        let mut rows = query.query(rusqlite::params![stamp, to.to_string_lossy()])?;
        if let Some(row) = rows.next()? {
            let mut entry: crate::inventory::Entry =
                serde_json::from_str(&row.get::<_, String>(0)?)?;
            if entry.file.detected.episode.is_some() {
                entry.nfo = None;
                entries.push(entry)
            }
        }
    }
    Ok(entries)
}

// Return only series that need a full reconstruction (missing or stale routes).
pub fn patch_routes(
    data: &Path,
    library: &Path,
    groups: Vec<(String, Vec<RouteChange>)>,
) -> Result<Vec<String>> {
    let _guard = crate::inventory::changes_lock(data)?;
    let db = crate::inventory::db(data)?;
    let mut query = db.prepare("SELECT 1 FROM indexed WHERE stamp=? AND path=? LIMIT 1")?;
    let mut missing = Vec::new();
    for (id, changes) in groups {
        let Some(folder) = known_series(library, &id, None)? else {
            missing.push(id);
            continue;
        };
        let path = folder.join("rutas.json");
        if !path.try_exists()? {
            missing.push(id);
            continue;
        }
        plain(&path)?;
        let mut routes: Vec<Location> = serde_json::from_slice(&fs::read(&path)?)?;
        let mut moved = std::collections::HashMap::new();
        for (stamp, from, to) in changes {
            if !query.exists(rusqlite::params![stamp, to.to_string_lossy()])? {
                return Err("El inventario cambió durante el renombrado".into());
            }
            moved.insert((stamp, from), to);
        }
        for route in &mut routes {
            if let Some(to) = moved.remove(&(route.stamp.clone(), route.path.clone())) {
                route.path = to
            }
        }
        if moved.is_empty() {
            versioned(&path, &serde_json::to_vec_pretty(&routes)?)?
        } else {
            missing.push(id)
        }
    }
    Ok(missing)
}
