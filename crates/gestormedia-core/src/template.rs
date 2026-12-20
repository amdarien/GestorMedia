use std::sync::OnceLock;

use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};

use crate::parser::to_smart_title_case;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum TextCaseMode {
    #[default]
    SmartTitle,
    Original,
    Upper,
    Lower,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TemplatePreset {
    pub id: String,
    pub label: String,
    pub pattern: String,
    pub example: String,
}

#[derive(Debug, Clone)]
pub struct TemplateContext<'a> {
    pub season: u32,
    pub episode: u32,
    pub index: u32,
    pub name: &'a str,
    pub original_stem: &'a str,
    pub extension: &'a str,
    pub case_mode: &'a TextCaseMode,
    pub find_text: &'a str,
    pub replace_text: &'a str,
}

fn token_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\{([a-zA-Z_ñÑ]+)(?::0?(\d+))?\}").unwrap())
}

pub fn template_presets() -> Vec<TemplatePreset> {
    vec![TemplatePreset {
        id: "novela-standard".to_string(),
        label: "Novela / Serie".to_string(),
        pattern: "{temp}-{cap}-{nombre}.{ext}".to_string(),
        example: "01-01-Sol y Sombra.mpg".to_string(),
    }]
}

fn source_tag(stem:&str, year:bool)->String {
    static YEAR:OnceLock<Regex>=OnceLock::new();
    static QUALITY:OnceLock<Regex>=OnceLock::new();
    let re=if year{YEAR.get_or_init(||Regex::new(r"(?:^|[^0-9])((?:19|20)[0-9]{2})(?:$|[^0-9])").unwrap())}
    else{QUALITY.get_or_init(||Regex::new(r"(?i)(?:^|[^a-z0-9])(2160p|1080[pi]|720p|576p|480p|4k|uhd|hdtv|blu-?ray|web-?dl)(?:$|[^a-z0-9])").unwrap())};
    re.captures_iter(stem).last().map(|m|m[1].to_owned()).unwrap_or_default()
}

pub fn render_template(pattern: &str, ctx: &TemplateContext<'_>) -> String {
    let formatted_name = apply_case(ctx.name.trim(), ctx.case_mode);

    let mut rendered = token_regex()
        .replace_all(pattern, |caps: &Captures| {
            let key = caps.get(1).map(|m| m.as_str()).unwrap_or("").to_lowercase();
            let width = caps
                .get(2)
                .and_then(|m| m.as_str().parse::<usize>().ok())
                .unwrap_or_else(|| {
                    if matches!(key.as_str(), "temp" | "cap" | "num") {
                        2
                    } else {
                        0
                    }
                });

            match key.as_str() {
                "temp" | "t" | "season" => format_number(ctx.season, width),
                "cap" | "c" | "ep" | "episode" => {
                    let mut text = format_number(ctx.episode, width);
                    if let Some((a, b)) = crate::parser::episode_range(ctx.original_stem) {
                        text.push_str(&format!(
                            "-E{}",
                            format_number(ctx.episode.saturating_add(b - a), width)
                        ));
                    }
                    text
                }
                "num" | "n" | "index" => format_number(ctx.index, width),
                "nombre" | "name" => formatted_name.clone(),
                "año" | "year"=>source_tag(ctx.original_stem,true),
                "calidad" | "quality"=>source_tag(ctx.original_stem,false),
                "orig" | "original" => ctx.original_stem.to_string(),
                "ext" => ctx.extension.to_string(),
                _ => caps.get(0).map(|m| m.as_str()).unwrap_or("").to_string(),
            }
        })
        .to_string();

    if pattern.contains("({año})") && source_tag(ctx.original_stem,true).is_empty(){rendered=rendered.replace(" ()","");}
    if !ctx.find_text.is_empty() {
        rendered = rendered.replace(ctx.find_text, ctx.replace_text);
    }

    // Clean accidental double spaces or leading/trailing dots/spaces
    collapse_spaces_around_separators(&rendered)
}

fn format_number(value: u32, width: usize) -> String {
    let width = width.min(10);
    if width > 0 {
        format!("{:0width$}", value, width = width)
    } else {
        value.to_string()
    }
}

fn apply_case(text: &str, mode: &TextCaseMode) -> String {
    match mode {
        TextCaseMode::SmartTitle => to_smart_title_case(text),
        TextCaseMode::Original => text.to_string(),
        TextCaseMode::Upper => text.to_uppercase(),
        TextCaseMode::Lower => text.to_lowercase(),
    }
}

fn collapse_spaces_around_separators(input: &str) -> String {
    let collapsed: String = input.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_novela_template() {
        let ctx = TemplateContext {
            season: 1,
            episode: 7,
            index: 1,
            name: "sol y sombra",
            original_stem: "sol y sombra 7",
            extension: "mpg",
            case_mode: &TextCaseMode::SmartTitle,
            find_text: "",
            replace_text: "",
        };

        let out = render_template("{temp:02}-{cap:02}-{nombre}.{ext}", &ctx);
        assert_eq!(out, "01-07-Sol y Sombra.mpg");
        assert_eq!(template_presets().len(), 1);
        assert_eq!(render_template(&template_presets()[0].pattern, &ctx), out);
        assert_eq!(render_template("{num}-{cap:1}", &ctx), "01-7");
    }

    #[test]
    fn renders_find_and_replace() {
        let ctx = TemplateContext {
            season: 2,
            episode: 12,
            index: 1,
            name: "Mi_Novela",
            original_stem: "Mi_Novela_12",
            extension: "mp4",
            case_mode: &TextCaseMode::Original,
            find_text: "_",
            replace_text: " ",
        };

        let out = render_template("T{temp:02}-C{cap:02}-{nombre}.{ext}", &ctx);
        assert_eq!(out, "T02-C12-Mi Novela.mp4");
    }
}
#[test]
fn year_and_quality_from_source(){
 assert_eq!(source_tag("211 [2018].1080p",true),"2018");
 assert_eq!(source_tag("211 [2018].1080p",false),"1080p");
 assert_eq!(source_tag("S01E03",true),"");
}
