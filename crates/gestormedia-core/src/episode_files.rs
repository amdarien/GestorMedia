use super::*;
use crate::renamer::{self, NumberingMode, RenameItemInput, RenamePreviewResult};
use crate::template::{render_template, TemplateContext};
use std::collections::BTreeMap;

// Names come from the final, corrected preview. Never extend beyond the last known episode.
pub fn missing_notes(req: &RenamePreviewRequest, p: &RenamePreviewResult) -> Vec<PathBuf> {
    let mut notes = Vec::new();
    let pattern = req.pattern.to_lowercase();
    if p.conflict_count != 0
        || req.organize
        || !["{cap", "{episode", "{ep", "{c}", "{c:"]
            .iter()
            .any(|t| pattern.contains(t))
    {
        return notes;
    }
    let mut seasons = BTreeMap::new();
    for (input, item) in req.items.iter().zip(&p.items) {
        if input.companion_suffix.is_some() {
            continue;
        }
        if !input.enabled
            || (matches!(req.numbering_mode, NumberingMode::DetectedOrSequential)
                && input.episode_override.is_none()
                && input.detected_episode.is_none())
        {
            return Vec::new();
        }
        let path = Path::new(&item.source_path);
        let Some(dir) = path.parent() else { continue };
        let stem = path
            .file_stem()
            .and_then(|x| x.to_str())
            .unwrap_or_default();
        let span = crate::parser::episode_range(stem).map_or(0, |(a, b)| b.saturating_sub(a));
        seasons
            .entry((dir, item.effective_season, item.effective_name.as_str()))
            .or_insert_with(Vec::new)
            .push((
                item.effective_episode,
                item.effective_episode.saturating_add(span),
            ));
    }
    let mut seen = HashSet::new();
    for ((dir, season, name), mut list) in seasons {
        list.sort_unstable();
        let mut previous = None::<u32>;
        for (start, end) in list {
            if let Some(last) = previous {
                if start.saturating_sub(last) > 101
                    || notes.len() + start.saturating_sub(last.saturating_add(1)) as usize > 100
                {
                    return Vec::new();
                }
                for episode in last.saturating_add(1)..start {
                    let mut base = render_template(
                        &req.pattern,
                        &TemplateContext {
                            season,
                            episode,
                            index: episode,
                            name,
                            original_stem: "",
                            extension: "txt",
                            case_mode: &req.case_mode,
                            find_text: &req.find_text,
                            replace_text: &req.replace_text,
                        },
                    );
                    if !base.to_lowercase().ends_with(".txt") {
                        base.push_str(".txt");
                    }
                    let file = renamer::decorate_name(&base, &req.prefix, &req.suffix);
                    if renamer::validate_filename(&file).is_some()
                        || !seen.insert(file.to_lowercase())
                    {
                        return Vec::new();
                    }
                    let path = dir.join(file);
                    if !path.exists() {
                        notes.push(path);
                    }
                }
            }
            previous = Some(previous.unwrap_or(0).max(end));
        }
    }
    notes
}
fn batch(pattern: &str) -> RenameBatchRecord {
    RenameBatchRecord {
        batch_id: Uuid::new_v4().to_string(),
        timestamp_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        pattern: pattern.into(),
        operations: vec![],
    }
}
impl Store {
    pub fn to_error(&mut self, item: &RenameItemInput) -> io::Result<String> {
        let src = Path::new(&item.source_path);
        let dst = src.with_file_name("Error").join(
            src.file_name()
                .ok_or_else(|| io::Error::other("Falta el nombre"))?,
        );
        if dst.try_exists()? {
            return Err(io::Error::other(
                "Ya existe un archivo con ese nombre en Error. Se conservan ambos.",
            ));
        }
        let mut b = batch("Mover a Error");
        b.operations.push(renamer::RenameOperation {
            from_path: item.source_path.clone(),
            to_path: dst.display().to_string(),
            signature: item.signature.clone(),
        });
        self.commit(&b, false)?;
        Ok(dst.display().to_string())
    }
    pub fn apply_with_notes(
        &mut self,
        req: &RenamePreviewRequest,
        p: &RenamePreviewResult,
        notes: &[PathBuf],
    ) -> io::Result<(ApplyRenameResult, usize)> {
        if notes.is_empty() {
            return self.apply_checked(req, Some(p)).map(|r| (r, 0));
        }
        if notes != missing_notes(req, p) || p.conflict_count != 0 {
            return Err(io::Error::other(
                "Cambió la lista de capítulos. Revisa la vista previa.",
            ));
        }
        for path in notes {
            crate::shelf::outside(path)?;
        }
        for item in &req.items {
            if item.enabled
                && item.companion_suffix.is_none()
                && signature(Path::new(&item.source_path))? != item.signature
            {
                return Err(io::Error::other(
                    "Cambió el vídeo de origen. Analiza otra vez.",
                ));
            }
        }
        self.db
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS episode_notes(batch TEXT, path TEXT, stamp TEXT)",
            )
            .map_err(io::Error::other)?;
        let result = if p.ready_count > 0 {
            self.apply_checked(req, Some(p))?
        } else {
            let actual = build_preview(req);
            if actual.ready_count != 0
                || actual.conflict_count != 0
                || missing_notes(req, &actual) != notes
            {
                return Err(io::Error::other(
                    "Revisa los capítulos antes de crear los TXT.",
                ));
            }
            ApplyRenameResult {
                batch: batch("Avisos de capítulos pendientes"),
                renamed_count: 0,
            }
        };
        let id = &result.batch.batch_id;
        let mut count = 0;
        for path in notes {
            let created = (|| -> io::Result<()> {
                let mut f = fs::File::create_new(path)?;
                writeln!(f, "Capítulo pendiente · GestorMedia · {id}")?;
                drop(f);
                self.db
                    .execute(
                        "INSERT INTO episode_notes VALUES (?1,?2,?3)",
                        rusqlite::params![id, path.to_string_lossy(), signature(path)?],
                    )
                    .map_err(io::Error::other)?;
                Ok(())
            })();
            if created.is_ok() {
                count += 1;
            }
        }
        if result.renamed_count == 0 {
            if count == 0 {
                return Err(io::Error::other(
                    "No se pudo crear ningún TXT. Comprueba los permisos y los nombres.",
                ));
            }
            if let Err(e) = self.commit(&result.batch, false) {
                self.undo_notes(id);
                return Err(e);
            }
        }
        Ok((result, count))
    }
    pub(super) fn undo_notes(&self, id: &str) {
        let Ok(mut q) = self
            .db
            .prepare("SELECT path,stamp FROM episode_notes WHERE batch=?1")
        else {
            return;
        };
        if let Ok(rows) = q.query_map([id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        }) {
            for (path, stamp) in rows.flatten() {
                let path = Path::new(&path);
                let expected = format!("Capítulo pendiente · GestorMedia · {id}\n");
                if path
                    .extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("txt"))
                    && crate::shelf::outside(path).is_ok()
                    && fs::symlink_metadata(path).is_ok_and(|m| m.is_file())
                    && signature(path).is_ok_and(|s| s == stamp)
                    && fs::read(path).is_ok_and(|data| data == expected.as_bytes())
                {
                    let _ = fs::remove_file(path);
                }
            }
        }
        let _ = self
            .db
            .execute("DELETE FROM episode_notes WHERE batch=?1", [id]);
    }
}
