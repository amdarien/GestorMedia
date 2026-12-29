use std::collections::{HashMap, HashSet};
#[cfg(any(test, not(windows)))]
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::template::{render_template, TemplateContext, TextCaseMode};

#[derive(Debug, Error)]
pub enum RenameError {
    #[error("No hay operaciones válidas para aplicar.")]
    NothingToApply,
    #[error(
        "Existen conflictos o errores en la vista previa que deben corregirse antes de aplicar."
    )]
    PreviewHasBlockingIssues,
    #[error("Error de archivo: {0}")]
    Io(#[from] std::io::Error),
    #[error("No hay ningún lote reciente para deshacer.")]
    NothingToUndo,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum NumberingMode {
    #[default]
    DetectedOrSequential,
    SequentialOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameItemInput {
    pub id: String,
    pub source_path: String,
    pub signature: String,
    #[serde(default)]
    pub companion_suffix: Option<String>,
    pub season_override: Option<u32>,
    pub episode_override: Option<u32>,
    pub name_override: Option<String>,
    pub detected_season: Option<u32>,
    pub detected_episode: Option<u32>,
    pub detected_name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreviewRequest {
    #[serde(default)]
    pub organize: bool,
    #[serde(default)]
    pub preserve_ext: bool,
    pub pattern: String,
    pub default_season: u32,
    pub default_name: String,
    pub use_batch_name: bool,
    pub use_batch_season: bool,
    pub numbering_mode: NumberingMode,
    pub start_number: u32,
    pub case_mode: TextCaseMode,
    pub find_text: String,
    pub replace_text: String,
    #[serde(default)]
    pub prefix: String,
    #[serde(default)]
    pub suffix: String,
    pub items: Vec<RenameItemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PreviewStatus {
    Ready,
    Unchanged,
    Disabled,
    Collision,
    TargetExistsOnDisk,
    InvalidName,
    MissingSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreviewItem {
    pub id: String,
    pub source_path: String,
    pub source_name: String,
    pub target_path: String,
    pub target_name: String,
    pub effective_season: u32,
    pub effective_episode: u32,
    pub effective_name: String,
    pub status: PreviewStatus,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenamePreviewResult {
    pub items: Vec<RenamePreviewItem>,
    pub ready_count: usize,
    pub unchanged_count: usize,
    pub disabled_count: usize,
    pub conflict_count: usize,
    pub can_apply: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameOperation {
    #[serde(default)]
    pub signature: String,
    pub from_path: String,
    pub to_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameBatchRecord {
    pub batch_id: String,
    pub timestamp_unix: u64,
    pub pattern: String,
    pub operations: Vec<RenameOperation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyRenameResult {
    pub batch: RenameBatchRecord,
    pub renamed_count: usize,
}

pub fn build_preview(req: &RenamePreviewRequest) -> RenamePreviewResult {
    let mut draft_items: Vec<RenamePreviewItem> = Vec::with_capacity(req.items.len());
    let mut active_sources: HashSet<String> = HashSet::new();
    let mut target_counts: HashMap<String, usize> = HashMap::new();

    let mut next = req.start_number;
    let mut parent: Option<(PathBuf, String, bool)> = None;
    for item in &req.items {
        let src_path = PathBuf::from(&item.source_path);
        let source_name = src_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let orig_stem = src_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let ext = src_path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();

        let seq_number = next;
        if item.enabled && item.companion_suffix.is_none() {
            let count = crate::parser::episode_range(&orig_stem).map_or(1, |(a, b)| b - a + 1);
            next = next.saturating_add(count);
        }

        let effective_season = item.season_override.unwrap_or_else(|| {
            if req.use_batch_season {
                req.default_season
            } else {
                item.detected_season.unwrap_or(req.default_season)
            }
        });

        let effective_episode = item
            .episode_override
            .unwrap_or_else(|| match req.numbering_mode {
                NumberingMode::SequentialOnly => seq_number,
                NumberingMode::DetectedOrSequential => item.detected_episode.unwrap_or(seq_number),
            });

        let effective_name = item
            .name_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| {
                if req.use_batch_name && !req.default_name.trim().is_empty() {
                    req.default_name.trim().to_string()
                } else if !item.detected_name.trim().is_empty() {
                    item.detected_name.trim().to_string()
                } else {
                    req.default_name.trim().to_string()
                }
            });

        let target_name = render_template(
            &req.pattern,
            &TemplateContext {
                season: effective_season,
                episode: effective_episode,
                index: seq_number,
                name: &effective_name,
                original_stem: &orig_stem,
                extension: &ext,
                case_mode: &req.case_mode,
                find_text: &req.find_text,
                replace_text: &req.replace_text,
            },
        );

        let target_name = if let Some(tail) = &item.companion_suffix {
            match &parent {
                Some((video, output, true))
                    if video.parent() == src_path.parent()
                        && tail.starts_with('.')
                        && !output.is_empty() =>
                {
                    let stem = Path::new(output)
                        .file_stem()
                        .and_then(|x| x.to_str())
                        .unwrap_or("");
                    format!("{stem}{tail}")
                }
                _ => String::new(),
            }
        } else {
            let mut target_name = target_name;
            if req.preserve_ext
                && !ext.is_empty()
                && !target_name.is_empty()
                && !target_name
                    .to_lowercase()
                    .ends_with(&format!(".{}", ext.to_lowercase()))
            {
                target_name.push('.');
                target_name.push_str(&ext);
            }
            let output = decorate_name(&target_name, &req.prefix, &req.suffix);
            parent = Some((src_path.clone(), output.clone(), item.enabled));
            output
        };
        let target_path = src_path
            .parent()
            .map(|p| {
                let folder = format!("Temporada {effective_season:02}");
                if req.organize
                    && !p
                        .file_name()
                        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&folder))
                {
                    p.join(folder).join(&target_name)
                } else {
                    p.join(&target_name)
                }
            })
            .unwrap_or_else(|| PathBuf::from(&target_name))
            .to_string_lossy()
            .to_string();

        let mut status = if !item.enabled {
            PreviewStatus::Disabled
        } else if !src_path.is_file() {
            PreviewStatus::MissingSource
        } else if let Some(err) = validate_filename(&target_name) {
            draft_items.push(RenamePreviewItem {
                id: item.id.clone(),
                source_path: item.source_path.clone(),
                source_name,
                target_path,
                target_name,
                effective_season,
                effective_episode,
                effective_name,
                status: PreviewStatus::InvalidName,
                message: Some(err),
            });
            continue;
        } else if normalize_path_key(&item.source_path) == normalize_path_key(&target_path)
            && source_name == target_name
        {
            PreviewStatus::Unchanged
        } else {
            PreviewStatus::Ready
        };

        let mut message = None;
        if status == PreviewStatus::Ready {
            active_sources.insert(normalize_path_key(&item.source_path));
            *target_counts
                .entry(normalize_path_key(&target_path))
                .or_insert(0) += 1;
        } else if status == PreviewStatus::MissingSource {
            message = Some("El archivo origen ya no existe en disco.".to_string());
        } else if status == PreviewStatus::Unchanged {
            message = Some("El nombre ya coincide con el resultado.".to_string());
        }

        // Handle case-only rename on Windows (e.g. `sol.mpg` -> `Sol.mpg`) cleanly:
        // status stays Ready if source == target ignoring case but differs in casing.
        if status == PreviewStatus::Unchanged && source_name != target_name {
            status = PreviewStatus::Ready;
            active_sources.insert(normalize_path_key(&item.source_path));
            *target_counts
                .entry(normalize_path_key(&target_path))
                .or_insert(0) += 1;
        }

        draft_items.push(RenamePreviewItem {
            id: item.id.clone(),
            source_path: item.source_path.clone(),
            source_name,
            target_path,
            target_name,
            effective_season,
            effective_episode,
            effective_name,
            status,
            message,
        });
    }

    // Second pass: detect target collisions and existing files on disk outside this batch.
    let mut ready_count = 0usize;
    let mut unchanged_count = 0usize;
    let mut disabled_count = 0usize;
    let mut conflict_count = 0usize;

    for item in &mut draft_items {
        if item.status == PreviewStatus::Ready {
            let target_key = normalize_path_key(&item.target_path);
            let count = target_counts.get(&target_key).copied().unwrap_or(0);
            if count > 1 {
                item.status = PreviewStatus::Collision;
                item.message = Some(
                    "Colisión: otro archivo de este lote generaría el mismo nombre.".to_string(),
                );
            } else {
                let target_exists = Path::new(&item.target_path).exists();
                let is_part_of_batch = active_sources.contains(&target_key);
                if target_exists && !is_part_of_batch {
                    item.status = PreviewStatus::TargetExistsOnDisk;
                    item.message =
                        Some("Ya existe otro archivo en esa carpeta con ese nombre.".to_string());
                }
            }
        }

        match item.status {
            PreviewStatus::Ready => ready_count += 1,
            PreviewStatus::Unchanged => unchanged_count += 1,
            PreviewStatus::Disabled => disabled_count += 1,
            PreviewStatus::Collision
            | PreviewStatus::TargetExistsOnDisk
            | PreviewStatus::InvalidName
            | PreviewStatus::MissingSource => conflict_count += 1,
        }
    }

    let can_apply = ready_count > 0 && conflict_count == 0;

    RenamePreviewResult {
        items: draft_items,
        ready_count,
        unchanged_count,
        disabled_count,
        conflict_count,
        can_apply,
    }
}

#[cfg(test)]
fn apply_rename_preview(
    preview: &RenamePreviewResult,
    pattern: &str,
) -> Result<ApplyRenameResult, RenameError> {
    let result = prepare(preview, pattern)?;
    execute_two_phase_rename(&result.batch.operations)?;
    Ok(result)
}

pub(crate) fn prepare(
    preview: &RenamePreviewResult,
    pattern: &str,
) -> Result<ApplyRenameResult, RenameError> {
    if !preview.can_apply {
        if preview.conflict_count > 0 {
            return Err(RenameError::PreviewHasBlockingIssues);
        }
        return Err(RenameError::NothingToApply);
    }

    let operations: Vec<RenameOperation> = preview
        .items
        .iter()
        .filter(|i| i.status == PreviewStatus::Ready)
        .map(|i| RenameOperation {
            signature: String::new(),
            from_path: i.source_path.clone(),
            to_path: i.target_path.clone(),
        })
        .collect();

    if operations.is_empty() {
        return Err(RenameError::NothingToApply);
    }

    let timestamp_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let batch = RenameBatchRecord {
        batch_id: Uuid::new_v4().to_string(),
        timestamp_unix,
        pattern: pattern.to_string(),
        operations,
    };

    Ok(ApplyRenameResult {
        renamed_count: batch.operations.len(),
        batch,
    })
}

#[cfg(test)]
fn undo_batch(batch: &RenameBatchRecord) -> Result<usize, RenameError> {
    if batch.operations.is_empty() {
        return Err(RenameError::NothingToUndo);
    }

    let reversed: Vec<RenameOperation> = batch
        .operations
        .iter()
        .rev()
        .map(|op| RenameOperation {
            signature: op.signature.clone(),
            from_path: op.to_path.clone(),
            to_path: op.from_path.clone(),
        })
        .collect();

    execute_two_phase_rename(&reversed)?;
    Ok(reversed.len())
}

#[cfg(test)]
fn execute_two_phase_rename(operations: &[RenameOperation]) -> Result<(), RenameError> {
    let plan = operations
        .iter()
        .map(|op| {
            let src = PathBuf::from(&op.from_path);
            let temp = src.with_file_name(Uuid::new_v4().to_string());
            (src, temp, PathBuf::from(&op.to_path))
        })
        .collect::<Vec<_>>();
    run_moves(&plan, move_new)?;
    Ok(())
}

/// NUL terminated path for direct Win32 calls. They reject paths of more than 260
/// characters without this prefix, which the standard library adds to its own calls.
#[cfg(windows)]
pub(crate) fn wide(path: &Path) -> std::io::Result<Vec<u16>> {
    use std::{
        os::windows::ffi::OsStrExt,
        path::{Component, Prefix},
    };
    let full = std::path::absolute(path)?;
    let (prefix, skip) = match full.components().next() {
        // Folders have a lower limit of 248.
        Some(Component::Prefix(p)) if full.as_os_str().len() >= 248 => match p.kind() {
            Prefix::Disk(_) => (r"\\?\", 0),
            Prefix::UNC(..) => (r"\\?\UNC\", 2),
            _ => ("", 0),
        },
        _ => ("", 0),
    };
    Ok(prefix
        .encode_utf16()
        .chain(full.as_os_str().encode_wide().skip(skip))
        .chain(Some(0))
        .collect())
}

#[cfg(windows)]
pub(crate) fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    crate::shelf::outside(from)?;
    crate::shelf::outside(to)?;
    #[link(name = "kernel32")]
    extern "system" {
        fn MoveFileW(src: *const u16, dst: *const u16) -> i32;
    }
    let (src, dst) = (wide(from)?, wide(to)?);
    // Both UTF-16 buffers remain valid and NUL terminated during the call.
    if unsafe { MoveFileW(src.as_ptr(), dst.as_ptr()) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
#[cfg(not(windows))]
pub(crate) fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    crate::shelf::outside(from)?;
    crate::shelf::outside(to)?;
    fs::hard_link(from, to)?;
    fs::remove_file(from)
}

pub(crate) fn run_moves(
    plan: &[(PathBuf, PathBuf, PathBuf)],
    mut mv: impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let moves = plan
        .iter()
        .map(|(a, t, _)| (a, t))
        .chain(plan.iter().map(|(_, t, b)| (t, b)));
    let mut done: Vec<(&Path, &Path)> = Vec::new();
    for (a, b) in moves {
        if let Err(err) = mv(a, b) {
            let mut msg = format!("{} → {}: {}", a.display(), b.display(), err);
            for (src, dst) in done.into_iter().rev() {
                if let Err(e) = mv(dst, src) {
                    msg.push_str(&format!(
                        "\nNo se pudo restaurar {} desde {}: {}",
                        src.display(),
                        dst.display(),
                        e
                    ));
                }
            }
            return Err(std::io::Error::new(err.kind(), msg));
        }
        done.push((a, b));
    }
    Ok(())
}

pub(crate) fn decorate_name(name: &str, prefix: &str, suffix: &str) -> String {
    if name.is_empty() {
        return String::new();
    }
    let split = name.rfind('.').filter(|i| *i > 0).unwrap_or(name.len());
    let (stem, ext) = name.split_at(split);
    format!("{prefix}{stem}{suffix}{ext}")
}

fn device_stem(name: &str) -> String {
    name.split('.')
        .next()
        .map(str::trim_end)
        .unwrap_or("")
        .to_uppercase()
}
/// Device names that Windows does not accept for files, with or without an extension.
pub(crate) fn reserved(name: &str) -> bool {
    [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ]
    .contains(&device_stem(name).as_str())
}

pub(crate) fn validate_filename(name: &str) -> Option<String> {
    if name.encode_utf16().count() > 255 || name.chars().any(char::is_control) {
        return Some("Nombre demasiado largo o con caracteres de control".into());
    }
    if name.trim().is_empty() {
        return Some("El nombre resultante está vacío.".to_string());
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Some("En Windows el nombre no puede terminar en punto o espacio.".to_string());
    }
    let forbidden = ['\\', '/', ':', '*', '?', '"', '<', '>', '|'];
    if let Some(bad) = name.chars().find(|c| forbidden.contains(c)) {
        return Some(format!(
            "Contiene un carácter inválido en Windows: '{}'",
            bad
        ));
    }
    let stem_upper = device_stem(name);
    if reserved(name) {
        return Some(format!(
            "'{}' es un nombre reservado por Windows.",
            stem_upper
        ));
    }
    None
}

fn normalize_path_key(path: &str) -> String {
    if cfg!(windows) {
        path.replace('/', "\\").to_lowercase()
    } else {
        path.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    #[cfg(windows)]
    #[test]
    fn long_paths_get_the_right_prefix() {
        let text = |p: &str| {
            let units = wide(Path::new(p)).unwrap();
            assert_eq!(units.last(), Some(&0));
            String::from_utf16(&units[..units.len() - 1]).unwrap()
        };
        let long = "a".repeat(250);
        assert_eq!(text(r"C:\Series\a.mkv"), r"C:\Series\a.mkv");
        assert_eq!(
            text(&format!("C:/Series/{long}")),
            format!(r"\\?\C:\Series\{long}")
        );
        assert_eq!(
            text(&format!(r"\\nas\cine\{long}")),
            format!(r"\\?\UNC\nas\cine\{long}")
        );
        let ready = format!(r"\\?\C:\{long}");
        assert_eq!(text(&ready), ready);
        assert!(wide(Path::new("C:\\a\0b")).is_err());
    }
    #[test]
    fn affixes_preserve_extension() {
        assert!(validate_filename("CON.01.mp4").is_some());
        assert_eq!(
            decorate_name("Serie.01.mkv", "HD ", " ES"),
            "HD Serie.01 ES.mkv"
        );
        assert_eq!(decorate_name("Serie", "", " ES"), "Serie ES");
        assert_eq!(decorate_name("", "HD ", ""), "");
        assert!(validate_filename(&decorate_name("a.mp4", "../", "")).is_some());
    }
    #[test]
    fn rollback_swap_after_failure() {
        let dir = env::temp_dir().join(Uuid::new_v4().to_string());
        fs::create_dir(&dir).unwrap();
        let mut plan = Vec::new();
        for (src, dst) in [("a", "b"), ("b", "a"), ("c", "d")] {
            fs::write(dir.join(src), src).unwrap();
            plan.push((
                dir.join(src),
                dir.join(format!("tmp{}", src)),
                dir.join(dst),
            ));
        }
        assert!(run_moves(&plan, |a, b| {
            if b == dir.join("d") {
                return Err(std::io::ErrorKind::PermissionDenied.into());
            }
            move_new(a, b)
        })
        .is_err());
        for name in ["a", "b", "c"] {
            assert_eq!(fs::read_to_string(dir.join(name)).unwrap(), name);
        }
        // Windows may still enumerate a just-renamed directory entry while a
        // background reader closes it. Require exactly the original names.
        let expected = ["a", "b", "c"];
        let mut names = vec![];
        for _ in 0..20 {
            names = fs::read_dir(&dir)
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect::<Vec<_>>();
            names.sort();
            if names == expected {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(
            names,
            expected,
            "Rollback left unexpected entries in {}",
            dir.display()
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn preview_and_apply_with_undo_works() {
        let base = env::temp_dir().join(format!("gestormedia_test_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&base).unwrap();

        let f1 = base.join("sol y sombra 1.mpg");
        let f2 = base.join("sol y sombra 2.mpg");
        fs::write(&f1, b"ep1").unwrap();
        fs::write(&f2, b"ep2").unwrap();

        let req = RenamePreviewRequest {
            organize: false,
            preserve_ext: false,
            pattern: "{temp:02}-{cap:02}-{nombre}.{ext}".to_string(),
            default_season: 1,
            default_name: "Sol y Sombra".to_string(),
            use_batch_name: true,
            use_batch_season: true,
            numbering_mode: NumberingMode::DetectedOrSequential,
            start_number: 1,
            case_mode: TextCaseMode::SmartTitle,
            find_text: String::new(),
            replace_text: String::new(),
            prefix: String::new(),
            suffix: String::new(),
            items: vec![
                RenameItemInput {
                    id: "1".to_string(),
                    signature: crate::history::signature(&f1).unwrap(),
                    source_path: f1.to_string_lossy().to_string(),
                    companion_suffix: None,
                    season_override: None,
                    episode_override: None,
                    name_override: None,
                    detected_season: None,
                    detected_episode: Some(1),
                    detected_name: "Sol y Sombra".to_string(),
                    enabled: true,
                },
                RenameItemInput {
                    id: "2".to_string(),
                    signature: crate::history::signature(&f2).unwrap(),
                    source_path: f2.to_string_lossy().to_string(),
                    companion_suffix: None,
                    season_override: None,
                    episode_override: None,
                    name_override: None,
                    detected_season: None,
                    detected_episode: Some(2),
                    detected_name: "Sol y Sombra".to_string(),
                    enabled: true,
                },
            ],
        };

        let preview = build_preview(&req);
        assert!(preview.can_apply);
        assert_eq!(preview.ready_count, 2);
        assert_eq!(preview.items[0].target_name, "01-01-Sol y Sombra.mpg");
        assert_eq!(preview.items[1].target_name, "01-02-Sol y Sombra.mpg");

        let mut grouped = req.clone();
        grouped.items[0].enabled = false;
        grouped.numbering_mode = NumberingMode::SequentialOnly;
        let mut side = grouped.items[1].clone();
        let sub = base.join("sol y sombra 2.es.srt");
        fs::write(&sub, b"subs").unwrap();
        side.id = "sub".into();
        side.source_path = sub.to_string_lossy().into_owned();
        side.signature = crate::history::signature(&sub).unwrap();
        side.companion_suffix = Some(".es.srt".into());
        grouped.items.push(side);
        grouped.organize = true;
        assert_eq!(
            build_preview(&grouped).items[2].target_name,
            "01-01-Sol y Sombra.es.srt"
        );
        let mut store = crate::history::Store::open(&base).unwrap();
        let res = store.apply(&grouped).unwrap();
        assert_eq!(res.renamed_count, 2);
        assert_eq!(
            fs::read(base.join("Temporada 01/01-01-Sol y Sombra.es.srt")).unwrap(),
            b"subs"
        );
        store.undo(&res.batch.batch_id).unwrap();
        assert!(sub.exists() && f2.exists());
        drop(store);
        let applied = apply_rename_preview(&preview, &req.pattern).unwrap();
        assert_eq!(applied.renamed_count, 2);
        assert!(base.join("01-01-Sol y Sombra.mpg").exists());
        assert!(base.join("01-02-Sol y Sombra.mpg").exists());
        assert!(!f1.exists());

        fs::write(&f1, b"nuevo").unwrap();
        assert!(undo_batch(&applied.batch).is_err());
        assert_eq!(fs::read(&f1).unwrap(), b"nuevo");
        assert_eq!(
            fs::read(base.join("01-01-Sol y Sombra.mpg")).unwrap(),
            b"ep1"
        );
        fs::remove_file(&f1).unwrap();
        let undone = undo_batch(&applied.batch).unwrap();
        assert_eq!(undone, 2);
        assert!(f1.exists());
        assert!(f2.exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn detects_collisions_in_preview() {
        let base = env::temp_dir().join(format!("gestormedia_col_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&base).unwrap();
        let f1 = base.join("a.mpg");
        let f2 = base.join("b.mpg");
        fs::write(&f1, b"1").unwrap();
        fs::write(&f2, b"2").unwrap();

        let req = RenamePreviewRequest {
            organize: false,
            preserve_ext: false,
            pattern: "{temp:02}-{nombre}.{ext}".to_string(),
            default_season: 1,
            default_name: "Mismo".to_string(),
            use_batch_name: true,
            use_batch_season: true,
            numbering_mode: NumberingMode::DetectedOrSequential,
            start_number: 1,
            case_mode: TextCaseMode::SmartTitle,
            find_text: String::new(),
            replace_text: String::new(),
            prefix: String::new(),
            suffix: String::new(),
            items: vec![
                RenameItemInput {
                    id: "1".to_string(),
                    signature: crate::history::signature(&f1).unwrap(),
                    source_path: f1.to_string_lossy().to_string(),
                    companion_suffix: None,
                    season_override: None,
                    episode_override: None,
                    name_override: None,
                    detected_season: None,
                    detected_episode: Some(1),
                    detected_name: "Mismo".to_string(),
                    enabled: true,
                },
                RenameItemInput {
                    id: "2".to_string(),
                    signature: crate::history::signature(&f2).unwrap(),
                    source_path: f2.to_string_lossy().to_string(),
                    companion_suffix: None,
                    season_override: None,
                    episode_override: None,
                    name_override: None,
                    detected_season: None,
                    detected_episode: Some(2),
                    detected_name: "Mismo".to_string(),
                    enabled: true,
                },
            ],
        };

        let preview = build_preview(&req);
        assert!(!preview.can_apply);
        assert_eq!(preview.conflict_count, 2);
        assert_eq!(preview.items[0].status, PreviewStatus::Collision);

        let _ = fs::remove_dir_all(&base);
    }
}
