#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod appearance;
mod art;
mod batch;
mod browser;
mod journal;
mod metadata;
mod model;
mod shell;
use appearance::palette;
mod settings;
mod store;
mod theme;
mod tools;
mod updates;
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
    ui.add(
        Button::new(RichText::new(s).color(palette().on))
            .wrap_mode(TextWrapMode::Extend)
            .fill(palette().accent),
    )
    .clicked()
}
fn bytes(n: u64) -> String {
    if n >= 1 << 30 {
        format!("{:.1} GB", n as f64 / 1073741824.)
    } else {
        format!("{:.1} MB", n as f64 / 1048576.)
    }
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
    Progress(usize, usize),
    Scan(ScanResult, store::Update, bool, Vec<bool>),
    Init(
        Vec<Drive>,
        store::Collection,
        store::Settings,
        Option<String>,
    ),
    Lookup(store::Meta),
    Imported(usize, usize, store::Collection),
    Tool(tools::Output),
    Preview(Box<RenamePreviewRequest>, RenamePreviewResult, usize),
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
    builder: bool,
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
    edit: store::Meta,
    config: settings::Config,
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
            let notice = store::import_previous(&mut db, &data())
                .map_err(|e| format!("No se pudo importar el catálogo anterior. {e}"))
                .err();
            Ok(Event::Init(
                inventory::drives(),
                store::load(&db).map_err(|e| e.to_string())?,
                store::preferences(&db).map_err(|e| e.to_string())?,
                notice,
            ))
        })
    }
    fn drives(&mut self) {
        self.start("Leyendo unidades", |_, _| {
            Ok(Event::Drives(inventory::drives()))
        })
    }
    fn scan(&mut self) {
        self.scan_selected(Vec::new());
    }
    fn scan_selected(&mut self, only: Vec<PathBuf>) {
        let opts = ScanOptions {
            directory: self.path.trim().trim_matches('"').to_string(),
            recursive: self.recursive,
            extensions: scanner::default_video_extensions(),
        };
        if opts.directory.is_empty() {
            return;
        }
        if self.tab == 2 {
            self.scan = None;
            self.preview = None;
            self.batch.reset(0);
        }
        let smoke = self.smoke;
        self.start("Analizando vídeos", move |tx, stop| {
            let active = || !stop.load(Ordering::Relaxed);
            let s = scanner::scan_progress(&opts, &active, &|_, n, total| {
                let _ = tx.send(Event::Progress(n, total));
            })
            .map_err(|e| e.to_string())?;

            if !active() {
                return Err("Análisis cancelado".into());
            }
            let library = if smoke {
                store::Update::Delta(Default::default(), s.files.clone())
            } else {
                store::index(
                    &mut store::db(&data()).map_err(|e| e.to_string())?,
                    &s,
                    opts.recursive,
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
            Ok(Event::Scan(s, library, opts.recursive, select))
        });
    }
    fn filter(&mut self) {
        let q = self.search.trim().to_lowercase();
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
            self.rx = None;
            self.mutating = false;
            let ms = self.elapsed.take().unwrap().elapsed().as_millis();
            match event {
                Event::Progress(..) => unreachable!("progress is handled above"),
                Event::Browse(f, new) => {
                    self.path = f.root.display().to_string();
                    self.status = format!("{} elementos   ·   {ms} ms", f.rows.len());
                    self.browser.opened(f, new)
                }
                Event::Drives(v) => {
                    self.drives = v;
                    self.status = "Elige una unidad o arrastra una carpeta a la ventana".into()
                }
                Event::Folder(Some(p)) => self.browse(p, true),
                Event::ScanFolder(Some(path)) => {
                    self.path = path.display().to_string();
                    self.scan()
                }
                Event::Folder(None) | Event::ScanFolder(None) => {}
                Event::Init(drives, library, prefs, notice) => {
                    self.drives = drives;
                    self.list_view = prefs.prefer_list;
                    self.prefs = prefs;
                    self.library_data = library;
                    self.filter();
                    self.status = format!("{} títulos guardados en el equipo", self.visible.len());
                    if let Some(message) = notice {
                        self.status = message;
                    }
                    if self.prefs.updates {
                        self.updater.check()
                    }
                }
                Event::Lookup(info) => {
                    self.edit = info;
                    self.status = "Revisa el resultado y pulsa Guardar ficha".into()
                }
                Event::Imported(ok, pending, library) => {
                    self.library_data = library;
                    self.filter();
                    self.status = format!("Fichas actualizadas  {ok}     Pendientes  {pending}")
                }
                Event::Tool(output) => self.tool_result(output),
                Event::Scan(s, library, recursive, select) => {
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
                Event::Preview(req, p, unmatched) => {
                    self.batch.unmatched = unmatched;
                    self.batch.error.clear();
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

                Event::Changed(n, msg, library) => {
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
                    }
                    self.status = msg;
                    self.preview = None
                }
            }
        }
    }
    fn change(&mut self, undo: bool) {
        self.batch.changing = Some(undo);
        self.batch.error.clear();
        let prepared = self.preview.take();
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
                    let result = db
                        .apply_checked(&req, Some(&preview))
                        .map_err(|e| e.to_string())?;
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
                Ok(Self::after_move(n, &paths))
            },
        )
    }
    fn after_move(n: usize, paths: &[(String, String)]) -> Event {
        let result = store::db(&data()).and_then(|mut db| store::moved(&mut db, paths));
        match result{Ok(library)=>Event::Changed(n,format!("{n} archivos actualizados"),Some(library)),Err(e)=>Event::Changed(n,format!("{n} archivos actualizados. Repite el análisis para refrescar la biblioteca. {e}"),None)}
    }
    fn disks(&mut self, ui: &mut Ui) {
        let mut open = None;
        let browsing = self.browser.current().is_some();
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.path)
                        .font(TextStyle::Monospace)
                        .margin(Margin::symmetric(10, 7))
                        .desired_width((ui.available_width() - 108.).max(100.))
                        .hint_text("Pega una ruta o arrastra una carpeta"),
                );
                if ui
                    .button("Explorar…")
                    .on_hover_text("Elegir una carpeta para ver su contenido")
                    .clicked()
                {
                    self.start("Eligiendo carpeta", |_, _| {
                        Ok(Event::Folder(rfd::FileDialog::new().pick_folder()))
                    })
                }
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.recursive, "Incluir subcarpetas");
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
                    format!(
                        "{} disponibles",
                        self.drives.iter().filter(|d| !d.unavailable).count()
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
                format!("Último análisis   ·   {} avisos", s.warnings.len()),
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
                            ui.heading(&self.edit.title);
                            muted(
                                ui,
                                format!(
                                    "{}   ·   {} vídeos   ·   {}",
                                    if w.series {
                                        format!("{} temporadas", w.seasons.len())
                                    } else {
                                        "Película".into()
                                    },
                                    ids.clone().count(),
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
                    format!("Temporada {season}   ·   {} archivos", items.len())
                } else {
                    format!("{} archivos", items.len())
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
                    TextEdit::singleline(&mut self.search)
                        .margin(Margin::symmetric(9, 6))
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
            self.recursive = false;
        }
        self.start("Eligiendo carpeta", |_, _| {
            Ok(Event::ScanFolder(rfd::FileDialog::new().pick_folder()))
        })
    }
    fn rename(&mut self, ui: &mut Ui) {
        if self.recursive_scan() {
            muted(
                ui,
                "Para renombrar, analiza una sola carpeta sin incluir subcarpetas.",
            );
            if ui.button("Analizar solo esta carpeta").clicked() {
                self.recursive = false;
                self.scan()
            }
            return;
        }
        if !self.batch.error.is_empty() {
            ui.colored_label(palette().error, &self.batch.error);
        }
        self.profiles(ui);
        if self.scan.is_none() {
            return;
        }
        let scan = self.scan.as_ref().unwrap();
        let mut changed = false;
        let mut build = false;
        if self.preview.is_none() {
            let invalid = self
                .corrections
                .iter()
                .zip(&self.selected)
                .any(|(v, on)| *on && !v.is_empty() && v.parse::<u32>().is_err());
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label("Serie");
                    changed |= ui.text_edit_singleline(&mut self.title).changed();
                    ui.label(if model::multiple_seasons(scan) {
                        "Temporada si falta"
                    } else {
                        "Temporada"
                    });
                    changed |= ui
                        .add(DragValue::new(&mut self.season).range(0..=999))
                        .changed();
                    changed |= ui.checkbox(&mut self.seq, "Secuencial").changed();
                    if self.seq {
                        ui.label("Desde");
                        changed |= ui
                            .add(DragValue::new(&mut self.first).range(1..=99999))
                            .changed();
                    }
                });
                if self.builder {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Plantilla");
                        changed |= ui
                            .add(
                                TextEdit::singleline(&mut self.pattern)
                                    .font(TextStyle::Monospace)
                                    .desired_width(315.),
                            )
                            .changed();
                        if ui.button("Vaciar").clicked() {
                            self.pattern.clear();
                            changed = true;
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        for (label, token) in [
                            ("Nombre", "{nombre}"),
                            ("Temp", "{temp:02}"),
                            ("Cap", "{cap:02}"),
                            ("Cap 000", "{cap:03}"),
                            ("Ext", "{ext}"),
                            ("Espacio", " "),
                            ("Guion", " - "),
                            ("Punto", "."),
                        ] {
                            if ui
                                .add(Button::new(label).corner_radius(16))
                                .on_hover_text(token)
                                .clicked()
                            {
                                self.pattern.push_str(token);
                                changed = true;
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Prefijo");
                        changed |= ui
                            .add(TextEdit::singleline(&mut self.prefix).desired_width(142.))
                            .changed();
                        ui.label("Sufijo");
                        changed |= ui
                            .add(TextEdit::singleline(&mut self.suffix).desired_width(142.))
                            .changed();
                    });
                } else {
                    ui.horizontal(|ui| {
                        muted(ui, "Ejemplo");
                        use gestormedia_core::template::{
                            render_template, TemplateContext, TextCaseMode,
                        };
                        let ext = scan.files.first().map_or("mp4", |f| f.extension.as_str());
                        let example = render_template(
                            &self.pattern,
                            &TemplateContext {
                                name: &self.title,
                                season: self.season,
                                episode: if self.seq { self.first } else { 1 },
                                index: 1,
                                extension: ext,
                                original_stem: "Original",
                                case_mode: &TextCaseMode::Original,
                                find_text: "",
                                replace_text: "",
                            },
                        );
                        let tail = format!(".{ext}");
                        let label = if example.is_empty() {
                            "Elige un patrón".to_string()
                        } else {
                            format!(
                                "{}{}{}{}",
                                self.prefix,
                                example.strip_suffix(&tail).unwrap_or(&example),
                                self.suffix,
                                tail
                            )
                        };
                        if ui
                            .add(
                                Label::new(RichText::new(label).color(palette().accent))
                                    .truncate()
                                    .sense(Sense::click()),
                            )
                            .on_hover_text("Editar patrón")
                            .clicked()
                        {
                            self.builder = true;
                        }
                    });
                }
                ui.horizontal_wrapped(|ui| {
                    changed|=ui.checkbox(&mut self.batch.nfo,"NFO").on_hover_text("Incluir las fichas con el mismo nombre que el vídeo").changed();changed |= ui
                        .checkbox(&mut self.subtitles, "Subtítulos")
                        .changed();
                    if ui.button("Todos").clicked() {
                        self.selected.fill(true);
                        changed = true
                    }
                    if ui.button("Ninguno").clicked() {
                        self.selected.fill(false);
                        changed = true
                    }
                    ui.menu_button("Selección",|ui|{
                         ui.horizontal(|ui|{ui.label("Primeros");ui.add(DragValue::new(&mut self.batch.limit).range(1..=self.selected.len().max(1)));
                         if ui.button("Seleccionar").clicked(){for (i,v) in self.selected.iter_mut().enumerate(){*v=i<self.batch.limit;}ui.close_menu();}});
                         if ui.button("Invertir selección").clicked(){for v in &mut self.selected{*v=!*v;}ui.close_menu();}
                         if ui.button("Restablecer correcciones").clicked(){self.corrections.fill(String::new());self.batch.names.fill(String::new());ui.close_menu();}
                    });
                    build=ui.add_enabled(!self.title.trim().is_empty()&&!self.pattern.trim().is_empty()&&!invalid&&self.selected.contains(&true),Button::new(RichText::new("Vista previa").color(palette().on)).fill(palette().accent)).clicked();
                });
                if self.batch.nfo{
                   ui.checkbox(&mut self.batch.recover,"Recuperar NFO por temporada y capítulo").on_hover_text("Para vídeos que ya renombraste. Comprueba las asociaciones en la vista previa.");
                }
                if invalid {
                    ui.colored_label(
                        palette().error,
                        "Escribe un número de capítulo o deja la casilla vacía.",
                    );
                } else if self.subtitles {
                    muted(ui, "Se incluirán los subtítulos con el mismo nombre base.");
                }
                if self.prefs.show_gaps && !self.gaps.is_empty() {
                    ui.add(
                        Label::new(
                            RichText::new(format!("Huecos en el origen   ·   {}", self.gaps))
                                .color(palette().warning),
                        )
                        .truncate(),
                    )
                    .on_hover_text(&self.gaps);
                }
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Vista previa");
                muted(
                    ui,
                    format!(
                        "{}   ·   {}",
                        self.title,
                        if model::multiple_seasons(scan) {
                            "Se conservan las temporadas detectadas".to_string()
                        } else {
                            format!("Temporada {}", self.season)
                        }
                    ),
                );
            });
        }
        if changed {
            self.preview = None
        }
        let mut apply = false;
        let mut pick_again = false;
        if let Some((_, p)) = &self.preview {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(palette().ok, format!("{} listos", p.ready_count));
                muted(ui, &self.batch.summary);
                ui.colored_label(
                    if p.conflict_count > 0 {
                        palette().error
                    } else {
                        palette().dim
                    },
                    if p.conflict_count == 1 {
                        "1 conflicto".into()
                    } else {
                        format!("{} conflictos", p.conflict_count)
                    },
                );
                if p.ready_count == 0 && p.conflict_count == 0 {
                    muted(ui, "No hay nombres que cambiar");
                }
            });
            ui.horizontal_wrapped(|ui| {
                if self.batch.unmatched>0 {ui.label(format!("{} NFO sin asociar",self.batch.unmatched)).on_hover_text("Se conservarán sin cambios. Si ya renombraste los vídeos, edita las reglas y activa Recuperar NFO.");}
                if p.conflict_count > 0 {
                    if ui
                        .selectable_label(self.batch.only_conflicts, "Solo conflictos")
                        .clicked()
                    {
                        self.batch.only_conflicts = !self.batch.only_conflicts;
                    }
                }
                if ui
                    .button(if p.conflict_count > 0 {
                        "Revisar y corregir"
                    } else {
                        "Editar reglas y selección"
                    })
                    .clicked()
                {
                    changed = true
                }
                if p.conflict_count == 0 && p.can_apply {
                    apply = primary(ui, &format!("Aplicar a {} archivos", p.ready_count));
                } else if p.conflict_count == 0 && ui.button("Otra carpeta").clicked() {
                    pick_again = true;
                }
            });
        }
        if self.preview.is_none() {
            ui.horizontal(|ui| {
                muted(
                    ui,
                    format!(
                        "{} de {} vídeos",
                        self.selected.iter().filter(|v| **v).count(),
                        self.selected.len()
                    ),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    muted(ui, "Capítulo · editable");
                });
            });
        }
        let preview_width = ((ui.available_width() - 100.) / 2.).max(60.);
        if let Some((_, preview)) = &self.preview {
            if preview.conflict_count > 0 {
                if let Some(reason) = preview.items.iter().find_map(|item| {
                    item.message.as_ref().filter(|_| {
                        !matches!(
                            item.status,
                            renamer::PreviewStatus::Disabled | renamer::PreviewStatus::Unchanged
                        )
                    })
                }) {
                    ui.colored_label(palette().error,if reason.contains("mismo nombre"){"Dos archivos tendrían el mismo nombre. Edita la selección o cambia la numeración."}else{reason});
                }
            }
            ui.horizontal(|ui| {
                for heading in ["Nombre actual", "Nombre nuevo"] {
                    ui.allocate_ui_with_layout(
                        vec2(preview_width, 22.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(preview_width);
                            ui.label(RichText::new(heading).color(palette().dim));
                        },
                    );
                }
                ui.label(RichText::new("Estado").color(palette().dim));
            });
        }
        ScrollArea::vertical()
            .id_salt(("names", self.preview.is_some()))
            .show_rows(
                ui,
                34.,
                self.preview
                    .as_ref()
                    .map_or(scan.files.len(), |(_, p)| if self.batch.only_conflicts{self.batch.conflicts.len()}else{p.items.len()}),
                |ui, rows| {
                    for row in rows {
                        let i=if self.preview.is_some()&&self.batch.only_conflicts{self.batch.conflicts[row]}else{row};
                        if palette().alternate&&row%2==1{ui.painter().rect_filled(Rect::from_min_size(ui.cursor().min,vec2(ui.available_width(),34.)),6.,palette().card.gamma_multiply(palette().opacity));}
                        ui.push_id(i,|ui|ui.horizontal(|ui| {
                            let (name, path, width) = if let Some((_, p)) = &self.preview {
                                let item = &p.items[i];
                                (&item.source_name, &item.source_path, preview_width)
                            } else {
                                changed |= ui.checkbox(&mut self.selected[i], "").changed();
                                let f = &scan.files[i];
                                (
                                    &f.file_name,
                                    &f.full_path,
                                    (ui.available_width() - 180.).max(50.),
                                )
                            };
                            ui.allocate_ui_with_layout(
                                vec2(width, 32.),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.set_width(width);
                                    ui.add(Label::new(name).truncate()).on_hover_text(path);
                                },
                            );
                            if self.preview.is_none() {
                                let hint = if self.seq {
                                    "Auto".to_owned()
                                } else {
                                    scan.files[i]
                                        .detected
                                        .episode
                                        .map_or("Auto".into(), |e| e.to_string())
                                };
                                changed |= ui
                                    .add(
                                        TextEdit::singleline(&mut self.corrections[i])
                                            .desired_width(72.)
                                            .char_limit(5)
                                            .hint_text(hint),
                                    )
                                    .on_hover_text(
                                        "Corrige el capítulo. Vacío usa la regla del lote.",
                                    ).changed();
                                ui.menu_button(if self.batch.names[i].is_empty(){"Editar"}else{"Manual"},|ui|{
                                    ui.set_max_width(310.);
                                    ui.label("Nombre base de este archivo");
                                    ui.add(TextEdit::singleline(&mut self.batch.names[i]).hint_text("Usar el del lote"));
                                    ui.label("Elige el número de capítulo");
                                    ui.horizontal_wrapped(|ui|{
                                        for (pos,n) in batch::numbers(&scan.files[i].stem).iter().enumerate(){
                                            if ui.button(n.as_str()).clicked(){self.corrections[i]=n.clone();ui.close_menu();}
                                            if ui.small_button("En todos").on_hover_text("Usar esta posición numérica en los vídeos seleccionados").clicked(){
                                                for (k,file) in scan.files.iter().enumerate(){
                                                    if self.selected[k]{if let Some(v)=batch::numbers(&file.stem).get(pos){self.corrections[k]=v.clone();}}
                                                }ui.close_menu();
                                            }
                                        }
                                    });
                                    if ui.button("Restablecer archivo").clicked(){self.batch.names[i].clear();self.corrections[i].clear();ui.close_menu();}
                                });
                            }
                            if let Some((_, p)) = &self.preview {
                                let item = &p.items[i];

                                let color = match item.status {
                                    renamer::PreviewStatus::Ready => palette().ok,
                                    renamer::PreviewStatus::Unchanged
                                    | renamer::PreviewStatus::Disabled => palette().dim,
                                    _ => palette().error,
                                };
                                ui.allocate_ui_with_layout(
                                    vec2(width, 32.),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.set_width(width);
                                        ui.add(
                                            Label::new(
                                                RichText::new(&item.target_name).color(color),
                                            )
                                            .truncate(),
                                        )
                                        .on_hover_text(
                                            format!(
                                                "{}\n{}",
                                                match item.status {
                                                    renamer::PreviewStatus::Ready =>
                                                        "Listo para renombrar",
                                                    renamer::PreviewStatus::Unchanged =>
                                                        "Sin cambios",
                                                    renamer::PreviewStatus::Disabled =>
                                                        "No seleccionado",
                                                    _ => "Conflicto",
                                                },
                                                item.message.as_ref().unwrap_or(&item.target_path)
                                            ),
                                        );
                                    },
                                );
                                ui.add(
                                    Label::new(
                                        RichText::new(match item.status {
                                            renamer::PreviewStatus::Ready => "Listo",
                                            renamer::PreviewStatus::Unchanged => "Sin cambios",
                                            renamer::PreviewStatus::Disabled => "Omitido",
                                            _ => "Conflicto",
                                        })
                                        .size(12.)
                                        .color(color),
                                    )
                                    .truncate(),
                                );
                            }
                        }));
                    }
                },
            );
        if changed {
            self.preview = None
        }
        if build {
            let mut req = model::request(
                scan,
                self.title.clone(),
                self.pattern.clone(),
                self.season,
                self.seq,
                &self.selected,
            );
            req.prefix = self.prefix.clone();
            req.suffix = self.suffix.clone();
            req.start_number = if self.seq { self.first.max(1) } else { 1 };
            for (item, value) in req.items.iter_mut().zip(&self.corrections) {
                item.episode_override = value.parse().ok();
            }
            let dir = scan.directory.clone();
            for (item, name) in req.items.iter_mut().zip(&self.batch.names) {
                if !name.trim().is_empty() {
                    item.name_override = Some(name.trim().to_owned());
                }
            }
            self.batch.only_conflicts = false;
            let nfo = self.batch.nfo;
            let recover = self.batch.recover;
            let link = self.subtitles;
            self.start("Preparando vista previa", move |_, _| {
                let unmatched = model::companions(&mut req, dir, nfo, link, recover)?;
                let preview = renamer::build_preview(&req);
                Ok(Event::Preview(Box::new(req), preview, unmatched))
            })
        } else if pick_again {
            self.pick_batch();
        } else if apply && !changed {
            self.confirm = Some(false)
        }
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
                ui.heading(format!("{} grupos", report.groups.len()));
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
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.apply_appearance(ctx, _frame);
        theme::background(ctx, self.backdrop);
        self.poll(ctx);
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
                if self.smoke_frame % 4 == 2 {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()))
                }
            } else if self.smoke_frame > 0 {
                self.tab += 1;
            }
            if self.tab == 6 && std::env::var_os("GESTORMEDIA_NEWS_TEST").is_some() {
                self.news = true;
            }
            if self.tab == 2
                && self.preview.is_none()
                && std::env::var_os("GESTORMEDIA_RULES_TEST").is_none()
            {
                let req = model::request(
                    self.scan.as_ref().unwrap(),
                    self.title.clone(),
                    self.pattern.clone(),
                    self.season,
                    self.seq,
                    &self.selected,
                );
                let p = renamer::build_preview(&req);
                self.batch.preview(&p);
                self.preview = Some((Box::new(req), p));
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
        if !busy && !self.smoke && self.confirm.is_none() && self.tools.confirm.is_none() {
            let drops = ctx.input(|i| {
                i.raw
                    .dropped_files
                    .iter()
                    .filter_map(|v| v.path.clone())
                    .collect::<Vec<_>>()
            });
            if let Some(path) = drops.first() {
                if drops.len() == 1 && path.is_dir() {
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
                                ui.label("Espera a que se complete la escritura.");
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
                            muted(ui, format!("{n} archivos"))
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
                        ui.add(
                            Label::new(RichText::new(&self.status).monospace().size(12.))
                                .truncate(),
                        )
                        .on_hover_text(&self.status);
                    }
                });
            });
        self.sidebar(ctx, busy);
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(if compact { 12 } else { 24 }),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal(|ui|{
                   ui.label(RichText::new(if self.tab==2&&self.journal.open{"Historial"}else if self.tab==6&&self.news{"Novedades"}else if self.tab==2{"Renombrar por lotes"}else if self.tab==5{"Traslados entre discos"}else{TABS[self.tab]}).font(FontId::new(if compact{24.}else{28.},theme::heading(ui))));
                   if self.tab==2 {
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                            if ui.button(if self.journal.open{"Volver"}else{"Historial"}).clicked(){
                                if self.journal.open{self.journal.open=false;}else{self.journal.load(false,0);}
                            }
                            if !self.journal.open&&self.scan.is_some()&&ui.button("Elegir carpeta").clicked(){self.pick_batch();}
                        });
                    }
                    if self.tab==6{ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        if ui.button(if self.news{"Preferencias"}else{"Novedades"}).clicked(){self.news=!self.news;}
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
                        if compact || self.builder {ScrollArea::vertical().id_salt("compact-rename").show(ui,|ui|self.rename(ui));}else{self.rename(ui)}
                    } else {
                        ScrollArea::vertical()
                            .id_salt(self.tab)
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
                    ui.label(format!(
                        "Se cambiarán {} nombres de archivo en esta carpeta.",
                        p.ready_count
                    ));
                    ui.label(&self.scan.as_ref().unwrap().directory);
                    ui.label(&self.batch.summary);
                }
                ui.horizontal(|ui| {
                    if ui.button("Cancelar").clicked() {
                        self.confirm = None;
                    }
                    if primary(ui, if undo { "Deshacer" } else { "Renombrar" }) {
                        self.confirm = None;
                        self.change(undo)
                    }
                });
            });
            if response.should_close() {
                self.confirm = None
            }
        }
    }
}
fn main() -> eframe::Result {
    let root = std::env::current_exe().unwrap();
    gestormedia_core::shelf::protect(root.parent().unwrap())
        .expect("No se pudo proteger la instalación");
    let opts = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_transparent(true)
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!(
                    "../../../src-tauri/icons/128x128.png"
                ))
                .unwrap(),
            )
            .with_inner_size(
                if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--smoke"))
                    && std::env::var_os("GESTORMEDIA_COMPACT_TEST").is_some()
                {
                    [560., 530.]
                } else if std::env::args().nth(1).as_deref() == Some("--smoke")
                    && std::env::var_os("GESTORMEDIA_MEDIUM_TEST").is_some()
                {
                    [960., 540.]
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
                app.path = std::env::args_os()
                    .nth(2)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                app.scan()
            } else {
                app.init();
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod batch_tests;
