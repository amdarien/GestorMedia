#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod appearance;
mod art;
mod batch;
mod browser;
mod journal;
mod license;
mod license_format;
mod metadata;
mod model;
mod quota;
mod rename_view;
mod seasons;
mod shell;
use appearance::palette;
mod settings;
mod store;
mod theme;
mod tools;
mod updates;
mod window;
use eframe::egui::*;
use gestormedia_core::{
    duplicates,
    history::Store,
    inventory::{self, Drive},
    renamer::{self, RenamePreviewRequest, RenamePreviewResult},
    scanner::{self, ScanOptions, ScanResult},
};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

const TABS: [&str; 7] = [
    "Mis discos",
    "Biblioteca",
    "Renombrar",
    "Duplicados",
    "Limpieza",
    "Traslados",
    "Apariencia y ajustes",
];
fn card() -> Frame {
    theme::glass()
}
fn muted(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).color(palette().dim).size(13.));
}
fn primary(ui: &mut Ui, s: &str) -> bool {
    let response = ui.add(
        Button::new(RichText::new(s).color(palette().on))
            .wrap_mode(TextWrapMode::Extend)
            .fill(palette().accent),
    );
    theme::primary_feedback(ui, &response);
    response.clicked()
}
fn bytes(n: u64) -> String {
    let size = n as f64;
    match n {
        0..1024 => format!("{n} B"),
        1024..1_048_576 => format!("{:.1} KB", size / 1024.),
        1_048_576..1_073_741_824 => format!("{:.1} MB", size / 1_048_576.),
        1_073_741_824..1_099_511_627_776 => format!("{:.1} GB", size / 1_073_741_824.),
        _ => format!("{:.2} TB", size / 1_099_511_627_776.),
    }
}
/// "1 archivo" or "3 archivos". For names whose plural only adds an s.
fn count(n: usize, name: &str) -> String {
    format!("{n} {name}{}", if n == 1 { "" } else { "s" })
}
fn data() -> PathBuf {
    std::env::current_exe()
        .unwrap()
        .parent()
        .unwrap()
        .join("Datos")
        .join("Nativo")
}
enum Event {
    Drives(Vec<Drive>),
    Browse(browser::Folder, bool),
    Folder(Option<PathBuf>),
    ScanFolder(Option<PathBuf>),
    Seasons(Vec<PathBuf>),
    Progress(usize, usize),
    Scan(
        ScanResult,
        store::Update,
        bool,
        Vec<bool>,
        Vec<(PathBuf, bool)>,
    ),
    Init(
        Vec<Drive>,
        store::Collection,
        store::Settings,
        Option<String>,
    ),
    Lookup(store::Meta),
    Imported(usize, usize, store::Collection),
    Tool(tools::Output),
    Preview(
        Box<RenamePreviewRequest>,
        RenamePreviewResult,
        Vec<String>,
        Vec<PathBuf>,
        usize,
    ),
    Diverted(Option<usize>, String, Option<store::Update>),
    Duplicates(duplicates::Report),
    Changed(usize, String, Option<store::Update>),

    Error(String),
}
type SendMsg = mpsc::Sender<Event>;
#[derive(Default)]
struct Desktop {
    batch: batch::Batch,
    applied: Option<appearance::AppearanceSettings>,
    backdrop: bool,
    shell: shell::Chrome,
    journal: journal::Journal,
    news: bool,
    gaps: String,
    first: u32,
    corrections: Vec<String>,
    live: rename_view::Live,
    prefix: String,
    suffix: String,
    list_view: bool,
    tab: usize,
    drives: Vec<Drive>,
    browser: browser::Browser,
    path: String,
    recursive: bool,
    scan: Option<ScanResult>,
    library_data: store::Collection,
    posters: art::Posters,
    prefs: store::Settings,
    // Until the saved preferences are read, writing would replace them with the defaults.
    prefs_ready: bool,
    unsaved: Option<Instant>,
    edit: store::Meta,
    config: settings::Config,
    license: license::Panel,
    limit_notice: String,
    limit_reached: bool,
    updater: updates::Updates,
    tools: tools::Tools,
    search: String,
    visible: Vec<usize>,
    current: Option<usize>,
    title: String,
    pattern: String,
    season: u32,
    seq: bool,
    subtitles: bool,
    selected: Vec<bool>,
    preview: Option<(Box<RenamePreviewRequest>, RenamePreviewResult)>,
    dups: Option<duplicates::Report>,
    rx: Option<mpsc::Receiver<Event>>,
    cancel: Arc<AtomicBool>,
    busy: String,
    status: String,
    elapsed: Option<Instant>,
    progress: (usize, usize),
    confirm: Option<bool>,
    undo_info: Option<(String, String)>,
    scanned_subfolders: bool,
    smoke: bool,
    smoke_frame: usize,
    mutating: bool,
    filter: usize,
}
impl Desktop {
    fn start(
        &mut self,
        caption: &str,
        work: impl FnOnce(SendMsg, Arc<AtomicBool>) -> Result<Event, String> + Send + 'static,
    ) {
        if self.rx.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.cancel = Arc::default();
        let stop = self.cancel.clone();
        self.busy = caption.into();
        self.progress = (0, 0);
        self.elapsed = Some(Instant::now());
        std::thread::spawn(move || {
            let result = work(tx.clone(), stop);
            let _ = tx.send(result.unwrap_or_else(Event::Error));
        });
    }
    fn browse(&mut self, root: PathBuf, new: bool) {
        self.start("Leyendo carpeta", move |_, stop| {
            browser::read(root, &stop).map(|f| Event::Browse(f, new))
        })
    }
    fn init(&mut self) {
        self.start("Abriendo biblioteca", |_, _| {
            let mut db = store::db(&data()).map_err(|e| e.to_string())?;
            let imported = store::import_previous(&mut db, &data())
                .map_err(|e| format!("No se pudo importar el catálogo anterior. {e}"))
                .err();
            let library = store::load(&db).map_err(|e| e.to_string())?;
            let (prefs, reset) = store::preferences(&db).map_err(|e| e.to_string())?;
            let damaged = (library.damaged > 0).then(|| {
                format!(
                    "{} de la biblioteca no se pudieron leer. Analiza de nuevo tus carpetas.",
                    count(library.damaged, "registro")
                )
            });
            let notice: Vec<_> = [reset, damaged, imported].into_iter().flatten().collect();
            Ok(Event::Init(
                inventory::drives(),
                library,
                prefs,
                (!notice.is_empty()).then(|| notice.join(" ")),
            ))
        })
    }
    fn drives(&mut self) {
        self.start("Leyendo unidades", |_, _| {
            Ok(Event::Drives(inventory::drives()))
        })
    }
    fn scan(&mut self) {
        if self.tab == 2 {
            self.recursive = false;
            self.journal.open = false;
        }
        self.scan_selected(Vec::new());
    }
    fn scan_selected(&mut self, only: Vec<PathBuf>) {
        self.scan_inputs(only, vec![]);
    }
    fn open_seasons(&mut self, paths: Vec<PathBuf>) {
        let Some(first) = paths.first() else { return };
        let dir = if paths.len() == 1 {
            first.as_path()
        } else {
            let Some(parent) = first
                .parent()
                .filter(|root| paths.iter().all(|p| p.parent() == Some(*root)))
            else {
                self.status = "Selecciona las temporadas de una misma carpeta principal.".into();
                return;
            };
            parent
        };
        self.path = dir.display().to_string();
        self.tab = 2;
        self.recursive = false;
        self.journal.open = false;
        self.scan_inputs(vec![], if paths.len() > 1 { paths } else { vec![] });
    }
    fn scan_inputs(&mut self, only: Vec<PathBuf>, folders: Vec<PathBuf>) {
        let rename = self.tab == 2;
        let opts = ScanOptions {
            directory: self.path.trim().trim_matches('"').to_string(),
            recursive: self.recursive && !rename,
            extensions: scanner::default_video_extensions(),
        };
        if opts.directory.is_empty() {
            return;
        }
        if self.tab == 2 {
            self.scan = None;
            self.live = Default::default();
            self.preview = None;
            self.batch.reset(0);
        }
        let smoke = self.smoke;
        self.start("Analizando vídeos", move |tx, stop| {
            let active = || !stop.load(Ordering::Relaxed);
            let progress = |_: &std::path::Path, n, total| {
                let _ = tx.send(Event::Progress(n, total));
            };
            let mut children = Vec::new();
            let (s, scopes) = if rename && only.is_empty() {
                seasons::scan(&opts.directory, &folders, &active, &progress, &mut children)?
            } else {
                let s =
                    scanner::scan_progress(&opts, &active, &progress).map_err(|e| e.to_string())?;
                let scope = vec![s.directory.clone()];
                (s, scope)
            };

            if !active() {
                return Err("Análisis cancelado".into());
            }
            let library = if smoke {
                store::Update::Delta(Default::default(), s.files.clone())
            } else {
                store::index_scopes(
                    &mut store::db(&data()).map_err(|e| e.to_string())?,
                    &s,
                    opts.recursive,
                    &scopes,
                )
                .map_err(|e| e.to_string())?
            };
            let select = if only.is_empty() {
                vec![true; s.files.len()]
            } else {
                let keys: std::collections::HashSet<_> = only
                    .iter()
                    .map(|p| p.to_string_lossy().to_lowercase())
                    .collect();
                let chosen: Vec<bool> = s
                    .files
                    .iter()
                    .map(|f| keys.contains(&f.full_path.to_lowercase()))
                    .collect();
                if !chosen.contains(&true) {
                    return Err("No se encontraron vídeos compatibles en la selección.".into());
                }
                chosen
            };
            Ok(Event::Scan(s, library, opts.recursive, select, children))
        });
    }
    fn filter(&mut self) {
        let q = store::fold(self.search.trim());
        self.visible = self
            .library_data
            .works
            .iter()
            .enumerate()
            .filter(|(i, w)| {
                (self.filter == 0
                    || self.filter == if w.series { 2 } else { 1 }
                    || (self.filter == 3
                        && (self.library_data.has_gap(w)
                            || (!self.library_data.local(w, &self.prefs)
                                && self
                                    .library_data
                                    .info
                                    .get(&store::key(w))
                                    .is_none_or(|m| m.source.is_empty())))))
                    && (q.is_empty() || self.library_data.search[*i].contains(&q))
            })
            .map(|(i, _)| i)
            .collect();
    }
    fn poll(&mut self, ctx: &Context) {
        while let Some(rx) = &self.rx {
            ctx.request_repaint_after(Duration::from_millis(50));
            let event = match rx.try_recv() {
                Ok(Event::Progress(n, t)) => {
                    self.progress = (n, t);
                    continue;
                }
                Ok(e) => e,
                Err(mpsc::TryRecvError::Empty) => break,
                _ => Event::Error("La tarea se interrumpió. Vuelve a analizar la carpeta.".into()),
            };
            // A stopped transfer still changes the location of the files it moved.
            let event = match event {
                Event::Tool(tools::Output::Moved(n, msg, library, jobs)) => {
                    self.tools.transferred(&msg, jobs);
                    if n > 0 {
                        Event::Changed(n, msg, library)
                    } else {
                        Event::Error(msg)
                    }
                }
                event => event,
            };
            self.rx = None;
            self.license.invalidate();
            self.mutating = false;
            let ms = self.elapsed.take().unwrap().elapsed().as_millis();
            match event {
                Event::Progress(..) => unreachable!("progress is handled above"),
                Event::Browse(f, new) => {
                    self.path = f.root.display().to_string();
                    self.status = format!("{}   ·   {ms} ms", count(f.rows.len(), "elemento"));
                    self.browser.opened(f, new)
                }
                Event::Drives(v) => {
                    self.drives = v;
                    self.status = "Elige una unidad o arrastra una carpeta a la ventana".into()
                }
                Event::Folder(Some(p)) => self.browse(p, true),
                Event::Seasons(paths) => self.open_seasons(paths),
                Event::ScanFolder(Some(path)) => {
                    self.path = path.display().to_string();
                    self.scan()
                }
                Event::Folder(None) | Event::ScanFolder(None) => {}
                Event::Init(drives, library, prefs, notice) => {
                    self.drives = drives;
                    self.list_view = prefs.prefer_list;
                    self.prefs = prefs;
                    self.prefs_ready = true;
                    self.prefs.appearance.merge_shortcuts();
                    self.prefs.motion = self.prefs.appearance.animations_enabled;
                    self.library_data = library;
                    self.filter();
                    self.status = format!("{} títulos guardados en el equipo", self.visible.len());
                    if let Some(message) = notice {
                        self.status = message;
                    }
                    if self.prefs.updates && !cfg!(feature = "trial") {
                        self.updater.check(self.prefs.beta_updates, true)
                    }
                }
                Event::Lookup(info) => {
                    self.posters.retry();
                    self.edit = info;
                    self.status = "Revisa el resultado y pulsa Guardar ficha".into()
                }
                Event::Imported(ok, pending, library) => {
                    self.posters.retry();
                    self.library_data = library;
                    self.filter();
                    self.status = format!("Fichas actualizadas  {ok}     Pendientes  {pending}")
                }
                Event::Tool(output) => self.tool_result(output),
                Event::Scan(s, library, recursive, select, children) => {
                    self.scanned_subfolders = recursive;
                    self.library_data.update(library);
                    self.status = format!(
                        "Vídeos  {}     ·     Títulos  {}     ·     Avisos  {}     ·     {ms} ms",
                        s.files.len(),
                        self.library_data.works.len(),
                        s.warnings.len()
                    );
                    self.title = model::suggested(&s);
                    self.season = s.suggested_season;
                    self.path = s.directory.clone();
                    self.selected = select;
                    self.gaps = model::gaps(&s);
                    self.corrections = vec![String::new(); s.files.len()];
                    self.batch.reset(s.files.len());
                    self.batch.children = children;
                    self.live = Default::default();
                    self.journal.open = false;
                    self.scan = Some(s);
                    self.search.clear();
                    self.current = None;
                    self.filter = 0;
                    self.filter();
                    self.dups = None;
                    self.preview = None;
                    if self.tab == 0 {
                        self.tab = 1
                    }
                }
                Event::Preview(req, p, unmatched, notes, loose) => {
                    self.batch.loose = loose;
                    self.batch.notes = notes;
                    self.batch.unmatched = unmatched;
                    self.batch.error.clear();
                    self.live.index(&req, &p);
                    self.batch.preview(&p);
                    self.status = format!(
                        "{} listos   ·   {} conflictos   ·   {} sin cambios",
                        p.ready_count, p.conflict_count, p.unchanged_count
                    );
                    self.preview = Some((req, p))
                }
                Event::Duplicates(d) => {
                    self.status = format!(
                        "{} vídeos analizados   ·   {} grupos   ·   {} avisos",
                        d.scanned,
                        d.groups.len(),
                        d.warnings.len()
                    );
                    self.dups = Some(d)
                }

                Event::Diverted(video, msg, library) => {
                    if let Some(i) = video {
                        if let Some(s) = self.scan.as_mut() {
                            s.files.remove(i);
                            self.gaps = model::gaps(s);
                        }
                        self.batch.names.remove(i);
                        self.selected.remove(i);
                        self.corrections.remove(i);
                        self.batch.limit = self.selected.len();
                    }
                    if let Some(change) = library {
                        self.library_data.update(change);
                        self.filter();
                    }
                    self.status = msg;
                    self.dups = None;
                    self.current = None;
                    self.browser = Default::default();
                    self.preview = None;
                    self.batch.notes.clear();
                    self.batch.only_conflicts = false;
                    self.batch.error.clear();
                    self.live = Default::default();
                    ctx.request_repaint();
                }
                Event::Changed(n, msg, library) => {
                    if msg.contains("TXT") {
                        if n == 0 {
                            self.batch.summary = msg.clone();
                        } else {
                            self.batch.summary.push_str(&format!("   ·   {msg}"));
                        }
                    }
                    if let Some(undo) = self.batch.changing.take() {
                        self.batch.done = Some((n, undo, ms));
                        self.tab = 2;
                    }
                    self.status = msg;
                    self.journal.open = false;
                    self.browser = browser::Browser::default();
                    self.scan = None;
                    self.preview = None;
                    if let Some(change) = library {
                        self.library_data.update(change);
                    }
                    self.current = None;
                    self.filter();
                    self.dups = None;
                }
                Event::Error(msg) => {
                    self.batch.changing = None;
                    if self.tab == 2 {
                        self.batch.error = msg.clone();
                        self.live.failed = true;
                    }
                    self.status = msg;
                    self.preview = None
                }
            }
        }
    }
    fn change(&mut self, undo: bool) {
        let count = if undo {
            0
        } else {
            self.preview.as_ref().map_or(0, |(_, p)| p.ready_count) + self.batch.notes.len()
        };
        let Some(mut permit) = self.permit(count) else {
            return;
        };
        self.batch.changing = Some(undo);
        self.batch.error.clear();
        let prepared = self.preview.take();
        let notes = std::mem::take(&mut self.batch.notes);
        let expected = self.undo_info.take();
        self.mutating = true;
        self.start(
            if undo {
                "Deshaciendo lote"
            } else {
                "Renombrando archivos"
            },
            move |_, _| {
                let mut db = Store::for_command(&data()).map_err(|e| e.to_string())?;
                let mut created = 0;
                let (n, paths): (usize, Vec<(String, String)>) = if undo {
                    let (_, page) = db.page(0, 1).map_err(|e| e.to_string())?;
                    let last = page.first().ok_or("Sin lotes para deshacer")?;
                    if expected.as_ref().map(|v| &v.0) != Some(&last.batch_id) {
                        return Err("El último lote ha cambiado. Compruébalo de nuevo.".into());
                    }
                    (
                        db.undo(&last.batch_id).map_err(|e| e.to_string())?,
                        last.operations
                            .iter()
                            .map(|o| (o.to_path.clone(), o.from_path.clone()))
                            .collect(),
                    )
                } else {
                    let (req, preview) = prepared.ok_or("Revisa la vista previa")?;
                    let (result, count) = db
                        .apply_with_notes(&req, &preview, &notes)
                        .map_err(|e| e.to_string())?;
                    permit.completed(result.renamed_count + count);
                    created = count;
                    (
                        result.renamed_count,
                        result
                            .batch
                            .operations
                            .into_iter()
                            .map(|o| (o.from_path, o.to_path))
                            .collect(),
                    )
                };
                let mut event = Self::after_move(n, &paths);
                if !undo && !notes.is_empty() {
                    if let Event::Changed(_, msg, _) = &mut event {
                        msg.push_str(&format!(" · TXT creados {created} de {}", notes.len()));
                    }
                }
                Ok(event)
            },
        )
    }
    fn after_move(n: usize, paths: &[(String, String)]) -> Event {
        let result = store::db(&data()).and_then(|mut db| store::moved(&mut db, paths));
        let done = format!(
            "{} actualizado{}",
            count(n, "archivo"),
            if n == 1 { "" } else { "s" }
        );
        match result {
            Ok(library) => Event::Changed(n, done, Some(library)),
            Err(e) => Event::Changed(
                n,
                format!("{done}. Repite el análisis para refrescar la biblioteca. {e}"),
                None,
            ),
        }
    }
    fn disks(&mut self, ui: &mut Ui) {
        let mut open = None;
        let browsing = self.browser.current().is_some();
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let caption = "Elegir carpeta…";
                let button = WidgetText::from(caption)
                    .into_galley(
                        ui,
                        Some(TextWrapMode::Extend),
                        f32::INFINITY,
                        TextStyle::Button,
                    )
                    .size()
                    .x
                    + ui.spacing().button_padding.x * 2.
                    + ui.spacing().item_spacing.x;
                let width = (ui.available_width() - button - 20.).max(100.);
                ui.add(
                    theme::input(&mut self.path)
                        .font(TextStyle::Monospace)
                        .desired_width(width)
                        .hint_text(if width < 330. {
                            "Pega o arrastra una carpeta"
                        } else {
                            "Pega una ruta o arrastra una carpeta"
                        }),
                );
                if ui
                    .button(caption)
                    .on_hover_text("Elegir una carpeta para ver su contenido")
                    .clicked()
                {
                    self.start("Eligiendo carpeta", |_, _| {
                        Ok(Event::Folder(rfd::FileDialog::new().pick_folder()))
                    })
                }
            });
            ui.horizontal(|ui| {
                theme::check(ui, &mut self.recursive, "Incluir subcarpetas");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let empty = self.path.trim().is_empty();
                    if primary(ui, "Analizar vídeos") {
                        if empty {
                            self.start("Eligiendo carpeta", |_, _| {
                                Ok(Event::ScanFolder(rfd::FileDialog::new().pick_folder()))
                            })
                        } else {
                            self.scan()
                        }
                    }
                    if !empty && ui.button("Explorar").clicked() {
                        open = Some((PathBuf::from(self.path.trim().trim_matches('"')), true))
                    }
                });
            });
        });
        ui.add_space(10.);
        if browsing {
            if let Some((root, new)) = self.browser.show(
                ui,
                &self.prefs.appearance.inspector_position,
                &self.prefs.profiles,
            ) {
                open = Some((root, new))
            }
            if let Some((root, profile)) = self.browser.rename.take() {
                if let Some(name) = profile {
                    if let Some(p) = self.prefs.profiles.get(&name).cloned() {
                        self.use_profile(name, &p);
                    }
                }
                self.tab = 2;
                self.journal.open = false;
                self.recursive = false;
                self.path = root.display().to_string();
                self.scan();
                return;
            }
            if self.browser.current().is_none() {
                self.path.clear()
            }
        }
        if !browsing {
            ui.horizontal(|ui| {
                ui.heading("Unidades detectadas");
                muted(
                    ui,
                    count(
                        self.drives.iter().filter(|d| !d.unavailable).count(),
                        "disponible",
                    ),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Actualizar").clicked() {
                        self.drives()
                    }
                });
            });
            if self.drives.is_empty() {
                muted(
                    ui,
                    "No hay unidades disponibles. Puedes elegir una carpeta manualmente.",
                );
            }
            if let Some(root) =
                theme::drive_cards(ui, &self.drives, self.prefs.motion && !self.smoke)
            {
                open = Some((root, true))
            }
            ui.add_space(14.);
            if !self.library_data.works.is_empty() {
                ui.horizontal(|ui| {
                    ui.heading("Biblioteca");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Ver todos").clicked() {
                            self.current = None;
                            self.search.clear();
                            self.filter = 0;
                            self.filter();
                            self.tab = 1;
                        }
                    });
                });
                let cols = (ui.available_width() / 270.).floor().clamp(1., 4.) as usize;
                ui.columns(cols, |uis| {
                    for (i, w) in self.library_data.works.iter().take(cols * 3).enumerate() {
                        let ui = &mut uis[i % cols];
                        let meta = self.library_data.info.get(&store::key(w));
                        if theme::work_row(ui, w, meta) {
                            self.edit =
                                meta.cloned().unwrap_or_else(|| metadata::initial(&w.title));
                            self.current = Some(i);
                            self.tab = 1;
                        }
                    }
                });
            }
        }
        if let Some((root, new)) = open {
            self.browse(root, new)
        }
        if let Some(s) = &self.scan {
            ui.collapsing(
                format!("Último análisis   ·   {}", count(s.warnings.len(), "aviso")),
                |ui| {
                    ui.label(&s.directory);
                    for w in &s.warnings {
                        muted(ui, w)
                    }
                },
            );
        }
    }
    fn library(&mut self, ui: &mut Ui) {
        if let Some(id) = self.current {
            let w = &self.library_data.works[id];
            let ids = w.seasons.values().flatten();
            let total = ids.clone().fold(0u64, |sum, &i| {
                sum.saturating_add(self.library_data.files[i].size_bytes)
            });
            let mut target = None;
            if let Some(&i) = ids.clone().next() {
                let folder = &self.library_data.files[i].parent_dir;
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_top(|ui| {
                        if ui.available_width() > 640. {
                            if let Some(texture) = self.posters.texture(ui.ctx(), &self.edit.poster)
                            {
                                ui.add(Image::new((texture, vec2(104., 156.))).corner_radius(12));
                            } else {
                                let (rect, _) =
                                    ui.allocate_exact_size(vec2(104., 156.), Sense::hover());
                                ui.painter().rect_filled(rect, 12., palette().selected);
                                let initials: String = w
                                    .title
                                    .split_whitespace()
                                    .take(2)
                                    .filter_map(|s| s.chars().next())
                                    .collect();
                                ui.painter().text(
                                    rect.center(),
                                    Align2::CENTER_CENTER,
                                    initials.to_uppercase(),
                                    FontId::new(32., theme::heading(ui)),
                                    palette().accent,
                                );
                            }
                        }
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width());
                            ui.heading(store::title(w, Some(&self.edit)));
                            muted(
                                ui,
                                format!(
                                    "{}   ·   {}   ·   {}",
                                    if w.series {
                                        count(w.seasons.len(), "temporada")
                                    } else {
                                        "Película".into()
                                    },
                                    count(ids.clone().count(), "vídeo"),
                                    bytes(total)
                                ),
                            );
                            ui.add(Label::new(RichText::new(folder).monospace()).truncate())
                                .on_hover_text(folder);
                            if self.library_data.has_gap(w) {
                                ui.colored_label(palette().warning, "Hay huecos entre episodios");
                            }
                            ui.horizontal_wrapped(|ui| {
                                if primary(ui, "Abrir en Renombrar") {
                                    target = Some((2, folder.clone()));
                                }
                                if ui.button("Trasladar carpeta").clicked() {
                                    target = Some((5, folder.clone()));
                                }
                            });
                        });
                    });
                });
            }
            if let Some((tab, path)) = target {
                self.path = path;
                self.recursive = false;
                self.tab = tab;
                self.journal.open = false;
                self.scan();
                return;
            }
            self.ficha(ui, id);
            if self.current.is_none() {
                return;
            }
            let w = &self.library_data.works[id];

            for (season, items) in &w.seasons {
                let label = if w.series {
                    format!("Temporada {season}   ·   {}", count(items.len(), "archivo"))
                } else {
                    count(items.len(), "archivo")
                };
                CollapsingHeader::new(label)
                    .id_salt((id, season))
                    .default_open(w.seasons.len() <= 2)
                    .show(ui, |ui| {
                        if w.series{if let Some(&first)=items.first(){if ui.button("Renombrar carpeta de esta temporada").clicked(){ui.ctx().data_mut(|d|d.insert_temp(Id::new("rename_folder"),self.library_data.files[first].parent_dir.clone()));}}}
                        for &i in items {
                            let f = &self.library_data.files[i];
                            ui.horizontal_wrapped(|ui| {
                                if let Some(n) = f.detected.episode {
                                    ui.colored_label(palette().accent, format!("Cap. {n:02}"));
                                }
                                ui.strong(&f.file_name);
                                muted(ui, bytes(f.size_bytes));
                                if ui.button("Reproducir").clicked(){
                                let file=std::path::Path::new(&f.full_path);
                                let video=file.extension().and_then(|x|x.to_str()).is_some_and(|ext|scanner::default_video_extensions().contains(&ext.to_ascii_lowercase()));
                                if video && file.is_absolute() && file.is_file(){
                                self.status=if theme::play(file){"Abriendo vídeo".into()}else{"No se pudo abrir el vídeo. Comprueba el reproductor predeterminado.".into()};
                                }else{self.status="Vídeo no disponible. Comprueba que la unidad esté conectada.".into()}
                                }
                                if ui.button("Copiar ruta").clicked() {
                                    ui.ctx().copy_text(f.full_path.clone())
                                }
                            });
                            muted(ui, &f.parent_dir);
                            ui.separator();
                        }
                    });
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let mut changed = ui
                .add(
                    theme::input(&mut self.search)
                        .desired_width(240.)
                        .hint_text("Título, género, actor, año o IMDb"),
                )
                .changed();
            if !self.search.is_empty() && ui.button("Limpiar").clicked() {
                self.search.clear();
                changed = true;
            }
            for (i, t) in ["Todos", "Películas", "Series", "Salud"].iter().enumerate() {
                changed |= ui.selectable_value(&mut self.filter, i, *t).changed()
            }
            if ui
                .button(if self.list_view { "Galería" } else { "Lista" })
                .clicked()
            {
                self.list_view = !self.list_view;
            }
            if changed {
                self.filter()
            }
        });
        if self.filter == 3 {
            muted(ui,"Títulos sin identificar o con huecos entre episodios. Abre una ficha para revisarla.");
        }
        self.metadata_bar(ui);
        if self.visible.is_empty() {
            card().show(ui, |ui| {
                if self.library_data.works.is_empty() {
                    ui.strong("Tu colección empieza en Mis discos");
                    muted(ui, "Elige una carpeta y pulsa Analizar vídeos.");
                    if primary(ui, "Elegir ubicación") {
                        self.tab = 0
                    }
                } else {
                    ui.strong("Sin coincidencias");
                    if ui.button("Limpiar búsqueda").clicked() {
                        self.search.clear();
                        self.filter = 0;
                        self.filter()
                    }
                }
            });
            return;
        }
        if self.list_view {
            ScrollArea::vertical()
                .id_salt(("list", self.filter, &self.search))
                .show_rows(ui, 56., self.visible.len(), |ui, rows| {
                    for row in rows {
                        let i = self.visible[row];
                        if palette().alternate && row % 2 == 1 {
                            ui.painter().rect_filled(
                                Rect::from_min_size(
                                    ui.cursor().min,
                                    vec2(ui.available_width(), 56.),
                                ),
                                8.,
                                palette().card,
                            );
                        }
                        let w = &self.library_data.works[i];
                        let meta = self.library_data.info.get(&store::key(w));
                        if theme::work_row(ui, w, meta) {
                            self.edit =
                                meta.cloned().unwrap_or_else(|| metadata::initial(&w.title));
                            self.current = Some(i);
                        }
                    }
                });
        } else {
            self.gallery(ui)
        }
    }
    fn pick_batch(&mut self) {
        if self.tab == 2 {
            let test_dir = (self.smoke && std::env::var_os("GESTORMEDIA_PICK_TEST").is_some())
                .then(|| self.path.clone());
            self.start("Eligiendo carpeta", move |_, _| {
                let mut picker = rfd::FileDialog::new().set_title("Elige la carpeta de la serie");
                if let Some(dir) = test_dir {
                    picker = picker.set_directory(dir);
                }
                Ok(Event::ScanFolder(picker.pick_folder()))
            });
            return;
        }
        self.start("Eligiendo carpeta", |_, _| {
            Ok(Event::ScanFolder(rfd::FileDialog::new().pick_folder()))
        })
    }
    fn pick_seasons(&mut self) {
        self.start("Eligiendo temporadas", |_, _| {
            Ok(Event::Seasons(
                rfd::FileDialog::new()
                    .set_title("Selecciona varias temporadas de la misma serie")
                    .pick_folders()
                    .unwrap_or_default(),
            ))
        });
    }
    fn recursive_scan(&self) -> bool {
        self.scan.as_ref().is_some_and(|s| {
            s.files
                .iter()
                .any(|f| std::path::Path::new(&f.parent_dir) != std::path::Path::new(&s.directory))
        })
    }
    fn duplicates(&mut self, ui: &mut Ui) {
        muted(ui,"Compara el contenido de los vídeos de la carpeta analizada. Esta vista es de solo lectura.");
        let root = self.scan.as_ref().unwrap().directory.clone();
        let recursive = self.scanned_subfolders;
        if primary(ui, "Comparar archivos") {
            self.start("Comparando archivos", move |_, stop| {
                duplicates::compare(root, recursive, || !stop.load(Ordering::Relaxed))
                    .map(Event::Duplicates)
            })
        }
        if let Some(report) = &self.dups {
            let bytes_extra = report.groups.iter().fold(0u64, |sum, g| {
                sum.saturating_add(
                    g.bytes
                        .saturating_mul(g.paths.len().saturating_sub(1) as u64),
                )
            });
            ui.horizontal_wrapped(|ui| {
                ui.heading(count(report.groups.len(), "grupo"));
                muted(ui, format!("{} en copias adicionales", bytes(bytes_extra)));
            });
            if report.groups.is_empty() {
                ui.label("No se encontraron copias idénticas.");
            }
            for (i, g) in report.groups.iter().enumerate() {
                card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.strong(format!(
                        "Grupo {}   ·   {} archivos de {}",
                        i + 1,
                        g.paths.len(),
                        bytes(g.bytes)
                    ));
                    let cols = if ui.available_width() > 590. { 2 } else { 1 };
                    for chunk in g.paths.chunks(cols) {
                        ui.columns(cols, |uis| {
                            for (i, path) in chunk.iter().enumerate() {
                                let col = &mut uis[i];
                                col.strong(
                                    std::path::Path::new(path)
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy(),
                                );
                                col.add(
                                    Label::new(
                                        RichText::new(path).monospace().color(palette().dim),
                                    )
                                    .wrap(),
                                );
                                col.label(format!("{} bytes", g.bytes));
                                if col.button("Copiar ruta").clicked() {
                                    col.ctx().copy_text(path.clone());
                                }
                            }
                        });
                    }
                });
            }
            for w in &report.warnings {
                muted(ui, w)
            }
        }
    }
}
impl eframe::App for Desktop {
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.unsaved.is_some() {
            self.persist(self.prefs.clone());
        }
        if !self.smoke && !self.mutating && self.prefs.updates {
            self.updater.finish();
        }
    }
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.apply_appearance(ctx, _frame);
        theme::background(ctx, self.backdrop);
        self.poll(ctx);
        self.license.refresh(ctx, self.smoke);
        self.save_when_idle(ctx);
        if !self.limit_notice.is_empty() {
            let mut close = false;
            let mut license = false;
            let modal = Modal::new(Id::new("limit")).show(ctx, |ui| {
                ui.set_max_width(350.);
                ui.heading(if self.limit_reached {
                    "Límite diario"
                } else {
                    "No se pudo comprobar el cupo"
                });
                ui.label(&self.limit_notice);
                muted(
                    ui,
                    if self.limit_reached {
                        "No se ha cambiado ningún archivo. El cupo es compartido por todo el equipo."
                    } else {
                        "No se ha cambiado ningún archivo."
                    },
                );
                ui.horizontal(|ui| {
                    license = self.tab != 6 && ui.button("Abrir Licencia").clicked();
                    close = primary(ui, "Entendido");
                });
            });
            if license {
                self.tab = 6;
                self.news = false;
            }
            if close || license || modal.should_close() {
                self.limit_notice.clear()
            }
        }
        if let Some(path) = ctx.data_mut(|d| d.remove_temp::<String>(Id::new("rename_folder"))) {
            self.path = path;
            self.tab = 2;
            self.recursive = false;
            self.journal.open = false;
            self.scan();
        }
        let animation_time = if self.prefs.motion && !self.smoke {
            0.12
        } else {
            0.
        };
        if ctx.style().animation_time != animation_time {
            ctx.style_mut(|style| style.animation_time = animation_time);
        }
        if !self.smoke {
            self.updater.tick(
                ctx,
                self.rx.is_some() || self.confirm.is_some() || self.tools.confirm.is_some(),
                self.prefs.motion,
            );
            self.tool_modal(ctx);
        }
        if self.smoke && self.rx.is_none() {
            assert!(self.scan.is_some(), "Análisis de prueba interrumpido");
            if self.smoke_frame == 0 {
                if std::env::var_os("GESTORMEDIA_CLEAN_TEST").is_some() {
                    self.cleanup_sample();
                }
                self.tab = 0;
                self.drives = vec![
                    Drive {
                        unavailable: false,
                        root: "C:\\".into(),
                        id: "test".into(),
                        label: "Sistema".into(),
                        total: 500 << 30,
                        free: 142 << 30,
                        network: false,
                    },
                    Drive {
                        unavailable: false,
                        root: "D:\\".into(),
                        id: "test2".into(),
                        label: "Multimedia".into(),
                        total: 2000 << 30,
                        free: 812 << 30,
                        network: false,
                    },
                ];
                if std::env::var_os("GESTORMEDIA_BROWSER_TEST").is_some() {
                    let folder =
                        browser::read(self.path.clone().into(), &AtomicBool::new(false)).unwrap();
                    self.browser.opened(folder, true);
                } else {
                    self.path.clear();
                }
            }
            if let Some(out) = std::env::var_os("GESTORMEDIA_SCREENSHOTS") {
                use eframe::icon_data::IconDataExt;
                let shot = ctx.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        eframe::egui::Event::Screenshot { image, .. } => Some(image.clone()),
                        _ => None,
                    })
                });
                if let Some(image) = shot {
                    let icon = IconData {
                        width: image.width() as u32,
                        height: image.height() as u32,
                        rgba: image.pixels.iter().flat_map(|c| c.to_array()).collect(),
                    };
                    let path = PathBuf::from(out).join(format!(
                        "native-{}-{}.png",
                        std::process::id(),
                        if self.tab == 1 && self.list_view {
                            8
                        } else {
                            self.tab
                        }
                    ));
                    std::fs::write(path, icon.to_png_bytes().unwrap()).unwrap();
                    if self.tab == 1 && !self.list_view {
                        self.list_view = true;
                    } else {
                        self.tab += 1;
                    }
                }
                if self.smoke_frame % 4 == 2
                    && (self.tab != 2
                        || self.preview.is_some()
                        || self.live.failed
                        || self.scan.as_ref().unwrap().files.is_empty()
                        || (self.scanned_subfolders && self.recursive_scan()))
                {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()))
                }
            } else if self.smoke_frame > 0 {
                self.tab += 1;
            }
            if self.tab == 6 && std::env::var_os("GESTORMEDIA_NEWS_TEST").is_some() {
                self.news = true;
            }
            self.smoke_frame += 1;
            if self.tab >= TABS.len() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
            ctx.request_repaint();
        }
        let busy = self.rx.is_some();
        if self.mutating && ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose)
        }
        if !busy
            && !self.smoke
            && self.batch.divert.is_none()
            && self.confirm.is_none()
            && self.tools.confirm.is_none()
        {
            let drops = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|v| v.path.clone())
                    .collect::<Vec<_>>()
            });
            if let Some(path) = drops.first() {
                if (self.tab == 2 || drops.len() > 1) && drops.iter().all(|d| d.is_dir()) {
                    self.open_seasons(drops);
                } else if drops.len() == 1 && path.is_dir() {
                    self.path = path.display().to_string();
                    if self.tab == 2 {
                        self.recursive = false;
                    } else if !matches!(self.tab, 3 | 5) {
                        self.tab = 0;
                    }
                    self.scan();
                } else if let Some(dir) = path.parent().filter(|d| {
                    drops
                        .iter()
                        .all(|p| p.parent() == Some(*d) && p.extension().is_some())
                }) {
                    self.path = dir.display().to_string();
                    self.tab = 2;
                    self.recursive = false;
                    self.scan_selected(drops);
                } else {
                    self.status = "Arrastra una carpeta o archivos de una misma carpeta.".into();
                }
            }
        }
        let compact = ctx.screen_rect().width() < 1024. || ctx.screen_rect().height() < 610.;
        self.top_bar(ctx, busy);
        TopBottomPanel::bottom("status")
            .frame(
                Frame::new()
                    .fill(palette().deep)
                    .inner_margin(Margin::symmetric(16, 4)),
            )
            .show(ctx, |ui| {
                ui.spacing_mut().interact_size.y = 20.;
                ui.horizontal_wrapped(|ui| {
                    if busy {
                        if self.prefs.motion {
                            ui.spinner();
                        }
                        ui.menu_button("Cola · 1", |ui| {
                            ui.strong(&self.busy);
                            if let Some(start) = self.elapsed {
                                ui.label(format!(
                                    "Tiempo transcurrido   {:.1} s",
                                    start.elapsed().as_secs_f32()
                                ));
                            }
                            if self.mutating {
                                ui.label(if self.busy == tools::TRANSFER {
                                    "Puedes pausarlo. Cada original se conserva hasta comprobar su copia."
                                } else {
                                    "Espera a que se complete la escritura."
                                });
                            }
                        });
                        ui.strong(&self.busy);
                        let (n, t) = self.progress;
                        if t > 0 && n <= t {
                            ui.add(
                                ProgressBar::new(n as f32 / t as f32)
                                    .desired_width(120.)
                                    .show_percentage(),
                            );
                        } else if n > 0 {
                            muted(ui, count(n, "archivo"))
                        }
                        if self.busy == tools::TRANSFER {
                            muted(ui, format!("{n} de {t}"));
                            let paused = self.cancel.load(Ordering::Relaxed);
                            if ui
                                .add_enabled(
                                    !paused,
                                    Button::new(if paused { "Pausando…" } else { "Pausar" }),
                                )
                                .clicked()
                            {
                                self.cancel.store(true, Ordering::Relaxed)
                            }
                        }
                        if !self.mutating
                            && (self.busy.starts_with("Leyendo carpeta")
                                || self.busy.starts_with("Analizando")
                                || self.busy.starts_with("Comparando")
                                || self.busy.starts_with("Buscando archivos")
                                || self.busy.starts_with("Actualizando metadatos"))
                            && ui.button("Cancelar").clicked()
                        {
                            self.cancel.store(true, Ordering::Relaxed)
                        }
                    } else {
                        self.updater.indicator(ui);
                        let (r, _) = ui.allocate_exact_size(vec2(9., 16.), Sense::hover());
                        ui.painter().circle_filled(
                            r.center(),
                            4.,
                            if self.batch.error.is_empty() {
                                palette().ok
                            } else {
                                palette().error
                            },
                        );
                        let w = ui.available_width() - 28.;
                        let wide = w > 340.;
                        ui.allocate_ui_with_layout(
                            vec2(if wide { w - 280. } else { w }, 18.),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    Label::new(
                                        RichText::new(&self.status).size(12.).color(palette().dim),
                                    )
                                    .truncate(),
                                )
                                .on_hover_text(&self.status);
                            },
                        );
                        if wide {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let theme =
                                    appearance::theme_name(&self.prefs.appearance.theme_preset);
                                ui.label(
                                    RichText::new(format!(
                                        "{theme} Desktop · {}% · {}",
                                        (ctx.zoom_factor() * 100.).round(),
                                        if !self.backdrop {
                                            "Sólido"
                                        } else if self.prefs.appearance.backdrop_material == "mica"
                                        {
                                            "Mica"
                                        } else {
                                            "Acrílico"
                                        }
                                    ))
                                    .monospace()
                                    .size(12.)
                                    .color(palette().dim),
                                );
                            });
                        }
                    }
                });
            });
        self.sidebar(ctx, busy);
        if self.tab != 4 || busy || self.tools.confirm.is_some() {
            self.reset_hold();
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(if compact { 12 } else { 24 }),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    if self.tab==2 && !self.journal.open && self.batch.done.is_none(){
                        if compact || ui.available_height()<530.{
                            let mut page=ScrollArea::vertical().id_salt("rename-page");
                            if self.smoke && std::env::var_os("GESTORMEDIA_SEASONS_TEST").is_some(){page=page.vertical_scroll_offset(420.);}
                            if self.batch.scroll_top && self.preview.is_some(){page=page.vertical_scroll_offset(0.);}
                            page.show(ui,|ui|self.rename(ui));
                        }else{self.rename(ui)}
                        return;
                    }
                    ui.horizontal(|ui|{
                   ui.label(RichText::new(if self.tab==2&&self.journal.open{"Historial"}else if self.tab==6&&self.news{"Información"}else if self.tab==6&&ui.available_width()<470.{"Ajustes"}else if self.tab==6&&ui.available_width()>590.{"Apariencia y personalización"}else if self.tab==2{"Renombrar por lotes"}else if self.tab==5{"Traslados entre discos"}else{TABS[self.tab]}).font(FontId::new(if compact{24.}else{28.},theme::heading(ui))));
                    if self.tab==6{ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        if theme::animated_button(ui,if self.news{"Preferencias"}else{"Información"},false).clicked(){self.news = !self.news;}
                        if !self.news && theme::animated_button(ui,"Atajos",true).clicked(){self.shell.jump_keys=true;}
                    });}
                    if self.tab==0 && self.browser.current().is_some() {ui.with_layout(Layout::right_to_left(Align::Center),|ui|{if ui.button("Ver unidades").clicked(){self.browser=Default::default();}});}
                });
                if !compact && self.tab==0 && self.browser.current().is_none(){muted(ui,"Explora una unidad o analiza una carpeta para añadir sus vídeos a la biblioteca.");}
                    if let Some(s) = self.scan.as_ref().filter(|_| matches!(self.tab, 2 | 3 | 5) && !(self.tab==2&&self.journal.open)) {
                        ui.add(Label::new(RichText::new(&s.directory).monospace().color(palette().dim)).truncate())
                            .on_hover_text(&s.directory);
                    }
                    ui.add_space(10.);
                    if self.tab==2 && self.journal.open{self.journal_ui(ui)}else if self.tab==2&&self.scan.is_none(){self.batch_home(ui);}else if matches!(self.tab, 2 | 3) && self.scan.is_none() {
                        card().show(ui, |ui| {
                            ui.set_width(ui.available_width());ui.heading(if self.tab==2{"Renombra una temporada"}else{"Encuentra copias idénticas"});
                            muted(ui,if self.tab==2{"Arrastra una carpeta para revisar los capítulos y sus nombres antes de cambiar nada."}else{"Compara los vídeos por su contenido. Los originales se conservan."});
                            if self.tab==3&&primary(ui,"Elegir carpeta"){self.pick_batch();}
                        });
                    } else if self.tab == 1 && self.current.is_none() {
                        self.library(ui)
                    } else if self.tab == 2 {
                        self.rename(ui)
                    } else {
                        ScrollArea::vertical()
                            .id_salt((self.tab,self.news))
                            .show(ui, |ui| match self.tab {
                                0 => self.disks(ui),
                                1 => self.library(ui),
                                3 => self.duplicates(ui),
                                4 => self.clean_ui(ui),
                                5 => self.transfer_ui(ui),
                                _ => self.settings_ui(ui),
                            });
                    }
                });
            });
        self.error_dialog(ctx);
        if let Some(undo) = self.confirm {
            let response = Modal::new(Id::new("confirm")).show(ctx, |ui| {
                ui.set_max_width(390.);
                ui.heading(if undo {
                    "Deshacer el último lote"
                } else {
                    "Confirmar renombrado"
                });
                if undo {
                    if let Some((_, text)) = &self.undo_info {
                        ui.label(text);
                    };
                } else if let Some((_, p)) = &self.preview {
                    if p.ready_count > 0 {
                        ui.label(if p.ready_count == 1 {
                            "Se cambiará el nombre de 1 archivo en esta carpeta.".to_owned()
                        } else {
                            format!(
                                "Se cambiarán los nombres de {} archivos en esta carpeta.",
                                p.ready_count
                            )
                        });
                    } else {
                        ui.label("Solo se crearán los avisos de capítulos pendientes.");
                    }
                    ui.label(&self.scan.as_ref().unwrap().directory);
                    ui.label(&self.batch.summary);
                    if !self.batch.notes.is_empty() {
                        ui.label(if self.batch.notes.len() == 1 {
                            "Se creará un aviso TXT.".to_owned()
                        } else {
                            format!("Se crearán {} avisos TXT.", self.batch.notes.len())
                        });
                        ScrollArea::vertical().max_height(120.).show(ui, |ui| {
                            for path in &self.batch.notes {
                                ui.monospace(
                                    path.file_name().unwrap_or_default().to_string_lossy(),
                                );
                            }
                        });
                    }
                }
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        self.confirm = None;
                    }
                    if primary(
                        ui,
                        if undo {
                            "Deshacer"
                        } else if self
                            .preview
                            .as_ref()
                            .is_some_and(|(_, p)| p.ready_count == 0)
                        {
                            "Crear TXT"
                        } else {
                            "Renombrar"
                        },
                    ) {
                        self.confirm = None;
                        self.change(undo)
                    }
                });
            });
            if response.should_close() {
                self.confirm = None
            }
        }
        window::resize(ctx);
    }
}
fn main() -> eframe::Result {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--setup-quota")) {
        std::process::exit(if quota::setup(0).is_ok() { 0 } else { 1 });
    }
    let root = std::env::current_exe().unwrap();
    gestormedia_core::shelf::protect(root.parent().unwrap())
        .expect("No se pudo proteger la instalación");
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_transparent(true)
            .with_decorations(false)
            .with_icon(window::icon())
            .with_inner_size(
                if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--smoke"))
                    && std::env::var_os("GESTORMEDIA_COMPACT_TEST").is_some()
                {
                    [560., 530.]
                } else if std::env::args().nth(1).as_deref() == Some("--smoke")
                    && std::env::var_os("GESTORMEDIA_MEDIUM_TEST").is_some()
                {
                    [960., 540.]
                } else if std::env::args_os().nth(1).as_deref()
                    == Some(std::ffi::OsStr::new("--smoke"))
                    && std::env::var_os("GESTORMEDIA_SCALE_TEST").is_some()
                {
                    [1440., 920.]
                } else {
                    [1280., 800.]
                },
            )
            .with_min_inner_size([550., 510.]),
        ..Default::default()
    };
    eframe::run_native(
        concat!("GestorMedia ", env!("CARGO_PKG_VERSION")),
        opts,
        Box::new(|cc| {
            appearance::fonts(&cc.egui_ctx);
            let mut app = Desktop {
                first: 1,
                pattern: "{nombre} S{temp:02}E{cap:02}.{ext}".into(),
                season: 1,
                ..Default::default()
            };
            if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--smoke")) {
                app.smoke = true;
                if let Some(scale) = std::env::var("GESTORMEDIA_SCALE_TEST")
                    .ok()
                    .and_then(|v| v.parse::<u16>().ok())
                {
                    app.prefs.appearance.ui_scale_percent = scale.clamp(75, 175);
                }
                if std::env::var_os("GESTORMEDIA_RED_TEST").is_some() {
                    app.prefs.appearance.accent_color = "#ff3333".into();
                }
                if std::env::var_os("GESTORMEDIA_PAPER_TEST").is_some() {
                    app.prefs.appearance.theme_preset = "paper".into();
                }
                app.path = std::env::args_os()
                    .nth(2)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                if std::env::var_os("GESTORMEDIA_SEASONS_TEST").is_some() {
                    app.tab = 2;
                }
                if std::env::var_os("GESTORMEDIA_PICK_TEST").is_some() {
                    app.tab = 2;
                    app.pick_batch()
                } else {
                    app.scan()
                }
            } else {
                app.init();
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod batch_tests;
