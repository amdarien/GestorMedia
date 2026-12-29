use crate::history::signature;
use crate::scanner::{default_video_extensions, scan_while, ScanOptions, ScannedFile};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, Read, Seek, SeekFrom},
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
            match sample(&f.full_path, bytes, &mut a) {
                Ok(hash) => samples.entry(hash).or_insert_with(Vec::new).push(f),
                Err(e) => report.warnings.push(format!("{} · {e}", f.full_path)),
            }
        }
        for mut files in samples.into_values() {
            // A file that fails or changes invalidates the matches made with it, so it
            // leaves the list and the rest are compared again.
            let groups = loop {
                if files.len() < 2 {
                    break vec![];
                }
                let (groups, failed) = group(&files, bytes, &mut a, &mut b, &check)?;
                if let Some((path, e)) = failed {
                    report.warnings.push(format!("{path} · {e}"));
                    files.retain(|f| f.full_path != path);
                    continue;
                }
                let total = files.len();
                files.retain(|f| {
                    let same =
                        signature(Path::new(&f.full_path)).ok().as_ref() == Some(&f.signature);
                    if !same {
                        report.warnings.push(format!(
                            "{} · Cambió durante el análisis y no se ha comparado.",
                            f.full_path
                        ));
                    }
                    same
                });
                if files.len() == total {
                    break groups;
                }
            };
            report
                .groups
                .extend(groups.into_iter().filter(|g| g.paths.len() > 1));
        }
    }
    check()?;
    Ok(report)
}

// Start, middle and end. Rules out most files of the same size without reading them whole.
fn sample(path: &str, bytes: u64, buf: &mut [u8]) -> io::Result<u64> {
    let mut file = File::open(path)?;
    let mut hash = DefaultHasher::new();
    let n = bytes.min(8192);
    for pos in [0, (bytes - n) / 2, bytes - n] {
        file.seek(SeekFrom::Start(pos))?;
        file.read_exact(&mut buf[..n as usize])?;
        buf[..n as usize].hash(&mut hash);
        if bytes == n {
            break;
        }
    }
    Ok(hash.finish())
}

type Failed = Option<(String, io::Error)>;
// Compares whole contents. Stops at the first file that cannot be read and names it.
fn group(
    files: &[&ScannedFile],
    bytes: u64,
    a: &mut [u8],
    b: &mut [u8],
    check: &impl Fn() -> Result<(), String>,
) -> Result<(Vec<Group>, Failed), String> {
    let mut groups: Vec<Group> = Vec::new();
    'file: for f in files {
        for g in &mut groups {
            let first = &g.paths[0];
            let mut left = match File::open(first) {
                Ok(file) => file,
                Err(e) => return Ok((vec![], Some((first.clone(), e)))),
            };
            let mut right = match File::open(&f.full_path) {
                Ok(file) => file,
                Err(e) => return Ok((vec![], Some((f.full_path.clone(), e)))),
            };
            let mut remaining = bytes;
            while remaining > 0 {
                check()?;
                let n = remaining.min(a.len() as u64) as usize;
                if let Err(e) = left.read_exact(&mut a[..n]) {
                    return Ok((vec![], Some((first.clone(), e))));
                }
                if let Err(e) = right.read_exact(&mut b[..n]) {
                    return Ok((vec![], Some((f.full_path.clone(), e))));
                }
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
    Ok((groups, None))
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
    // A download in the same folder must not discard the rest of the comparison.
    #[test]
    fn changed_file_only_adds_a_warning() {
        let dir = std::env::temp_dir().join(uuid::Uuid::new_v4().to_string());
        std::fs::create_dir(&dir).unwrap();
        for (name, content) in [
            ("a.mp4", vec![1; 300_000]),
            ("b.mp4", vec![1; 300_000]),
            ("c.mp4", vec![2; 200_000]),
            ("d.mp4", vec![2; 200_000]),
            ("e.mp4", vec![2; 200_000]),
        ] {
            std::fs::write(dir.join(name), content).unwrap();
        }
        let root = dir.to_string_lossy().into_owned();
        let options = ScanOptions {
            directory: root.clone(),
            recursive: false,
            extensions: default_video_extensions(),
        };
        let calls = std::cell::Cell::new(0);
        let count = || {
            calls.set(calls.get() + 1);
            true
        };
        scan_while(&options, &count).unwrap();
        // Change the file once the scan has recorded it, before its group is compared.
        let scanned = calls.replace(0);
        let moving = dir.join("e.mp4");
        let report = compare(root, false, || {
            if calls.get() == scanned {
                std::fs::write(&moving, vec![2; 200_001]).unwrap();
            }
            count()
        })
        .unwrap();
        assert!(calls.get() > scanned);
        assert_eq!(report.groups.len(), 2);
        assert!(report.groups.iter().all(|g| g.paths.len() == 2));
        assert_eq!(report.warnings.len(), 1);
        assert!(report.warnings[0].contains("e.mp4"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
