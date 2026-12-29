use gestormedia_core::{
    renamer::{
        NumberingMode, PreviewStatus, RenameItemInput, RenamePreviewRequest, RenamePreviewResult,
    },
    scanner::{ScanResult, ScannedFile},
    template::TextCaseMode,
};
use regex::Regex;
use std::{collections::BTreeMap, path::Path, sync::LazyLock};

static SEASON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(.+?)[\s._–-]+)?(?:[\[(]?(?:temporada|temp|season|t|s)[\s._-]*(\d{1,3})|(\d{1,3})[ªºa.]?\s*(?:temporada|season))[\])]?$").unwrap()
});
static ORDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^0\d{1,3}[\s–-]+(\p{L})").unwrap());
static YEAR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\s._-]+[\[(]?((?:19|20)\d{2})[\])]?$").unwrap());
static EP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[\s._-])(?:s\d+[\s._-]*e|t\d+[\s._-]*c|\d+\s*x\s*|(?:cap(?:ítulo|itulo)?|ep(?:isodio)?)[\s._-]*)\d+").unwrap()
});

fn tidy(s: &str) -> String {
    s.replace(['_', '.'], " ")
        .trim_matches([' ', '-', '–'])
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
fn clean(s: &str) -> String {
    ORDER.replace(&tidy(s), "$1").into_owned()
}
// Only interpret a comma-separated suffix as a season list in a season context.
pub fn series_base(name: &str) -> &str {
    static LIST: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(.+?)[\s_-]+(?:(?:temporadas?|temp|t|s)\s*)?\d{1,3}(?:\s*,\s*(?:t|s)?\s*\d{1,3})+$").unwrap()
    });
    LIST.captures(name)
        .and_then(|c| c.get(1))
        .map_or(name, |m| m.as_str())
}
pub fn folder_title(dir: &str) -> (String, Option<u32>) {
    let p = Path::new(dir);
    let leaf = p.file_name().unwrap_or_default().to_string_lossy();
    if let Some(c) = SEASON.captures(&leaf) {
        let parent = p
            .parent()
            .and_then(Path::file_name)
            .unwrap_or_default()
            .to_string_lossy();
        let name = c
            .get(1)
            .map_or_else(|| series_base(&parent), |n| n.as_str());
        return (
            clean(name),
            c.get(2)
                .or_else(|| c.get(3))
                .and_then(|v| v.as_str().parse().ok()),
        );
    }
    if let Some(n) = crate::seasons::trailing_number(p) {
        let parent = p
            .parent()
            .and_then(Path::file_name)
            .unwrap_or_default()
            .to_string_lossy();
        return (clean(series_base(&parent)), Some(n));
    }
    (clean(&leaf), None)
}

pub struct Work {
    pub title: String,
    pub series: bool,
    pub seasons: BTreeMap<u32, Vec<usize>>,
}
pub fn group(files: &[ScannedFile]) -> Vec<Work> {
    let mut works = BTreeMap::new();
    for (i, f) in files.iter().enumerate() {
        let series = f.detected.episode.is_some();
        let (folder, season) = folder_title(&f.parent_dir);
        let name = if series {
            let prefix = EP
                .find(&f.stem)
                .map(|m| clean(&f.stem[..m.start()]))
                .unwrap_or_default();
            let generic = matches!(
                folder.to_lowercase().as_str(),
                "" | "series" | "tv" | "novelas" | "videos" | "vídeos" | "descargas" | "media"
            );
            if !generic
                && (season.is_some()
                    || prefix.is_empty() && EP.is_match(&f.stem)
                    || f.stem.chars().all(|c| c.is_ascii_digit()))
            {
                folder
            } else if !prefix.is_empty() {
                prefix
            } else {
                clean(&f.detected.name)
            }
        } else {
            tidy(&f.stem)
        };
        let name = if name.is_empty() {
            f.stem.clone()
        } else {
            name
        };
        let year = YEAR.captures(&name).map(|c| c[1].to_owned());
        let title = if let Some(y) = year {
            format!("{} ({y})", YEAR.replace(&name, ""))
        } else {
            name
        };
        let w = works
            .entry((title.to_lowercase(), series))
            .or_insert_with(|| Work {
                title,
                series,
                seasons: BTreeMap::new(),
            });
        w.seasons
            .entry(f.detected.season.or(season).unwrap_or(1))
            .or_default()
            .push(i);
    }
    for w in works.values_mut() {
        for items in w.seasons.values_mut() {
            items.sort_by_key(|&i| files[i].detected.episode)
        }
    }
    sorted(works.into_values().collect())
}
/// Alphabetical order that keeps accented titles next to the rest.
pub fn sorted(mut works: Vec<Work>) -> Vec<Work> {
    works.sort_by_cached_key(|w| (crate::store::fold(&w.title), w.series));
    works
}

pub fn suggested(scan: &ScanResult) -> String {
    let (name, _) = folder_title(&scan.directory);
    let base = series_base(&name);
    if base != name {
        for f in &scan.files {
            if f.parent_dir != scan.directory {
                let (title, season) = folder_title(&f.parent_dir);
                if season.is_some() && title.to_lowercase() == base.to_lowercase() {
                    return title;
                }
            }
        }
    }
    if name.is_empty() {
        clean(&scan.suggested_title)
    } else {
        name
    }
}
// Only report internal gaps. Never extrapolate beyond the last observed episode.
pub fn gaps(scan: &ScanResult) -> String {
    let mut seasons = BTreeMap::<(&str, u32), Vec<(u32, u32)>>::new();
    for f in &scan.files {
        if let Some(n) = f.detected.episode {
            seasons
                .entry((
                    &f.parent_dir,
                    f.detected.season.unwrap_or(scan.suggested_season),
                ))
                .or_default()
                .push((n, f.episode_end.unwrap_or(n).max(n)));
        }
    }
    let mut missing = Vec::new();
    for ((_, season), mut ranges) in seasons {
        ranges.sort_unstable();
        let mut last = None::<u32>;
        for (n, end) in ranges {
            if let Some(prev) = last {
                let start = prev.saturating_add(1);
                if n > start {
                    missing.push(if start == n - 1 {
                        format!("T{season} · {start}")
                    } else {
                        format!("T{season} · {start}–{}", n - 1)
                    });
                }
            }
            last = Some(last.unwrap_or_default().max(end));
        }
    }
    missing.join(", ")
}
pub fn multiple_seasons(scan: &ScanResult) -> bool {
    let mut seasons = scan.files.iter().filter_map(|f| f.detected.season);
    if let Some(first) = seasons.next() {
        seasons.any(|s| s != first)
    } else {
        false
    }
}

pub fn request(
    scan: &ScanResult,
    title: String,
    pattern: String,
    season: u32,
    sequential: bool,
    selected: &[bool],
) -> RenamePreviewRequest {
    RenamePreviewRequest {
        organize: false,
        preserve_ext: true,
        pattern,
        default_season: season,
        default_name: title,
        use_batch_name: true,
        use_batch_season: !multiple_seasons(scan),
        numbering_mode: if sequential {
            NumberingMode::SequentialOnly
        } else {
            NumberingMode::DetectedOrSequential
        },
        start_number: 1,
        case_mode: TextCaseMode::Original,
        find_text: String::new(),
        replace_text: String::new(),
        prefix: String::new(),
        suffix: String::new(),
        items: scan
            .files
            .iter()
            .zip(selected)
            .map(|(f, &enabled)| RenameItemInput {
                id: f.id.clone(),
                source_path: f.full_path.clone(),
                signature: f.signature.clone(),
                companion_suffix: None,
                season_override: None,
                episode_override: None,
                name_override: None,
                detected_season: f.detected.season,
                detected_episode: f.detected.episode,
                detected_name: f.detected.name.clone(),
                enabled,
            })
            .collect(),
    }
}

#[cfg(test)]
pub fn companions(
    req: &mut RenamePreviewRequest,
    dir: String,
    nfo: bool,
    subs: bool,
    recover: bool,
) -> Result<Vec<String>, String> {
    companions_with_links(req, dir, nfo, subs, recover, &BTreeMap::new())
}
pub fn companions_with_links(
    req: &mut RenamePreviewRequest,
    dir: String,
    nfo: bool,
    subs: bool,
    recover: bool,
    links: &BTreeMap<String, String>,
) -> Result<Vec<String>, String> {
    if !nfo && !subs {
        return Ok(vec![]);
    }
    let mut unmatched = vec![];
    let mut input = std::mem::take(&mut req.items).into_iter().peekable();
    let template = req.clone();
    while let Some(first) = input.peek() {
        let folder = Path::new(&first.source_path)
            .parent()
            .ok_or("La ruta del vídeo no tiene carpeta.")?
            .to_path_buf();
        let mut part = template.clone();
        while input
            .peek()
            .is_some_and(|f| Path::new(&f.source_path).parent() == Some(&folder))
        {
            part.items.push(input.next().unwrap());
        }
        let pending = companions_in_folder(
            &mut part,
            folder.display().to_string(),
            &dir,
            nfo,
            subs,
            recover,
            links,
        )?;
        unmatched.extend(pending);
        req.items.extend(part.items);
    }
    Ok(unmatched)
}
pub fn relative(path: &str, root: &str) -> String {
    let p = Path::new(path);
    p.strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .into_owned()
}
const SUBTITLES: [&str; 8] = ["srt", "ass", "ssa", "vtt", "sub", "idx", "smi", "sup"];
/// Counts the subtitles of the videos about to change that are not part of the batch.
/// Players find them by name, so they would stop loading.
pub fn loose_subtitles(preview: &RenamePreviewResult) -> usize {
    use std::collections::{HashMap, HashSet};
    let mut folders = HashMap::<&Path, HashSet<String>>::new();
    for item in &preview.items {
        let path = Path::new(&item.source_path);
        if let (PreviewStatus::Ready, Some(dir), Some(stem)) =
            (&item.status, path.parent(), path.file_stem())
        {
            folders
                .entry(dir)
                .or_default()
                .insert(stem.to_string_lossy().to_lowercase());
        }
    }
    let linked = |name: &str, stems: &HashSet<String>| {
        let name = name.to_lowercase();
        let subtitle = name
            .rsplit_once('.')
            .is_some_and(|(_, ext)| SUBTITLES.contains(&ext));
        subtitle
            && name
                .rmatch_indices('.')
                .any(|(i, _)| stems.contains(&name[..i]))
    };
    folders
        .iter()
        .filter_map(|(dir, stems)| Some((std::fs::read_dir(dir).ok()?, stems)))
        .flat_map(|(files, stems)| files.flatten().map(move |f| (f, stems)))
        .filter(|(f, stems)| linked(&f.file_name().to_string_lossy(), stems))
        .count()
}
fn companions_in_folder(
    req: &mut RenamePreviewRequest,
    dir: String,
    root: &str,
    nfo: bool,
    subs: bool,
    recover: bool,
    links: &BTreeMap<String, String>,
) -> Result<Vec<String>, String> {
    use gestormedia_core::scanner::{scan_directory, ScanOptions};
    use std::collections::HashMap;
    if !nfo && !subs {
        return Ok(vec![]);
    }
    let mut extensions = Vec::new();
    if subs {
        extensions.extend(SUBTITLES.map(String::from));
    }
    if nfo {
        extensions.push("nfo".into());
    }
    let scan = scan_directory(&ScanOptions {
        directory: dir,
        recursive: false,
        extensions,
    })
    .map_err(|e| e.to_string())?;
    if !scan.warnings.is_empty() {
        return Err("No se pudieron leer todos los archivos asociados. Revisa la carpeta.".into());
    }
    let mut names = HashMap::<String, Vec<usize>>::new();
    let mut episodes = HashMap::<(u32, u32), Vec<usize>>::new();
    for (i, item) in req.items.iter().enumerate() {
        let path = Path::new(&item.source_path);
        if let Some(stem) = path.file_stem() {
            names
                .entry(stem.to_string_lossy().to_lowercase())
                .or_default()
                .push(i);
        }
        if let (Some(s), Some(e)) = (item.detected_season, item.detected_episode) {
            episodes.entry((s, e)).or_default().push(i);
        }
    }
    let mut grouped = HashMap::<usize, Vec<RenameItemInput>>::new();
    let mut unmatched = Vec::new();
    let paths: HashMap<_, _> = req
        .items
        .iter()
        .enumerate()
        .map(|(i, v)| (v.source_path.as_str(), i))
        .collect();
    let single_season = episodes
        .keys()
        .map(|k| k.0)
        .next()
        .filter(|s| episodes.keys().all(|k| k.0 == *s));
    static SIMPLE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(?:^|\s+-\s+|\bcap(?:ítulo|itulo)?[ ._-]*|\bep(?:isodio)?[ ._-]*)([0-9]{1,3})$",
        )
        .unwrap()
    });
    for f in scan.files {
        let is_nfo = f.extension.eq_ignore_ascii_case("nfo");
        let stem = f.stem.to_lowercase();
        if is_nfo
            && matches!(
                stem.as_str(),
                "tvshow" | "movie" | "season" | "series" | "folder" | "album" | "artist" | "set"
            )
        {
            continue;
        }
        let mut link = None;
        for (pos, _) in f.file_name.rmatch_indices('.') {
            let Some(ids) = names.get(&f.file_name[..pos].to_lowercase()) else {
                continue;
            };
            if is_nfo && pos != f.stem.len() {
                let suffix = &f.file_name[pos + 1..f.stem.len()];
                if !suffix.split('.').all(|v| {
                    matches!(
                        v.to_ascii_lowercase().as_str(),
                        "es" | "en" | "spa" | "eng" | "latino" | "es-es" | "es-mx" | "es-419"
                    ) || ids.iter().any(|&i| {
                        Path::new(&req.items[i].source_path)
                            .extension()
                            .is_some_and(|x| x.eq_ignore_ascii_case(v))
                    })
                }) {
                    continue;
                }
            }
            if ids.len() != 1 {
                if ids.iter().any(|&i| req.items[i].enabled) {
                    return Err(format!(
                        "Revisa {}. Dos vídeos comparten el mismo nombre base.",
                        f.file_name
                    ));
                }
                break;
            }
            link = Some((ids[0], f.file_name[pos..].to_string()));
            break;
        }
        let key = relative(&f.full_path, root);
        if is_nfo && link.is_none() && (recover || links.contains_key(&key)) {
            let base = f
                .stem
                .rsplit_once('.')
                .filter(|(_, lang)| {
                    matches!(
                        lang.to_ascii_lowercase().as_str(),
                        "es" | "en" | "spa" | "eng" | "latino" | "es-es" | "es-mx" | "es-419"
                    )
                })
                .map_or(f.stem.as_str(), |(base, _)| base);
            let manual = links
                .get(&key)
                .and_then(|path| paths.get(path.as_str()))
                .copied();
            let key = if EP.is_match(base) && f.detected.season.is_some() {
                f.detected.season.zip(f.detected.episode)
            } else {
                single_season.zip(SIMPLE.captures(base).and_then(|m| m[1].parse().ok()))
            };
            if let Some(i) = manual.or_else(|| {
                key.filter(|_| recover)
                    .and_then(|k| episodes.get(&k))
                    .filter(|ids| ids.len() == 1)
                    .map(|ids| ids[0])
            }) {
                link = Some((i, f.file_name[base.len()..].to_owned()));
            }
        }
        if is_nfo && link.is_none() {
            unmatched.push(key);
        }
        if let Some((i, tail)) = link {
            let video = &req.items[i];
            if video.enabled {
                grouped.entry(i).or_default().push(RenameItemInput {
                    id: f.id,
                    source_path: f.full_path,
                    signature: f.signature,
                    companion_suffix: Some(tail),
                    ..video.clone()
                });
            }
        }
    }
    for (i, video) in std::mem::take(&mut req.items).into_iter().enumerate() {
        req.items.push(video);
        if let Some(items) = grouped.remove(&i) {
            req.items.extend(items)
        }
    }
    Ok(unmatched)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gestormedia_core::{history::Store, renamer::build_preview, scanner::*};
    use std::fs;
    #[test]
    fn library_and_undo() {
        let root = std::env::temp_dir().join(format!(
            "gm-native-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        let add = |dir: &str, file: &str| {
            let d = root.join(dir);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join(file), b"sample").unwrap()
        };
        for n in 1..=8 {
            add(
                &format!("Series/Puerto T{n}"),
                &format!("{n}x01 - Inicio.mkv"),
            )
        }
        add("Peliculas X Actores/Actor", "211 [2018].mpg");
        add("Series/001 Escobar", "1x01.mp4");
        let scan = |p: &Path| {
            scan_directory(&ScanOptions {
                directory: p.display().to_string(),
                recursive: true,
                extensions: default_video_extensions(),
            })
            .unwrap()
        };
        let works = group(&scan(&root).files);
        assert_eq!(works.len(), 3);
        assert!(works.iter().any(|w| w.title == "Escobar" && w.series));
        assert!(works
            .iter()
            .any(|w| w.title == "Puerto" && w.seasons.len() == 8));
        assert!(works.iter().any(|w| w.title == "211 (2018)" && !w.series));
        add("Mixta", "Puerto S01E01.mp4");
        add("Mixta", "Puerto S02E01.mp4");
        let mixed = scan(&root.join("Mixta"));
        let preview = build_preview(&request(
            &mixed,
            "Puerto".into(),
            "{nombre} S{temp:02}E{cap:02}.{ext}".into(),
            1,
            false,
            &[true, true],
        ));
        assert_eq!(preview.conflict_count, 0);
        assert_eq!(preview.items[1].target_name, "Puerto S02E01.mp4");
        add("Mixta", "Puerto S02E04.mp4");
        assert_eq!(gaps(&scan(&root.join("Mixta"))), "T2 · 2–3");
        let batch = scan(&root.join("Series/Puerto T1"));
        add("Series/Puerto T1", "1x01 - Inicio.es.srt");
        let mut req = request(
            &batch,
            suggested(&batch),
            "{nombre} S{temp:02}E{cap:02}.{ext}".into(),
            1,
            false,
            &[true],
        );
        companions(&mut req, batch.directory.clone(), true, true, false).unwrap();
        let preview = build_preview(&req);
        assert!(preview.can_apply);
        assert_eq!(preview.items[1].target_name, "Puerto S01E01.es.srt");
        let mut db = Store::for_command(&root.join("test-db")).unwrap();
        let result = db.apply(&req).unwrap();
        assert_eq!(result.renamed_count, 2);
        assert_eq!(db.undo(&result.batch.batch_id).unwrap(), 2);
        assert!(Path::new(&batch.files[0].full_path).exists());
        assert!(root.join("Series/Puerto T1/1x01 - Inicio.es.srt").exists());
        drop(db);
        fs::remove_dir_all(root).unwrap()
    }
}
