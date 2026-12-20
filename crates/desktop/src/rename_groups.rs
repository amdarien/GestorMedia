use super::*;
use std::collections::{BTreeMap, HashSet};

#[derive(Default)]
pub(crate) struct Groups {
    pub rows: Vec<usize>,
    pub headings: BTreeMap<usize, String>,
    pub starts: Vec<usize>,
    pub expanded: HashSet<usize>,
    pub links: BTreeMap<String, String>,
    pub open: bool,
    chosen: Option<String>,
    query: String,
    focus: bool,
}
impl Groups {
    pub fn index(&mut self, req: &RenamePreviewRequest, p: &RenamePreviewResult) {
        self.starts.clear();
        for (i, item) in req.items.iter().enumerate() {
            if item.companion_suffix.is_none() {
                self.starts.push(i);
            } else if Self::conflict(p, i) {
                self.expanded.insert(self.starts.len() - 1);
            }
        }
        self.starts.push(req.items.len());
        self.rebuild(p);
    }
    pub fn conflict(p: &RenamePreviewResult, i: usize) -> bool {
        !matches!(p.items[i].status, Ready | Disabled | Unchanged)
    }
    pub fn rebuild(&mut self, p: &RenamePreviewResult) {
        self.rows.clear();
        self.headings.clear();
        let folder = |i: usize| {
            std::path::Path::new(&p.items[i].source_path)
                .parent()
                .unwrap_or_else(|| std::path::Path::new(""))
        };
        let mut blocks = Vec::new();
        let mut start = 0;
        let total = self.starts.len().saturating_sub(1);
        for end in 1..=total {
            if end == total || folder(self.starts[start]) != folder(self.starts[end]) {
                blocks.push(start..end);
                start = end;
            }
        }
        let multi = blocks.len() > 1;
        blocks.sort_by_key(|b| {
            !(self.starts[b.start]..self.starts[b.end]).any(|i| Self::conflict(p, i))
        });
        for block in blocks {
            if multi {
                let first = self.starts[block.start];
                let dir = folder(first)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                let n = block.len();
                self.headings.insert(
                    self.rows.len(),
                    format!(
                        "Temporada {:02}    ·    {}    ·    {} vídeo{}",
                        p.items[first].effective_season,
                        dir,
                        n,
                        if n == 1 { "" } else { "s" }
                    ),
                );
                self.rows.push(first);
            }
            for priority in [true, false] {
                for owner in block.clone() {
                    let pair = &self.starts[owner..owner + 2];
                    let range = pair[0]..pair[1];
                    if range.clone().any(|i| Self::conflict(p, i)) != priority {
                        continue;
                    }
                    self.rows.push(pair[0]);
                    if self.expanded.contains(&owner) {
                        self.rows.extend(range.skip(1));
                    }
                }
            }
        }
    }
    pub fn show(&mut self) {
        self.open = true;
        self.choose(None);
    }
    fn choose(&mut self, name: Option<String>) {
        self.chosen = name;
        self.query.clear();
        self.focus = true;
    }
    pub fn dialog(
        &mut self,
        ctx: &Context,
        batch: &batch::Batch,
        scan: &ScanResult,
        selected: &[bool],
    ) -> bool {
        if !self.open {
            return false;
        }
        let mut changed = false;
        let mut close = false;
        let response = Modal::new(Id::new("unmatched-nfo")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 72.).clamp(240., 560.));
            ui.spacing_mut().item_spacing.y = 8.;
            ui.heading(if self.chosen.is_some() {
                "Elegir vídeo"
            } else {
                "NFO sin asociar"
            });
            if let Some(name) = &self.chosen {
                ui.add(Label::new(mono(name, palette().accent)).truncate())
                    .on_hover_text(name);
                muted(
                    ui,
                    "Selecciona un vídeo del lote. Podrás revisar el nombre antes de aplicar.",
                );
            } else {
                muted(
                    ui,
                    "Elige un NFO para asociarlo a un vídeo. Los pendientes quedan intactos.",
                );
            }
            let search = ui.add(
                TextEdit::singleline(&mut self.query)
                    .desired_width(f32::INFINITY)
                    .hint_text("Buscar por nombre o capítulo"),
            );
            if std::mem::take(&mut self.focus) {
                search.request_focus();
            }
            let q = self.query.trim().to_lowercase();
            let mut options = Vec::new();
            if self.chosen.is_some() {
                for (i, f) in scan.files.iter().enumerate() {
                    let parent =
                        std::path::Path::new(&scan.directory).join(self.chosen.as_ref().unwrap());
                    if parent.parent() == Some(std::path::Path::new(&f.parent_dir))
                        && selected[i]
                        && (q.is_empty() || f.file_name.to_lowercase().contains(&q))
                    {
                        options.push((f.file_name.as_str(), Some(&f.full_path)));
                    }
                }
            } else {
                for f in &batch.unmatched {
                    if q.is_empty() || f.to_lowercase().contains(&q) {
                        options.push((f.as_str(), None));
                    }
                }
            }
            let h = (ctx.screen_rect().height() - 300.).clamp(76., 340.);
            ScrollArea::vertical()
                .id_salt(("nfo-options", &self.chosen, &q))
                .max_height(h)
                .show_rows(ui, 34., options.len(), |ui, range| {
                    for i in range {
                        let (name, path) = options[i];
                        if ui
                            .add_sized([ui.available_width(), 34.], Button::new(name).truncate())
                            .on_hover_text(name)
                            .clicked()
                        {
                            if let Some(path) = path {
                                if let Some(owner) =
                                    scan.files.iter().position(|f| &f.full_path == path)
                                {
                                    self.expanded.insert(owner);
                                }
                                self.links.insert(self.chosen.take().unwrap(), path.clone());
                                close = true;
                                changed = true;
                            } else {
                                self.choose(Some(name.to_owned()));
                            }
                        }
                    }
                });
            if options.is_empty() {
                muted(ui, "Sin coincidencias en el lote.");
            }
            ui.horizontal_wrapped(|ui| {
                if self.chosen.is_some() && ui.button("Volver").clicked() {
                    self.choose(None);
                }
                if ui.button("Cerrar").clicked() {
                    close = true;
                }
            });
        });
        if close || response.should_close() {
            self.open = false;
        }
        changed
    }
}
