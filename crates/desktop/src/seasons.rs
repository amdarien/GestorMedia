use super::*;
use std::collections::HashSet;
use std::path::Path;

pub fn number(path: &Path) -> Option<u32> {
    model::folder_title(&path.to_string_lossy()).1
}
pub fn trailing_number(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let n = name.rsplit([' ', '.', '_', '-']).next()?;
    if n.len() > 3 || n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let prefix = name.strip_suffix(n)?.trim_end_matches([' ', '.', '_', '-']);
    let parent = path.parent()?.file_name()?.to_str()?;
    // A bare number or a title with a trailing number. Allow a typo in the first word.
    let title = |s: &str| {
        s.replace(['.', '_', '-'], " ")
            .to_lowercase()
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let (a, b) = (title(prefix), title(model::series_base(parent)));
    let typo = a.len() >= 3
        && a.len() == b.len()
        && a[1..] == b[1..]
        && a[0].chars().next() == b[0].chars().next();
    if a.is_empty() || a == b || typo {
        n.parse().ok()
    } else {
        None
    }
}

fn readable_folder(path: &Path) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    #[cfg(windows)]
    if std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0 {
        return false;
    }
    meta.is_dir() && !meta.is_symlink()
}

pub fn scan(
    root: &str,
    chosen: &[PathBuf],
    active: &dyn Fn() -> bool,
    progress: &dyn Fn(&Path, usize, usize),
    children: &mut Vec<(PathBuf, bool)>,
) -> Result<(ScanResult, Vec<String>), String> {
    let base = std::path::absolute(root).map_err(|e| e.to_string())?;
    gestormedia_core::shelf::outside(&base).map_err(|e| e.to_string())?;
    let mut folders = Vec::new();
    children.clear();
    if chosen.is_empty() {
        folders.push(base.clone());
        if base.parent().is_some() {
            let parent_title = model::folder_title(&base.to_string_lossy()).0;
            let expected = model::series_base(&parent_title).to_lowercase();
            for entry in std::fs::read_dir(&base).map_err(|e| e.to_string())? {
                if !active() {
                    return Err("Análisis cancelado".into());
                }
                let path = entry.map_err(|e| e.to_string())?.path();
                if !readable_folder(&path) {
                    continue;
                }
                let (name, season) = model::folder_title(&path.to_string_lossy());
                let include = season.is_some() && name.to_lowercase() == expected;
                children.push((path.clone(), include));
                if include {
                    folders.push(path);
                }
            }
        }
        children.sort_by_cached_key(|(path, _)| (number(path).unwrap_or(1000), path.clone()));
    } else {
        let mut seen = HashSet::new();
        for path in chosen {
            if path.parent() != Some(base.as_path()) || !readable_folder(path) {
                return Err("Elige carpetas de temporada de una misma serie y sin enlaces.".into());
            }
            if seen.insert(path.to_string_lossy().to_lowercase()) {
                folders.push(path.clone());
            }
        }
    }
    folders.sort_by_cached_key(|d| {
        (
            d != &base,
            number(d).unwrap_or(1000),
            d.to_string_lossy().to_lowercase(),
        )
    });
    let mut result = ScanResult {
        directory: base.display().to_string(),
        folder_name: base
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        files: vec![],
        warnings: vec![],
        suggested_title: String::new(),
        suggested_season: 1,
    };
    let mut indexed = Vec::new();
    for folder in folders {
        let opts = ScanOptions {
            directory: folder.display().to_string(),
            recursive: false,
            extensions: scanner::default_video_extensions(),
        };
        let mut part =
            scanner::scan_progress(&opts, active, progress).map_err(|e| e.to_string())?;
        indexed.push(part.directory.clone());
        if folder != base || trailing_number(&folder).is_some() {
            if let Some(n) = number(&folder) {
                for file in &mut part.files {
                    file.detected.season = Some(n);
                }
                part.suggested_season = n;
            }
        }
        if result.files.is_empty() {
            result.suggested_season = part.suggested_season;
            result.suggested_title = part.suggested_title;
        }
        result.files.append(&mut part.files);
        result.warnings.append(&mut part.warnings);
    }
    for (i, f) in result.files.iter_mut().enumerate() {
        f.id = format!("file-{}", i + 1);
    }
    Ok((result, indexed))
}

pub fn prepare(req: &mut RenamePreviewRequest, scan: &ScanResult, sequential: bool) {
    let mut last = "";
    let mut next = req.start_number;
    for (item, f) in req.items.iter_mut().zip(&scan.files) {
        if last != f.parent_dir {
            last = &f.parent_dir;
            next = req.start_number;
        }
        if f.parent_dir != scan.directory {
            item.season_override = f.detected.season;
        }
        if sequential || item.detected_episode.is_none() {
            item.episode_override.get_or_insert(next);
        }
        if item.enabled {
            next = next.saturating_add(
                gestormedia_core::parser::episode_range(&f.stem).map_or(1, |(a, b)| b - a + 1),
            );
        }
    }
}
