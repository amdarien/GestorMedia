use super::*;
pub struct Batch {
    pub children: Vec<(PathBuf, bool)>,
    pub changing: Option<bool>,
    pub done: Option<(usize, bool, u128)>,
    pub nfo: bool,
    pub recover: bool,
    pub names: Vec<String>,
    pub limit: usize,
    pub error: String,
    pub conflicts: Vec<usize>,

    pub notes: Vec<PathBuf>,
    pub scroll_top: bool,
    pub divert: Option<usize>,
    pub only_conflicts: bool,
    pub summary: String,
    pub unmatched: Vec<String>,
    /// Subtitles that would keep the old name while their video changes.
    pub loose: usize,
}
impl Default for Batch {
    fn default() -> Self {
        Self {
            children: vec![],
            changing: None,
            done: None,
            nfo: true,
            recover: false,
            names: Vec::new(),
            limit: 1,
            error: String::new(),
            conflicts: Vec::new(),

            notes: vec![],
            scroll_top: false,
            divert: None,
            only_conflicts: false,
            summary: String::new(),
            unmatched: vec![],
            loose: 0,
        }
    }
}
pub fn numbers(name: &str) -> Vec<String> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter(|v| !v.is_empty() && v.len() <= 5)
        .map(String::from)
        .collect()
}
impl Batch {
    pub fn reset(&mut self, n: usize) {
        self.children.clear();
        self.names = vec![String::new(); n];
        self.limit = n;
        self.notes.clear();
        self.divert = None;

        self.done = None;
        self.recover = false;
        self.conflicts.clear();
        self.only_conflicts = false;
        self.summary.clear();
        self.unmatched.clear();
        self.loose = 0;
        self.error.clear();
    }
    pub fn preview(&mut self, p: &RenamePreviewResult) {
        self.conflicts.clear();
        self.only_conflicts = false;
        let (mut videos, mut notes, mut subs) = (0, 0, 0);
        let extensions = scanner::default_video_extensions();
        for (i, item) in p.items.iter().enumerate() {
            match item.status {
                renamer::PreviewStatus::Ready => {
                    let ext = std::path::Path::new(&item.source_name)
                        .extension()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    if ext == "nfo" {
                        notes += 1;
                    } else if extensions.contains(&ext) {
                        videos += 1;
                    } else {
                        subs += 1;
                    }
                }
                renamer::PreviewStatus::Unchanged | renamer::PreviewStatus::Disabled => {}
                _ => self.conflicts.push(i),
            }
        }
        self.scroll_top = !self.conflicts.is_empty();
        self.summary = format!(
            "{videos} vídeo{}   ·   {notes} NFO   ·   {subs} subtítulo{}",
            if videos == 1 { "" } else { "s" },
            if subs == 1 { "" } else { "s" }
        );
    }
}
impl Desktop {
    pub fn batch_home(&mut self, ui: &mut Ui) {
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some((n, undone, ms)) = self.batch.done {
                ui.colored_label(
                    palette().ok,
                    RichText::new(if undone {
                        "Lote deshecho"
                    } else {
                        "Renombrado completado"
                    })
                    .size(20.),
                );
                if n == 0 {
                    ui.label(if undone {
                        "Se revisaron los avisos del lote."
                    } else {
                        "Avisos de capítulos procesados."
                    });
                } else {
                    ui.label(format!(
                        "{} {} en {ms} ms.",
                        match (undone, n) {
                            (true, 1) => "Se restauró",
                            (true, _) => "Se restauraron",
                            (false, 1) => "Se renombró",
                            (false, _) => "Se renombraron",
                        },
                        count(n, "archivo")
                    ));
                }
                if !undone {
                    muted(ui, &self.batch.summary);
                }
                ui.add(Label::new(RichText::new(&self.path).monospace()).truncate())
                    .on_hover_text(&self.path);
                ui.separator();
            } else {
                ui.heading("Elige una carpeta de vídeos");
            }
            muted(
                ui,
                "Arrastra una carpeta aquí o selecciónala para revisar el siguiente lote.",
            );
            if !self.batch.error.is_empty() {
                ui.colored_label(palette().error, &self.batch.error);
            }
            ui.horizontal_wrapped(|ui| {
                if primary(
                    ui,
                    if self.batch.done.is_some() {
                        "Seleccionar otra carpeta"
                    } else {
                        "Elegir carpeta"
                    },
                ) {
                    self.pick_batch();
                }
                if ui.button("Varias carpetas").clicked() {
                    self.pick_seasons();
                }
                if ui.button("Inicio").clicked() {
                    self.tab = 0;
                }
                if self.batch.done.is_some_and(|(_, undone, _)| !undone)
                    && ui
                        .button(RichText::new("Deshacer lote").color(palette().error))
                        .clicked()
                {
                    self.journal.load(false, 0);
                    if let Some(info) = self.journal.undo_latest() {
                        self.undo_info = Some(info);
                        self.journal.open = false;
                        self.confirm = Some(true);
                    }
                }
            });
        });
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stays_after_rename_and_undo() {
        let mut app = Desktop {
            tab: 2,
            ..Default::default()
        };
        for undo in [false, true] {
            app.batch.changing = Some(undo);
            app.start("test", |_, _| Ok(Event::Changed(4, "ok".into(), None)));
            let ctx = Context::default();
            for _ in 0..100 {
                app.poll(&ctx);
                if app.rx.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            assert_eq!(app.tab, 2);
            assert_eq!(app.batch.done.map(|v| (v.0, v.1)), Some((4, undo)));
            assert!(app.preview.is_none() && app.scan.is_none());
        }
        app.batch.reset(5);
        assert!(app.batch.done.is_none());
        assert_eq!(app.batch.names.len(), 5);
    }
    #[test]
    fn numbers_in_order() {
        assert_eq!(
            numbers("Serie 2020 1x03 1080p"),
            ["2020", "1", "03", "1080"]
        );
    }
}
