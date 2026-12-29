use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::parser::{parse_media_filename, ParsedMediaInfo};

#[derive(Debug, Error)]
pub enum ScanError {
    #[error("La carpeta no existe o no es un directorio válido: {0}")]
    InvalidDirectory(String),
    #[error("Error leyendo la carpeta: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanOptions {
    pub directory: String,
    pub recursive: bool,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScannedFile {
    pub id: String,
    pub full_path: String,
    pub parent_dir: String,
    pub file_name: String,
    pub stem: String,
    pub extension: String,
    pub signature: String,
    pub episode_end: Option<u32>,
    #[serde(default)]
    pub modified: u64,
    pub size_bytes: u64,
    pub detected: ParsedMediaInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub directory: String,
    pub folder_name: String,
    pub files: Vec<ScannedFile>,
    pub warnings: Vec<String>,
    pub suggested_title: String,
    pub suggested_season: u32,
}

pub fn default_video_extensions() -> Vec<String> {
    vec![
        "mpg", "mpeg", "mp4", "mkv", "avi", "mov", "wmv", "ts", "m4v", "flv", "webm",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

/// Order used for file lists: 2 goes before 10.
pub fn natural_order(a: &str, b: &str) -> std::cmp::Ordering {
    natord::compare_ignore_case(a, b)
}

pub fn scan_directory(options: &ScanOptions) -> Result<ScanResult, ScanError> {
    scan_while(options, &|| true)
}
pub fn scan_while(
    options: &ScanOptions,
    active: &dyn Fn() -> bool,
) -> Result<ScanResult, ScanError> {
    scan_progress(options, active, &|_, _, _| {})
}
pub fn scan_progress(
    options: &ScanOptions,
    active: &dyn Fn() -> bool,
    progress: &dyn Fn(&Path, usize, usize),
) -> Result<ScanResult, ScanError> {
    let mut warnings = Vec::new();
    let root = std::path::absolute(&options.directory)?;
    crate::shelf::outside(&root)?;
    if !root.exists() || !root.is_dir() {
        return Err(ScanError::InvalidDirectory(options.directory.clone()));
    }

    let normalized_exts: Vec<String> = options
        .extensions
        .iter()
        .map(|e| e.trim().trim_start_matches('.').to_lowercase())
        .filter(|e| !e.is_empty())
        .collect();

    let mut collected_paths = Vec::new();
    collect_files(
        &root,
        options.recursive,
        &normalized_exts,
        &mut collected_paths,
        &mut warnings,
        active,
        &mut 0,
        progress,
    )?;

    collected_paths.sort_by(|a, b| {
        let a_str = a.to_string_lossy();
        let b_str = b.to_string_lossy();
        natural_order(&a_str, &b_str)
    });

    let folder_name = root
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();

    let mut files = Vec::with_capacity(collected_paths.len());
    let total = collected_paths.len();
    for (idx, path) in collected_paths.into_iter().enumerate() {
        if idx % 128 == 0 {
            progress(&path, idx, total);
        }
        if !active() {
            return Err(io::Error::other("Análisis cancelado").into());
        }
        let (metadata, signature) =
            match fs::metadata(&path).and_then(|m| Ok((m, crate::history::signature(&path)?))) {
                Ok(pair) => pair,
                Err(e) => {
                    warnings.push(format!("{} · {e}", path.display()));
                    continue;
                }
            };
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let extension = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_string();
        let parent_dir = path
            .parent()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();

        let detected = parse_media_filename(&path);

        files.push(ScannedFile {
            id: format!("file-{}", idx + 1),
            full_path: path.to_string_lossy().to_string(),
            parent_dir,
            file_name,
            episode_end: crate::parser::episode_range(&stem).map(|(_, b)| b),
            stem,
            extension,
            signature,
            modified: metadata
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs()),
            size_bytes: metadata.len(),
            detected,
        });
    }

    let suggested_title = infer_common_title(&files, &folder_name);
    let suggested_season = infer_common_season(&files, &folder_name);

    Ok(ScanResult {
        directory: root.to_string_lossy().to_string(),
        folder_name,
        files,
        warnings,
        suggested_title,
        suggested_season,
    })
}

fn collect_files(
    dir: &Path,
    recursive: bool,
    allowed_exts: &[String],
    out: &mut Vec<PathBuf>,
    warnings: &mut Vec<String>,
    active: &dyn Fn() -> bool,
    checked: &mut usize,
    progress: &dyn Fn(&Path, usize, usize),
) -> Result<(), ScanError> {
    if crate::shelf::installation(dir) {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        *checked += 1;
        if *checked % 256 == 0 {
            progress(dir, *checked, out.len());
        }
        if !active() {
            return Err(io::Error::other("Análisis cancelado").into());
        }
        let entry = match entry {
            Ok(v) => v,
            Err(e) => {
                warnings.push(format!("{} · {e}", dir.display()));
                continue;
            }
        };
        let path = entry.path();
        let file_name = entry.file_name();
        let name_str = file_name.to_string_lossy();

        // Skip hidden/system helper files like .gestormedia_history.json
        if name_str.starts_with('.') || crate::inventory::protected(&path) {
            continue;
        }

        let meta = match entry.metadata() {
            Ok(v) => v,
            Err(e) => {
                warnings.push(format!("{} · {e}", path.display()));
                continue;
            }
        };
        if meta.is_symlink() {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if meta.file_attributes() & 0x400 != 0 {
                continue;
            }
        }
        if meta.is_dir() {
            if recursive {
                if let Err(e) = collect_files(
                    &path,
                    true,
                    allowed_exts,
                    out,
                    warnings,
                    active,
                    checked,
                    progress,
                ) {
                    if !active() {
                        return Err(e);
                    }
                    warnings.push(format!("{} · {e}", path.display()));
                }
            }
        } else if meta.is_file() {
            if allowed_exts.is_empty() {
                out.push(path);
            } else {
                let ext = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default();
                if allowed_exts.iter().any(|allowed| allowed == &ext) {
                    out.push(path);
                }
            }
        }
    }
    Ok(())
}

fn infer_common_title(files: &[ScannedFile], folder_name: &str) -> String {
    for file in files {
        if !file.detected.name.trim().is_empty() {
            return file.detected.name.clone();
        }
    }
    folder_name.trim().to_string()
}

fn infer_common_season(files: &[ScannedFile], folder_name: &str) -> u32 {
    for file in files {
        if let Some(season) = file.detected.season {
            return season;
        }
    }
    if let Some(season) = crate::parser::extract_season_from_text(folder_name) {
        return season;
    }
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;
    use uuid::Uuid;

    #[test]
    fn scans_with_natural_order_and_extension_filter() {
        let base = env::temp_dir().join(format!("gestormedia_scan_{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&base).unwrap();

        fs::write(base.join("sol y sombra 10.mpg"), b"10").unwrap();
        fs::write(base.join("sol y sombra 2.mpg"), b"2").unwrap();
        fs::write(base.join("sol y sombra 1.mpg"), b"1").unwrap();
        fs::write(base.join("notas.txt"), b"txt").unwrap();

        let result = scan_directory(&ScanOptions {
            directory: base.to_string_lossy().to_string(),
            recursive: false,
            extensions: vec!["mpg".to_string()],
        })
        .unwrap();

        let names: Vec<&str> = result.files.iter().map(|f| f.file_name.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "sol y sombra 1.mpg",
                "sol y sombra 2.mpg",
                "sol y sombra 10.mpg",
            ]
        );
        assert_eq!(result.suggested_title, "Sol y Sombra");

        let _ = fs::remove_dir_all(&base);
    }
}
