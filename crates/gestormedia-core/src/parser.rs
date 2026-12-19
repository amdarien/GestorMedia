use std::path::Path;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ParsedMediaInfo {
    pub season: Option<u32>,
    pub episode: Option<u32>,
    pub name: String,
}

pub fn episode_range(stem: &str) -> Option<(u32, u32)> {
    static RANGE: OnceLock<Regex> = OnceLock::new();
    let c=RANGE.get_or_init(||Regex::new(r"(?i)(?:^|[\s._-])(?:S\d{1,3}E|T\d{1,3}-C|\d{1,3}-)(\d{1,4})-E(\d{1,4})(?:$|[\s._-])").unwrap()).captures(stem)?;
    let a = c[1].parse::<u32>().ok()?;
    let b = c[2].parse::<u32>().ok()?;
    (a < b && b - a <= 100).then_some((a, b))
}

fn re_sxe() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[\s._\-\[\(])S(\d{1,2})\s*[.\-_]?\s*E(\d{1,4})(?:$|[\s._\-\]\)])")
            .unwrap()
    })
}

fn re_x_format() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[\s._\-\[\(])(\d{1,2})x(\d{1,4})(?:$|[\s._\-\]\)])").unwrap()
    })
}

fn re_cap_keyword() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:^|[\s._\-\[\(])(?:cap(?:[ií]tulo)?|ep(?:isodio)?|episode|parte|pt)\.?\s*(\d{1,4})(?:$|[\s._\-\]\)])").unwrap()
    })
}

fn re_season_keyword() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:^|[\s._-])(?:temporada|season|temp|t|s)[\s._-]*0*(\d{1,3})(?:$|[\s._-])",
        )
        .unwrap()
    })
}

fn re_trailing_number() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(.*?)[.\s_\-]+(\d{1,4})$").unwrap())
}

fn re_leading_number() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(\d{1,4})[.\s_\-]+(.+)$").unwrap())
}

fn re_only_number() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^(\d{1,4})$").unwrap())
}

pub fn extract_season_from_text(text: &str) -> Option<u32> {
    re_season_keyword()
        .captures(text)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<u32>().ok())
}

/// Parses a media file path into season, episode, and cleaned title.
/// Examples:
/// - `sol y sombra 1.mpg` -> season: None, episode: Some(1), name: "Sol y Sombra"
/// - `S02E05 - Sol y Sombra.mkv` -> season: Some(2), episode: Some(5), name: "Sol y Sombra"
pub fn parse_media_filename(path: &Path) -> ParsedMediaInfo {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .trim();

    let parent_name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let grand_parent_name = path
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.file_name())
        .and_then(|s| s.to_str())
        .unwrap_or("");

    let folder_season = extract_season_from_text(parent_name)
        .or_else(|| extract_season_from_text(grand_parent_name));

    let simplified;
    let stem = if let Some((_, end)) = episode_range(stem) {
        static TAIL: OnceLock<Regex> = OnceLock::new();
        let re = TAIL.get_or_init(|| Regex::new(r"(?i)(\d)-E(\d{1,4})\b").unwrap());
        simplified = re.replace(stem, |caps: &regex::Captures| {
            if caps[2].parse::<u32>().ok() == Some(end) {
                caps[1].to_string()
            } else {
                caps[0].to_string()
            }
        });
        simplified.as_ref()
    } else {
        stem
    };
    static STANDARD: OnceLock<Regex> = OnceLock::new();
    let standard = STANDARD.get_or_init(|| {
        Regex::new(r"(?i)^(?:T(\d{1,3})[- ._]*C|(\d{1,3})-)(\d{1,4})\s*-\s*(.+)$").unwrap()
    });
    if let Some(c) = standard.captures(stem) {
        return ParsedMediaInfo {
            season: c
                .get(1)
                .or_else(|| c.get(2))
                .and_then(|m| m.as_str().parse().ok()),
            episode: c[3].parse().ok(),
            name: resolve_name(&c[4], parent_name, grand_parent_name),
        };
    }

    // 1. S01E02 format
    if let Some(caps) = re_sxe().captures(stem) {
        let season = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok());
        let episode = caps.get(2).and_then(|m| m.as_str().parse::<u32>().ok());
        let full_match = caps.get(0).unwrap();
        let raw_name = format!(
            "{} {}",
            &stem[..full_match.start()],
            &stem[full_match.end()..]
        );
        let name = resolve_name(&raw_name, parent_name, grand_parent_name);
        return ParsedMediaInfo {
            season: season.or(folder_season),
            episode,
            name,
        };
    }

    // 2. 1x05 format
    if let Some(caps) = re_x_format().captures(stem) {
        let season = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok());
        let episode = caps.get(2).and_then(|m| m.as_str().parse::<u32>().ok());
        let full_match = caps.get(0).unwrap();
        let raw_name = format!(
            "{} {}",
            &stem[..full_match.start()],
            &stem[full_match.end()..]
        );
        let name = resolve_name(&raw_name, parent_name, grand_parent_name);
        return ParsedMediaInfo {
            season: season.or(folder_season),
            episode,
            name,
        };
    }

    // 3. Cap 12 / Episodio 5
    if let Some(caps) = re_cap_keyword().captures(stem) {
        let episode = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok());
        let full_match = caps.get(0).unwrap();
        let raw_name = format!(
            "{} {}",
            &stem[..full_match.start()],
            &stem[full_match.end()..]
        );
        let name = resolve_name(&raw_name, parent_name, grand_parent_name);
        return ParsedMediaInfo {
            season: folder_season,
            episode,
            name,
        };
    }

    // A movie title may itself be a number. Check explicit years and
    // movie collections before treating bare numbers as episode indices.
    static YEAR: OnceLock<Regex> = OnceLock::new();
    static MOVIES: OnceLock<Regex> = OnceLock::new();
    let year = YEAR.get_or_init(|| {
        Regex::new(r"(?:^|[\s._-])[\[(]((?:19|20)\d{2})[\])](?:$|[\s._-])").unwrap()
    });
    let movies = MOVIES.get_or_init(|| {
        Regex::new(r"(?i)^(?:pel[ií]culas?|movies?|cine|films?)(?:$|[\s._-])").unwrap()
    });
    if folder_season.is_none()
        && (year.is_match(stem)
            || path
                .ancestors()
                .skip(1)
                .filter_map(|p| p.file_name()?.to_str())
                .any(|n| movies.is_match(n)))
    {
        return ParsedMediaInfo {
            season: None,
            episode: None,
            name: clean_title_text(stem),
        };
    }

    // 4. Only digits (e.g. `01.mpg`)
    if let Some(caps) = re_only_number().captures(stem) {
        let episode = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok());
        let name = resolve_name("", parent_name, grand_parent_name);
        return ParsedMediaInfo {
            season: folder_season,
            episode,
            name,
        };
    }

    if [
        re_trailing_number()
            .captures(stem)
            .and_then(|c| c[2].parse::<u32>().ok()),
        re_leading_number()
            .captures(stem)
            .and_then(|c| c[1].parse::<u32>().ok()),
    ]
    .into_iter()
    .flatten()
    .any(|v| (1900..=2099).contains(&v))
    {
        return ParsedMediaInfo {
            season: folder_season,
            episode: None,
            name: clean_title_text(stem),
        };
    }

    // 5. Trailing number (e.g. `sol y sombra 1.mpg`, `sol_y_sombra_12.mpg`)
    if let Some(caps) = re_trailing_number().captures(stem) {
        let raw_name = caps.get(1).map(|m| m.as_str()).unwrap_or("");
        let episode = caps.get(2).and_then(|m| m.as_str().parse::<u32>().ok());
        let name = resolve_name(raw_name, parent_name, grand_parent_name);
        return ParsedMediaInfo {
            season: folder_season,
            episode,
            name,
        };
    }

    // 6. Leading number (e.g. `01 - sol y sombra.mpg`)
    if let Some(caps) = re_leading_number().captures(stem) {
        let episode = caps.get(1).and_then(|m| m.as_str().parse::<u32>().ok());
        let raw_name = caps.get(2).map(|m| m.as_str()).unwrap_or("");
        let name = resolve_name(raw_name, parent_name, grand_parent_name);
        return ParsedMediaInfo {
            season: folder_season,
            episode,
            name,
        };
    }

    ParsedMediaInfo {
        season: folder_season,
        episode: None,
        name: clean_title_text(stem),
    }
}

fn resolve_name(raw_name: &str, parent_name: &str, grand_parent_name: &str) -> String {
    let cleaned = clean_title_text(raw_name);
    if !cleaned.is_empty() {
        return cleaned;
    }

    // If parent folder is "Temporada 1", prefer grandparent folder as series name.
    if extract_season_from_text(parent_name).is_some() && !grand_parent_name.is_empty() {
        let gp_clean = clean_title_text(grand_parent_name);
        if !gp_clean.is_empty() {
            return gp_clean;
        }
    }

    clean_title_text(parent_name)
}

pub fn clean_title_text(input: &str) -> String {
    let replaced = input.replace(['_', '.'], " ");
    let trimmed = replaced.trim_matches(|c: char| c.is_whitespace() || c == '-' || c == '_');
    let collapsed: String = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    to_smart_title_case(&collapsed)
}

/// Formats Spanish/English titles cleanly, keeping short connectors lowercase
/// unless they are the first or last word (e.g. "sol y sombra" -> "Sol y Sombra").
pub fn to_smart_title_case(input: &str) -> String {
    let lowercase_words = [
        "y", "e", "o", "u", "de", "del", "la", "las", "el", "los", "en", "a", "con", "the", "of",
        "and", "in",
    ];
    let words: Vec<&str> = input.split_whitespace().collect();
    let len = words.len();

    words
        .into_iter()
        .enumerate()
        .map(|(i, w)| {
            let lower = w.to_lowercase();
            if i > 0 && i + 1 < len && lowercase_words.contains(&lower.as_str()) {
                lower
            } else {
                capitalize_word(&lower)
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn capitalize_word(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn parses_novela_trailing_number() {
        let path = PathBuf::from(r"D:\Novelas\sol y sombra 1.mpg");
        let parsed = parse_media_filename(&path);
        assert_eq!(parsed.episode, Some(1));
        assert_eq!(parsed.name, "Sol y Sombra");
        assert_eq!(parsed.season, None);
    }

    #[test]
    fn parses_sxe_and_parent_season() {
        let path = PathBuf::from(r"D:\Series\Sol y Sombra\Temporada 2\S02E14 - El Regreso.mkv");
        let parsed = parse_media_filename(&path);
        assert_eq!(parsed.season, Some(2));
        assert_eq!(parsed.episode, Some(14));
        assert_eq!(parsed.name, "El Regreso");
    }

    #[test]
    fn abbreviated_season_folders_keep_the_episode_number() {
        for folder in ["S02", "Temporada_02", "Season-02", "T.02"] {
            let file = Path::new("Alicia").join(folder).join("03.mkv");
            let parsed = parse_media_filename(&file);
            assert_eq!(
                (parsed.season, parsed.episode, parsed.name.as_str()),
                (Some(2), Some(3), "Alicia")
            );
        }
    }

    #[test]
    fn numeric_movie_titles_are_not_episode_numbers() {
        for file in [
            "Películas por actores/Actor/211 [2018].mpg",
            "Cine/Actor/211.mkv",
            "Colección/1917 (2019).mp4",
            "Movies/Rocky 2.mp4",
        ] {
            assert_eq!(parse_media_filename(Path::new(file)).episode, None);
        }
        assert_eq!(
            parse_media_filename(Path::new("Cine/Serie/S01E03.mkv")).episode,
            Some(3)
        );
    }

    #[test]
    fn parses_numeric_file_using_parent_folder() {
        let path = PathBuf::from(r"D:\Novelas\Sol y Sombra\Temporada 1\03.mpg");
        let parsed = parse_media_filename(&path);
        assert_eq!(parsed.season, Some(1));
        assert_eq!(parsed.episode, Some(3));
        assert_eq!(parsed.name, "Sol y Sombra");
    }
}
#[test]
fn own_formats_and_years() {
    assert_eq!(
        parse_media_filename(Path::new("Costa S01E05-E06.mp4")).name,
        "Costa"
    );
    assert_eq!(episode_range("01-05-E06-Costa"), Some((5, 6)));
    for input in ["02-015-Sol y Sombra.mp4", "T02-C015-Sol y Sombra.mkv"] {
        let d = parse_media_filename(Path::new(input));
        assert_eq!(
            (d.season, d.episode, d.name.as_str()),
            (Some(2), Some(15), "Sol y Sombra")
        );
    }
    assert_eq!(
        parse_media_filename(Path::new("Película 2025.mkv")).episode,
        None
    );
}
