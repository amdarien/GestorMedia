#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod browser;
mod model;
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

const BG: Color32 = Color32::from_rgb(15, 18, 25);
const CARD: Color32 = Color32::from_rgb(24, 29, 40);
const LINE: Color32 = Color32::from_rgb(47, 54, 70);
const DIM: Color32 = Color32::from_rgb(160, 174, 196);
const ACCENT: Color32 = Color32::from_rgb(154, 155, 255);
const OK: Color32 = Color32::from_rgb(96, 219, 180);
const TABS: [&str; 4] = ["Mis discos", "Biblioteca", "Renombrar", "Duplicados"];
fn card() -> Frame {
    Frame::new()
        .fill(CARD)
        .corner_radius(10)
        .stroke(Stroke::new(1_f32, LINE))
        .inner_margin(16)
}
fn muted(ui: &mut Ui, s: impl Into<String>) {
    ui.label(RichText::new(s).color(DIM).size(13.));
}
fn primary(ui: &mut Ui, s: &str) -> bool {
    ui.add(
        Button::new(RichText::new(s).strong().color(Color32::WHITE))
            .fill(Color32::from_rgb(92, 86, 201)),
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
    Progress(usize, usize),
    Scan(ScanResult, Vec<model::Work>, bool),
    Preview(Box<RenamePreviewRequest>, RenamePreviewResult),
    Duplicates(duplicates::Report),
    Changed(String),
    Undo(String, String),
    Error(String),
}
type SendMsg = mpsc::Sender<Event>;
#[derive(Default)]
struct Desktop {
    tab: usize,
    drives: Vec<Drive>,
    browser: browser::Browser,
    path: String,
    recursive: bool,
    scan: Option<ScanResult>,
    works: Vec<model::Work>,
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
    fn drives(&mut self) {
        self.start("Leyendo unidades", |_, _| {
            Ok(Event::Drives(inventory::drives()))
        })
    }
    fn scan(&mut self) {
        let opts = ScanOptions {
            directory: self.path.trim().trim_matches('"').to_string(),
            recursive: self.recursive,
            extensions: scanner::default_video_extensions(),
        };
        if opts.directory.is_empty() {
            return;
        }
        self.start("Analizando vídeos", move |tx, stop| {
            let active = || !stop.load(Ordering::Relaxed);
            let s = scanner::scan_progress(&opts, &active, &|_, n, total| {
                let _ = tx.send(Event::Progress(n, total));
            })
            .map_err(|e| e.to_string())?;
            let works = model::group(&s.files);
            if !active() {
                return Err("Análisis cancelado".into());
            }
            Ok(Event::Scan(s, works, opts.recursive))
        });
    }
    fn filter(&mut self) {
        let q = self.search.trim().to_lowercase();
        self.visible = self
            .works
            .iter()
            .enumerate()
            .filter(|(_, w)| {
                (self.filter == 0 || self.filter == if w.series { 2 } else { 1 })
                    && w.title.to_lowercase().contains(&q)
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
                Event::Folder(None) => {}
                Event::Scan(s, works, recursive) => {
                    self.scanned_subfolders = recursive;
                    self.status = format!(
                        "Vídeos  {}     ·     Títulos  {}     ·     Avisos  {}     ·     {ms} ms",
                        s.files.len(),
                        works.len(),
                        s.warnings.len()
                    );
                    self.title = model::suggested(&s);
                    self.season = s.suggested_season;
                    self.path = s.directory.clone();
                    self.selected = vec![true; s.files.len()];
                    self.scan = Some(s);
                    self.works = works;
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
                Event::Preview(req, p) => {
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
                Event::Undo(id, text) => {
                    self.undo_info = Some((id, text));
                    self.confirm = Some(true)
                }
                Event::Changed(msg) => {
                    self.status = msg;
                    self.browser = browser::Browser::default();
                    self.scan = None;
                    self.preview = None;
                    self.works.clear();
                    self.current = None;
                    self.visible.clear();
                    self.dups = None;
                    self.tab = 0
                }
                Event::Error(msg) => {
                    self.status = msg;
                    self.preview = None
                }
            }
        }
    }
    fn change(&mut self, undo: bool) {
        let prepared = self.preview.take();
        let expected = self.undo_info.take();
        self.mutating = true;
        self.start("Actualizando archivos", move |_, _| {
            let mut db = Store::for_command(&data()).map_err(|e| e.to_string())?;
            let n = if undo {
                let (_, page) = db.page(0, 1).map_err(|e| e.to_string())?;
                let last = page.first().ok_or("Sin lotes para deshacer")?;
                if expected.as_ref().map(|v| &v.0) != Some(&last.batch_id) {
                    return Err("El último lote ha cambiado. Compruébalo de nuevo.".into());
                }
                db.undo(&last.batch_id).map_err(|e| e.to_string())?
            } else {
                let (req, preview) = prepared.ok_or("Revisa la vista previa")?;
                let actual = renamer::build_preview(&req);
                if !actual.can_apply
                    || actual
                        .items
                        .iter()
                        .map(|f| (&f.target_path, &f.status))
                        .ne(preview.items.iter().map(|f| (&f.target_path, &f.status)))
                {
                    return Err("La carpeta cambió. Repite la vista previa.".into());
                }
                db.apply(&req).map_err(|e| e.to_string())?.renamed_count
            };
            Ok(Event::Changed(format!(
                "{n} archivos actualizados. Vuelve a analizar la carpeta."
            )))
        })
    }
    fn disks(&mut self, ui: &mut Ui) {
        let mut open = None;
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.strong("Carpeta de origen");
            ui.horizontal(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.path)
                        .desired_width((ui.available_width() - 100.).max(140.))
                        .hint_text("Ruta de una carpeta o unidad"),
                );
                if ui.button("Elegir…").clicked() {
                    self.start("Eligiendo carpeta", |_, _| {
                        Ok(Event::Folder(rfd::FileDialog::new().pick_folder()))
                    })
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.recursive, "Incluir subcarpetas");
                ui.add_enabled_ui(!self.path.trim().is_empty(), |ui| {
                    if ui.button("Explorar").clicked() {
                        open = Some((PathBuf::from(self.path.trim().trim_matches('"')), true))
                    }
                    if primary(ui, "Analizar vídeos") {
                        self.scan()
                    }
                });
            });
        });
        if self.browser.current().is_some() {
            if let Some((root, new)) = self.browser.show(ui) {
                open = Some((root, new))
            }
            if self.browser.current().is_none() {
                self.path.clear()
            }
        }
        ui.add_space(12.);
        ui.horizontal_wrapped(|ui| {
            ui.heading("Unidades");
            if ui.button("Actualizar").clicked() {
                self.drives()
            }
        });
        for d in &self.drives {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&d.root).strong().color(ACCENT));
                    ui.strong(&d.label);
                    if d.unavailable {
                        muted(ui, "Sin conexión")
                    } else {
                        muted(
                            ui,
                            format!("{} libres de {}", bytes(d.free), bytes(d.total)),
                        );
                        if ui.button("Explorar").clicked() {
                            open = Some((PathBuf::from(&d.root), true));
                        }
                    }
                });
                if d.total > 0 {
                    ui.add(
                        ProgressBar::new(1. - d.free as f32 / d.total as f32)
                            .fill(ACCENT)
                            .desired_height(5.),
                    );
                }
            });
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
            let w = &self.works[id];
            if ui.button("←   Volver a la colección").clicked() {
                self.current = None
            }
            ui.heading(&w.title);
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
                        for &i in items {
                            let f = &self.scan.as_ref().unwrap().files[i];
                            ui.horizontal_wrapped(|ui| {
                                if let Some(n) = f.detected.episode {
                                    ui.colored_label(ACCENT, format!("Cap. {n:02}"));
                                }
                                ui.strong(&f.file_name);
                                muted(ui, bytes(f.size_bytes));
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
                        .desired_width(240.)
                        .hint_text("Buscar por título"),
                )
                .changed();
            for (i, t) in ["Todos", "Películas", "Series"].iter().enumerate() {
                changed |= ui.selectable_value(&mut self.filter, i, *t).changed()
            }
            if changed {
                self.filter()
            }
        });
        muted(
            ui,
            format!("Títulos en esta carpeta   ·   {}", self.visible.len()),
        );
        ScrollArea::vertical()
            .id_salt("works")
            .auto_shrink([false, false])
            .show_rows(ui, 54., self.visible.len(), |ui, range| {
                for row in range {
                    let i = self.visible[row];
                    let w = &self.works[i];
                    ui.allocate_ui_with_layout(
                        vec2(ui.available_width(), 54.),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let label = if w.series { "SERIE" } else { "CINE" };
                            ui.add_sized(
                                [59., 30.],
                                Label::new(
                                    RichText::new(label)
                                        .color(if w.series { ACCENT } else { OK })
                                        .size(11.)
                                        .strong(),
                                ),
                            );
                            ui.vertical(|ui| {
                                if ui
                                    .add(
                                        Button::new(RichText::new(&w.title).strong())
                                            .frame(false)
                                            .truncate(),
                                    )
                                    .on_hover_text(&w.title)
                                    .clicked()
                                {
                                    self.current = Some(i)
                                }
                                let count: usize = w.seasons.values().map(Vec::len).sum();
                                muted(
                                    ui,
                                    if w.series {
                                        format!(
                                            "Temporadas · {}      Archivos · {count}",
                                            w.seasons.len()
                                        )
                                    } else {
                                        format!("Archivos · {count}")
                                    },
                                );
                            });
                        },
                    );
                }
            });
    }
    fn rename(&mut self, ui: &mut Ui) {
        let scan = self.scan.as_ref().unwrap();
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
        let mut changed = false;
        let mut build = false;
        if self.preview.is_none() {
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label("Serie");
                    changed |= ui.text_edit_singleline(&mut self.title).changed();
                    ui.label("Temporada");
                    changed |= ui
                        .add(DragValue::new(&mut self.season).range(0..=999))
                        .changed();
                    changed |= ui.checkbox(&mut self.seq, "Numerar desde 1").changed();
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("Plantilla");
                    changed |= ui
                        .add(TextEdit::singleline(&mut self.pattern).desired_width(315.))
                        .changed();
                    for token in ["nombre", "temp", "cap", "ext"] {
                        if ui.button(token).clicked() {
                            self.pattern.push_str(&format!("{{{token}}}"));
                            changed = true
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    changed |= ui
                        .checkbox(&mut self.subtitles, "Vincular subtítulos")
                        .changed();
                    if ui.button("Todos").clicked() {
                        self.selected.fill(true);
                        changed = true
                    }
                    if ui.button("Ninguno").clicked() {
                        self.selected.fill(false);
                        changed = true
                    }
                    ui.add_enabled_ui(
                        !self.title.trim().is_empty()
                            && !self.pattern.trim().is_empty()
                            && self.selected.contains(&true),
                        |ui| build = primary(ui, "Vista previa"),
                    );
                });
                muted(
                    ui,
                    if self.subtitles {
                        "Se incluyen subtítulos con el mismo nombre base. Revisa la vista previa."
                    } else {
                        "Solo se renombrarán los vídeos seleccionados."
                    },
                );
            });
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.strong("Vista previa");
                muted(
                    ui,
                    format!(
                        "{}   ·   Temporada {}   ·   {}",
                        self.title, self.season, self.pattern
                    ),
                );
            });
        }
        if changed {
            self.preview = None
        }
        let mut apply = false;
        if let Some((_, p)) = &self.preview {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!(
                    "{} listos   ·   {} conflictos",
                    p.ready_count, p.conflict_count
                ));
                if ui.button("Editar reglas y selección").clicked() {
                    changed = true
                }
                ui.add_enabled_ui(p.can_apply && p.ready_count > 0, |ui| {
                    apply = primary(ui, "Aplicar cambios")
                });
            });
        }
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
                    ui.colored_label(Color32::LIGHT_RED, reason);
                }
            }
            ui.horizontal(|ui| {
                ui.add_sized(
                    [ui.available_width() / 2., 22.],
                    Label::new("Nombre actual"),
                );
                ui.label("Nombre nuevo");
            });
        }
        ScrollArea::vertical()
            .id_salt(("names", self.preview.is_some()))
            .show_rows(
                ui,
                34.,
                self.preview
                    .as_ref()
                    .map_or(scan.files.len(), |(_, p)| p.items.len()),
                |ui, rows| {
                    for i in rows {
                        ui.horizontal(|ui| {
                            let (name, path, width) = if let Some((_, p)) = &self.preview {
                                let item = &p.items[i];
                                (
                                    &item.source_name,
                                    &item.source_path,
                                    (ui.available_width() - 36.) / 2.,
                                )
                            } else {
                                changed |= ui.checkbox(&mut self.selected[i], "").changed();
                                let f = &scan.files[i];
                                (&f.file_name, &f.full_path, ui.available_width())
                            };
                            ui.allocate_ui_with_layout(
                                vec2(width, 32.),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.set_width(width);
                                    ui.add(Label::new(name).truncate()).on_hover_text(path);
                                },
                            );
                            if let Some((_, p)) = &self.preview {
                                let item = &p.items[i];
                                ui.label("→");
                                let color = match item.status {
                                    renamer::PreviewStatus::Ready => OK,
                                    renamer::PreviewStatus::Unchanged
                                    | renamer::PreviewStatus::Disabled => DIM,
                                    _ => Color32::LIGHT_RED,
                                };
                                ui.add_sized(
                                    [width, 32.],
                                    Label::new(RichText::new(&item.target_name).color(color))
                                        .halign(Align::LEFT)
                                        .truncate(),
                                )
                                .on_hover_text(item.message.as_ref().unwrap_or(&item.target_path));
                            }
                        });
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
            let dir = scan.directory.clone();
            let link = self.subtitles;
            self.start("Preparando vista previa", move |_, _| {
                if link {
                    model::subtitles(&mut req, dir)?;
                }
                let preview = renamer::build_preview(&req);
                Ok(Event::Preview(Box::new(req), preview))
            })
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
                    for p in &g.paths {
                        muted(ui, p)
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
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.poll(ctx);
        if self.smoke && self.rx.is_none() {
            assert!(self.scan.is_some(), "Análisis de prueba interrumpido");
            if self.smoke_frame == 0 {
                self.tab = 0;
                let folder =
                    browser::read(self.path.clone().into(), &AtomicBool::new(false)).unwrap();
                self.browser.opened(folder, true);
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
                        self.tab
                    ));
                    std::fs::write(path, icon.to_png_bytes().unwrap()).unwrap();
                    self.tab += 1;
                }
                if self.smoke_frame % 4 == 2 {
                    ctx.send_viewport_cmd(ViewportCommand::Screenshot(Default::default()))
                }
            } else if self.smoke_frame > 0 {
                self.tab += 1;
            }
            if self.tab == 2 && self.preview.is_none() {
                let req = model::request(
                    self.scan.as_ref().unwrap(),
                    self.title.clone(),
                    self.pattern.clone(),
                    self.season,
                    self.seq,
                    &self.selected,
                );
                let p = renamer::build_preview(&req);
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
        if !busy && !self.smoke && self.confirm.is_none() {
            if let Some(path) =
                ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
            {
                self.path = path.display().to_string();
                self.tab = 0;
                self.scan()
            }
        }
        let compact = ctx.screen_rect().width() < 830.;
        TopBottomPanel::bottom("status")
            .frame(Frame::new().fill(CARD).inner_margin(10))
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if busy {
                        ui.spinner();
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
                                || self.busy.starts_with("Comparando"))
                            && ui.button("Cancelar").clicked()
                        {
                            self.cancel.store(true, Ordering::Relaxed)
                        }
                    } else {
                        ui.label(RichText::new(&self.status).size(13.));
                    }
                });
            });
        let mut nav = |ui: &mut Ui| {
            ui.add_enabled_ui(!busy, |ui| {
                for (i, t) in TABS.iter().enumerate() {
                    if compact {
                        if ui.add(Button::new(*t).selected(i == self.tab)).clicked() {
                            self.tab = i
                        }
                    } else {
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 40.), Sense::click());
                        let active = i == self.tab;
                        let color = if active { Color32::WHITE } else { DIM };
                        let p = ui.painter();
                        if active || response.hovered() {
                            p.rect_filled(
                                rect,
                                8.,
                                if active {
                                    Color32::from_rgb(53, 52, 99)
                                } else {
                                    LINE
                                },
                            );
                        }
                        let c = rect.left_center() + vec2(20., 0.);
                        let stroke = Stroke::new(1.6_f32, if active { ACCENT } else { DIM });
                        match i {
                            0 => {
                                p.rect_stroke(
                                    Rect::from_center_size(c, vec2(18., 14.)),
                                    3.,
                                    stroke,
                                    StrokeKind::Middle,
                                );
                                p.line_segment([c + vec2(-8., 1.), c + vec2(8., 1.)], stroke);
                                p.circle_filled(c + vec2(5., 4.), 1.1, stroke.color);
                            }
                            1 => {
                                for (a, b) in [(-5., -5.), (-5., 5.), (5., 5.), (5., -5.)] {
                                    p.rect_stroke(
                                        Rect::from_center_size(c + vec2(a, b), vec2(6., 6.)),
                                        1.,
                                        stroke,
                                        StrokeKind::Middle,
                                    );
                                }
                            }
                            2 => {
                                p.line_segment(
                                    [c + vec2(-6., 6.), c + vec2(6., -6.)],
                                    Stroke::new(3_f32, stroke.color),
                                );
                                p.line_segment([c + vec2(-1., 8.), c + vec2(8., 8.)], stroke);
                            }
                            _ => {
                                for off in [-3., 3.] {
                                    p.rect_stroke(
                                        Rect::from_center_size(c + vec2(off, off), vec2(11., 12.)),
                                        2.,
                                        stroke,
                                        StrokeKind::Middle,
                                    );
                                }
                            }
                        }
                        p.text(
                            rect.left_center() + vec2(42., 0.),
                            Align2::LEFT_CENTER,
                            *t,
                            FontId::proportional(15.),
                            color,
                        );
                        if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.tab = i
                        }
                    }
                }
                if !compact {
                    ui.add_space(10.);
                    ui.separator();
                    ui.add_space(8.);
                }
                if ui.button("Deshacer lote").clicked() {
                    self.start("Consultando historial", |_, _| {
                        let db = Store::for_command(&data()).map_err(|e| e.to_string())?;
                        let (_, mut batches) = db.page(0, 1).map_err(|e| e.to_string())?;
                        let batch = batches.pop().ok_or("No hay lotes para deshacer")?;
                        let sample = batch.operations.first().ok_or("Lote vacío")?;
                        Ok(Event::Undo(
                            batch.batch_id,
                            format!(
                                "Restaurar {} archivos. Primer cambio\n{}\n→ {}",
                                batch.operations.len(),
                                sample.to_path,
                                sample.from_path
                            ),
                        ))
                    })
                }
            });
        };
        if compact {
            TopBottomPanel::top("tabs").show(ctx, |ui| {
                ui.horizontal_wrapped(nav);
            });
        } else {
            SidePanel::left("nav")
                .resizable(false)
                .exact_width(204.)
                .frame(Frame::new().fill(CARD).inner_margin(20))
                .show(ctx, |ui| {
                    ui.add_space(10.);
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(27., 27.), Sense::hover());
                        let p = ui.painter();
                        p.rect_filled(rect, 8., Color32::from_rgb(106, 93, 240));
                        let c = rect.center();
                        p.add(Shape::convex_polygon(
                            vec![c + vec2(-4., -7.), c + vec2(7., 0.), c + vec2(-4., 7.)],
                            Color32::WHITE,
                            Stroke::NONE,
                        ));
                        ui.label(RichText::new("GestorMedia").strong().size(19.));
                    });
                    muted(ui, "2.0   /   Vista previa");
                    ui.add_space(24.);
                    ui.separator();
                    ui.add_space(10.);
                    nav(ui);
                    ui.with_layout(Layout::bottom_up(Align::LEFT), |ui| {
                        muted(ui, "Biblioteca local")
                    });
                });
        }
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(BG)
                    .inner_margin(if compact { 12 } else { 24 }),
            )
            .show(ctx, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    ui.label(RichText::new(TABS[self.tab]).strong().size(25.));
                    if let Some(s) = self.scan.as_ref().filter(|_| self.tab != 0) {
                        ui.add(Label::new(RichText::new(&s.directory).color(DIM)).truncate())
                            .on_hover_text(&s.directory);
                    }
                    ui.add_space(10.);
                    if self.tab != 0 && self.scan.is_none() {
                        card().show(ui, |ui| {
                            ui.strong("Añade una carpeta de vídeos");
                            muted(ui, "Elige una carpeta en Mis discos o arrástrala aquí.");
                            if primary(ui, "Ir a Mis discos") {
                                self.tab = 0
                            }
                        });
                    } else if self.tab == 1 && self.current.is_none() {
                        self.library(ui)
                    } else if self.tab == 2 {
                        self.rename(ui)
                    } else {
                        ScrollArea::vertical()
                            .id_salt(self.tab)
                            .show(ui, |ui| match self.tab {
                                0 => self.disks(ui),
                                1 => self.library(ui),
                                _ => self.duplicates(ui),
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
                } else {
                    [1100., 720.]
                },
            )
            .with_min_inner_size([550., 510.]),
        ..Default::default()
    };
    eframe::run_native(
        "GestorMedia 2.0 · Vista previa",
        opts,
        Box::new(|cc| {
            if let Some(bytes) = std::env::var_os("WINDIR")
                .and_then(|dir| std::fs::read(PathBuf::from(dir).join("Fonts/segoeui.ttf")).ok())
            {
                let mut fonts = FontDefinitions::default();
                fonts
                    .font_data
                    .insert("ui".into(), FontData::from_owned(bytes).into());
                fonts
                    .families
                    .get_mut(&FontFamily::Proportional)
                    .unwrap()
                    .insert(0, "ui".into());
                cc.egui_ctx.set_fonts(fonts)
            }
            let mut style = (*cc.egui_ctx.style()).clone();
            style.spacing.interact_size.y = 30.;
            style.spacing.text_edit_width = 220.;
            style.visuals = Visuals::dark();
            style.visuals.panel_fill = CARD;
            style.visuals.window_fill = CARD;
            style.visuals.extreme_bg_color = Color32::from_rgb(27, 33, 46);
            style.visuals.widgets.inactive.bg_stroke =
                Stroke::new(1.0_f32, Color32::from_rgb(54, 64, 84));
            style.visuals.widgets.inactive.bg_fill = LINE;
            style.visuals.widgets.inactive.weak_bg_fill = LINE;
            style.visuals.selection.bg_fill = Color32::from_rgb(53, 52, 99);
            style.visuals.override_text_color = Some(Color32::from_rgb(231, 235, 245));
            style.spacing.item_spacing = vec2(9., 9.);
            style.spacing.button_padding = vec2(11., 7.);
            style
                .text_styles
                .insert(TextStyle::Body, FontId::proportional(15.));
            style
                .text_styles
                .insert(TextStyle::Button, FontId::proportional(14.));
            cc.egui_ctx.set_style(style);
            let mut app = Desktop {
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
                app.drives();
            }
            Ok(Box::new(app))
        }),
    )
}
