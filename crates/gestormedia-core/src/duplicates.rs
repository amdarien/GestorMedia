use crate::history::signature;
use crate::scanner::{default_video_extensions, scan_while, ScanOptions};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::{Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Serialize, Debug)]
pub struct Group {
    pub bytes: u64,
    pub paths: Vec<String>,
}

#[derive(Serialize, Debug)]
pub struct Report {
    pub warnings: Vec<String>,
    pub scanned: usize,
    pub groups: Vec<Group>,
}

pub fn compare(
    directory: String,
    recursive: bool,
    active: impl Fn() -> bool,
) -> Result<Report, String> {
    compare_many(vec![directory], recursive, active)
}

pub fn compare_many(
    directories: Vec<String>,
    recursive: bool,
    active: impl Fn() -> bool,
) -> Result<Report, String> {
    let check = || {
        if active() {
            Ok(())
        } else {
            Err("Análisis cancelado".to_string())
        }
    };
    let mut warnings = Vec::new();
    let mut all = Vec::new();
    for directory in directories {
        let scan = scan_while(
            &ScanOptions {
                directory,
                recursive,
                extensions: default_video_extensions(),
            },
            &active,
        )
        .map_err(|e| e.to_string())?;
        warnings.extend(scan.warnings);
        all.extend(scan.files);
    }
    let mut sizes = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut report = Report {
        scanned: 0,
        warnings,
        groups: vec![],
    };
    for f in &all {
        if !seen.insert(&f.signature) {
            continue;
        }
        report.scanned += 1;
        if f.size_bytes > 0 {
            sizes.entry(f.size_bytes).or_insert_with(Vec::new).push(f);
        }
    }
    let mut a = vec![0; 256 * 1024];
    let mut b = vec![0; a.len()];
    for (bytes, files) in sizes.into_iter().rev() {
        check()?;
        if files.len() < 2 {
            continue;
        }
        let mut samples = BTreeMap::new();
        for f in files {
            check()?;
            let mut file = File::open(&f.full_path).map_err(|e| e.to_string())?;
            let mut hash = DefaultHasher::new();
            let n = bytes.min(8192);
            for pos in [0, (bytes - n) / 2, bytes - n] {
                file.seek(SeekFrom::Start(pos)).map_err(|e| e.to_string())?;
                file.read_exact(&mut a[..n as usize])
                    .map_err(|e| e.to_string())?;
                a[..n as usize].hash(&mut hash);
                if bytes == n {
                    break;
                }
            }
            samples
                .entry(hash.finish())
                .or_insert_with(Vec::new)
                .push(f);
        }
        for files in samples.into_values().filter(|v| v.len() > 1) {
            let mut groups: Vec<Group> = Vec::new();
            'file: for f in &files {
                for g in &mut groups {
                    let mut left = File::open(&g.paths[0]).map_err(|e| e.to_string())?;
                    let mut right = File::open(&f.full_path).map_err(|e| e.to_string())?;
                    let mut remaining = bytes;
                    while remaining > 0 {
                        check()?;
                        let n = remaining.min(a.len() as u64) as usize;
                        left.read_exact(&mut a[..n]).map_err(|e| e.to_string())?;
                        right.read_exact(&mut b[..n]).map_err(|e| e.to_string())?;
                        if a[..n] != b[..n] {
                            break;
                        }
                        remaining -= n as u64;
                    }
                    if remaining == 0 {
                        g.paths.push(f.full_path.clone());
                        continue 'file;
                    }
                }
                groups.push(Group {
                    bytes,
                    paths: vec![f.full_path.clone()],
                });
            }
            for f in files {
                if signature(Path::new(&f.full_path)).ok().as_ref() != Some(&f.signature) {
                    return Err(format!(
                        "Archivo modificado durante el análisis: {}",
                        f.full_path
                    ));
                }
            }
            report
                .groups
                .extend(groups.into_iter().filter(|g| g.paths.len() > 1));
        }
    }
    check()?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_content_only() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        let mut contents = vec![1; 300001];
        for name in ["a.mp4", "b.mkv"] {
            std::fs::write(dir.join(name), &contents).unwrap();
        }
        contents[300000] = 0;
        std::fs::write(dir.join("c.mp4"), contents).unwrap();
        for name in ["d.mp4", "e.mp4"] {
            std::fs::write(dir.join(name), []).unwrap();
        }
        let scan = compare(dir.to_string_lossy().into_owned(), true, || true).unwrap();
        assert_eq!(scan.groups.len(), 1);
        assert_eq!(scan.groups[0].paths.len(), 2);
        assert!(compare(dir.to_string_lossy().into_owned(), true, || false).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
