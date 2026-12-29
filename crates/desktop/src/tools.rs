use super::*;
use gestormedia_core::shelf;
type Export = Box<(shelf::Request, shelf::Plan)>;
pub const TRANSFER: &str = "Trasladando vídeos";
fn home() -> PathBuf {
    data()
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("Biblioteca")
}
use gestormedia_core::{
    cleanup,
    transfer::{self, Item, Job},
};
pub struct Row {
    weight: usize,
    path: String,
    key: String,
    stamp: String,
    selected: bool,
    size: u64,
}
pub enum Output {
    Deleted(usize, Vec<(String, String)>),
    Saved(String),
    Export(Export),
    Rows(Vec<Row>, bool, String),
    Preview(Job),
    History(Vec<Job>),
    /// Files moved in this run, message, library changes and saved jobs.
    Moved(usize, String, Option<store::Update>, Vec<Job>),
}
pub enum Pending {
    Export(Export),
    Clean(&'static str),
    Move(Job, &'static str),
}
#[derive(Default)]
pub struct Tools {
    hold: Hold,
    report: String,
    root: String,
    pattern: String,
    rows: Vec<Row>,
    bin: bool,
    dest: String,
    jobs: Vec<Job>,
    notice: String,
    pub confirm: Option<Pending>,
}
#[derive(Default)]
struct Hold {
    started: Option<(f64, bool, usize)>,
}
impl Hold {
    fn button(&mut self, ui: &mut Ui, count: usize) -> bool {
        let p = palette();
        let (r, res) = ui.allocate_exact_size(vec2(224., 36.), Sense::click_and_drag());
        let (now, focused, escape, start, down, space, pressed) = ui.input(|i| {
            (
                i.time,
                i.focused,
                i.key_pressed(Key::Escape),
                i.pointer.primary_pressed(),
                i.pointer.primary_down(),
                i.key_down(Key::Space),
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        eframe::egui::Event::Key {
                            key: Key::Space,
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                }),
            )
        });
        let pointer = res.is_pointer_button_down_on() && res.contains_pointer() && down;
        let keyboard = res.has_focus() && space;
        let enabled = ui.is_enabled() && count > 0;
        let mut progress = 0.;
        if !enabled || !focused || escape {
            self.started = None;
        } else {
            if start && pointer {
                self.started = Some((now, false, count));
            } else if pressed && keyboard {
                self.started = Some((now, true, count));
            }
            if let Some((begin, key, n)) = self.started {
                if count != n || !(if key { keyboard } else { pointer }) {
                    self.started = None;
                } else {
                    progress = ((now - begin) / 2.).clamp(0., 1.) as f32;
                    ui.ctx().request_repaint();
                }
            }
        }
        let color = if enabled { p.error } else { p.dim };
        let pen = ui.painter();
        pen.rect_filled(
            r,
            10.,
            color.gamma_multiply(if res.hovered() { 0.17 } else { 0.08 }),
        );
        pen.rect_stroke(
            r,
            10.,
            Stroke::new(
                if res.has_focus() { 2.0_f32 } else { 1.0 },
                color.gamma_multiply(0.8),
            ),
            StrokeKind::Inside,
        );
        let name = "Eliminar permanentemente";
        let label = if self.started.is_some() {
            format!("Mantén pulsado  ·  {} %", (progress * 100.).floor() as u32)
        } else {
            name.into()
        };
        let font = FontId::proportional(14.);
        pen.text(
            r.center(),
            Align2::CENTER_CENTER,
            &label,
            font.clone(),
            color,
        );
        if progress > 0. {
            let mut clip = r;
            clip.max.x = r.left() + r.width() * progress;
            let fill = pen.with_clip_rect(clip.intersect(ui.clip_rect()));
            fill.rect_filled(r, 10., color);
            let ink = if color.r() as u32 + color.g() as u32 + color.b() as u32 > 400 {
                Color32::BLACK
            } else {
                Color32::WHITE
            };
            fill.text(r.center(), Align2::CENTER_CENTER, &label, font, ink);
        }
        res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, name));
        if enabled {
            res.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Mantén pulsado 2 segundos con el ratón o la barra espaciadora. Suelta para cancelar.");
        }
        if progress >= 1. {
            self.started = None;
            true
        } else {
            false
        }
    }
}
fn bins(msg: String) -> Result<Event, String> {
    let rows = inventory::bins(&data())
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|b| Row {
            path: b.path,
            weight: b.files.unwrap_or(1).max(1),
            key: b.id,
            stamp: String::new(),
            selected: false,
            size: b.bytes,
        })
        .collect();
    Ok(Event::Tool(Output::Rows(rows, true, msg)))
}
impl Desktop {
    pub fn reset_hold(&mut self) {
        self.tools.hold.started = None;
    }
    pub fn cleanup_sample(&mut self) {
        self.tools.pattern = ".nfo".into();
        self.tools.root = r"D:\Series".into();
        self.tools.rows = (1..=5)
            .map(|n| Row {
                path: format!(r"D:\Series\Horizonte\Horizonte S01E{n:02}.nfo"),
                weight: 1,
                key: String::new(),
                stamp: String::new(),
                selected: n <= 2,
                size: 2048,
            })
            .collect();
    }
    pub fn tool_result(&mut self, result: Output) {
        match result {
            Output::Deleted(total, failed) => {
                let mut msg = format!("Eliminados {} de {total}", total - failed.len());
                if let Some((path, reason)) = failed.first() {
                    msg.push_str(&format!(" · Primer error en {path} · {reason}"));
                }
                let keep: std::collections::HashSet<_> =
                    failed.into_iter().map(|(path, _)| path).collect();
                self.tools.rows.retain_mut(|r| {
                    let retain = !r.selected || keep.contains(&r.key);
                    r.selected = false;
                    retain
                });
                self.status = msg.clone();
                self.tools.report = msg;
            }
            Output::Saved(msg) => self.status = msg,
            Output::Moved(..) => unreachable!("transfers are handled in poll"),
            Output::Export(pair) => {
                self.tools.confirm = Some(Pending::Export(pair));
                self.status = "Revisa los archivos que se guardarán".into()
            }
            Output::Rows(rows, bin, msg) => {
                self.tools.report.clear();
                self.tools.hold.started = None;
                self.tools.bin = bin;
                self.tools.rows = rows;
                self.status = msg
            }
            Output::Preview(job) => {
                self.tools.confirm = Some(Pending::Move(job, "start"));
                self.status = "Revisa el destino antes de trasladar".into()
            }
            Output::History(jobs) => {
                self.status = format!("Traslados guardados   {}", jobs.len());
                self.tools.jobs = jobs
            }
        }
    }
    pub fn clean_ui(&mut self, ui: &mut Ui) {
        let mut filters_changed = false;
        let compact = ui.available_width() < 700.;
        if compact {
            ui.spacing_mut().button_padding.x = 7.;
            ui.spacing_mut().text_edit_width = 135.;
        }
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !compact {
                ui.heading("Metadatos y residuos");
                muted(
                    ui,
                    "Busca por extensión o nombre y marca los elementos que quieras limpiar.",
                );
            }
            ui.horizontal_wrapped(|ui| {
                filters_changed |= ui
                    .add(theme::input(&mut self.tools.root).hint_text("Carpeta o disco"))
                    .changed();
                if ui.button("Elegir carpeta").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        filters_changed = true;
                        self.tools.root = p.display().to_string()
                    }
                }
                if ui.button("Todos los discos locales").clicked() {
                    filters_changed = true;
                    self.tools.root = self
                        .drives
                        .iter()
                        .filter(|d| !d.unavailable && !d.network)
                        .map(|d| d.root.as_str())
                        .collect::<Vec<_>>()
                        .join(";")
                }
            });
            ui.horizontal_wrapped(|ui| {
                filters_changed |= ui
                    .add(
                        theme::input(&mut self.tools.pattern)
                            .hint_text("Ej. .nfo, .trickplay, thumb.jpg"),
                    )
                    .changed();
                for tag in [".nfo", ".trickplay", "thumb.jpg", "*-thumb.jpg"] {
                    if ui.button(tag).clicked() {
                        filters_changed = true;
                        let mut tags: Vec<_> = self
                            .tools
                            .pattern
                            .split(',')
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .collect();
                        if tags.contains(&tag) {
                            tags.retain(|s| *s != tag)
                        } else {
                            tags.push(tag)
                        }
                        self.tools.pattern = tags.join(", ")
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                let roots: Vec<PathBuf> = self
                    .tools
                    .root
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(PathBuf::from)
                    .collect();
                let patterns: Vec<String> = self
                    .tools
                    .pattern
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
                    .collect();
                ui.add_enabled_ui(!patterns.is_empty() && !roots.is_empty(), |ui| {
                    if primary(ui, "Buscar archivos") {
                        self.tools.report.clear();
                        self.tools.rows.clear();
                        // Otherwise a cancelled search keeps showing the quarantine view.
                        self.tools.bin = false;
                        self.start("Buscando archivos", move |tx, stop| {
                            let mut rows = Vec::new();
                            let mut warnings = vec![];
                            let mut seen = std::collections::HashSet::new();
                            for root in roots {
                                let found = cleanup::search(
                                    &root,
                                    patterns.clone(),
                                    &|| !stop.load(Ordering::Relaxed),
                                    &|_, n, _| {
                                        let _ = tx.send(Event::Progress(n, 0));
                                    },
                                );
                                if stop.load(Ordering::Relaxed) {
                                    return Err("Búsqueda cancelada".into());
                                }
                                match found {
                                    Ok(report) => {
                                        warnings.extend(report.warnings);
                                        for r in report.rows {
                                            if seen.insert(r.path.to_lowercase()) {
                                                rows.push(Row {
                                                    weight: r.files.unwrap_or(1).max(1),
                                                    key: r.path.clone(),
                                                    path: r.path,
                                                    stamp: r.stamp,
                                                    size: r.bytes,
                                                    selected: false,
                                                })
                                            }
                                        }
                                    }
                                    Err(e) => warnings.push(e.to_string()),
                                }
                            }
                            let msg = format!(
                                "Encontrados   {}     Avisos   {}   {}",
                                rows.len(),
                                warnings.len(),
                                warnings.first().cloned().unwrap_or_default()
                            );
                            Ok(Event::Tool(Output::Rows(rows, false, msg)))
                        })
                    }
                });
                if ui.button("Abrir cuarentena").clicked() {
                    self.start("Leyendo cuarentena", |_, _| {
                        bins("Revisa los archivos apartados".into())
                    })
                }
            });
        });
        if filters_changed && !self.tools.bin {
            self.tools.rows.clear();
            self.tools.report.clear();
            self.tools.hold.started = None;
        }
        if !self.tools.report.is_empty() {
            ui.strong(&self.tools.report);
        }
        if self.tools.rows.is_empty() {
            muted(
                ui,
                if self.tools.bin {
                    "La cuarentena está vacía."
                } else {
                    "Busca archivos y selecciona los que quieras apartar o eliminar."
                },
            );
            return;
        }
        let selected_bytes = self
            .tools
            .rows
            .iter()
            .filter(|r| r.selected)
            .fold(0u64, |n, r| n.saturating_add(r.size));
        let count = self.tools.rows.iter().filter(|r| r.selected).count();
        let mut delete = false;
        ui.horizontal_wrapped(|ui| {
            ui.strong(if self.tools.bin {
                "Cuarentena"
            } else {
                "Resultados"
            });
            if ui.button("Todos").clicked() {
                self.tools.hold.started = None;
                self.tools.rows.iter_mut().for_each(|r| r.selected = true)
            }
            if ui.button("Ninguno").clicked() {
                self.tools.hold.started = None;
                self.tools.rows.iter_mut().for_each(|r| r.selected = false)
            }
            if compact {
                ui.end_row();
            }
            if self.tools.bin {
                ui.add_enabled_ui(count > 0, |ui| {
                    if ui.button("Restaurar").clicked() {
                        self.tools.confirm = Some(Pending::Clean("restore"))
                    }
                    if ui.button("Eliminar definitivamente").clicked() {
                        self.tools.confirm = Some(Pending::Clean("purge"))
                    }
                });
            } else {
                ui.add_enabled_ui(count > 0, |ui| {
                    if primary(ui, "Apartar en cuarentena") {
                        self.tools.confirm = Some(Pending::Clean("stage"));
                    }
                });
                delete = self.tools.hold.button(ui, count);
            }
        });
        if !self.tools.bin && count > 0 {
            ui.colored_label(palette().error,"Mantén pulsado 2 segundos para borrar sin pasar por la cuarentena ni la papelera. Suelta para cancelar.");
        }
        muted(
            ui,
            format!(
                "Seleccionados   {count} de {}   ·   {}. Comprueba las rutas.",
                self.tools.rows.len(),
                bytes(selected_bytes)
            ),
        );
        ScrollArea::vertical().max_height(420.).show_rows(
            ui,
            32.,
            self.tools.rows.len(),
            |ui, r| {
                for i in r {
                    let row = &mut self.tools.rows[i];
                    ui.horizontal(|ui| {
                        if theme::check(ui, &mut row.selected, "").changed() {
                            self.tools.hold.started = None;
                            delete = false;
                        }
                        muted(ui, bytes(row.size));
                        ui.add(Label::new(&row.path).truncate())
                            .on_hover_text(&row.path);
                    });
                }
            },
        );
        if delete
            && !self.smoke
            && !self.tools.bin
            && self.tools.confirm.is_none()
            && self.rx.is_none()
        {
            let items: Vec<_> = self
                .tools
                .rows
                .iter()
                .filter(|r| r.selected)
                .map(|r| (r.key.clone(), r.stamp.clone()))
                .collect();
            let weights = self.tools.weights();
            let Some(mut permit) = self.permit(weights.values().sum()) else {
                return;
            };
            self.tools.report.clear();
            self.mutating = true;
            self.start("Eliminando archivos", move |tx, _| {
                let failed = inventory::delete_reviewed(&data(), &items, &|done| {
                    let _ = tx.send(Event::Progress(done, items.len()));
                })
                .map_err(|e| e.to_string())?;
                permit.completed(
                    weights.values().sum::<usize>()
                        - failed
                            .iter()
                            .filter_map(|(k, _)| weights.get(k))
                            .sum::<usize>(),
                );
                Ok(Event::Tool(Output::Deleted(items.len(), failed)))
            });
        }
    }
    pub fn transfer_ui(&mut self, ui: &mut Ui) {
        if !self.tools.notice.is_empty() {
            ui.strong(&self.tools.notice);
        }
        card().show(ui,|ui|{
 ui.set_width(ui.available_width());
 ui.heading("Origen y destino");
 muted(ui,"Se mantienen las subcarpetas relativas. Los subtítulos y otros anexos se quedan en origen.");
 if self.scan.is_some(){
 let scan=self.scan.as_ref().unwrap();
 let files=&scan.files;
 let pair=[("Origen",scan.directory.as_str()),("Destino",self.tools.dest.as_str())];
 ui.columns(2,|uis|{for (col,(name,path)) in uis.iter_mut().zip(pair){
 col.strong(name);
 col.add(Label::new(RichText::new(if path.is_empty(){"Sin elegir"}else{path}).monospace()).truncate()).on_hover_text(path);
 if let Some(d)=self.drives.iter().find(|d|!d.unavailable&&d.total>0&&path.to_lowercase().starts_with(&d.root.to_lowercase())){
 let used=1.-d.free as f32/d.total as f32;
 col.add(ProgressBar::new(used).desired_height(6.).fill(if used>0.85{palette().warning}else{palette().accent}));
 muted(col,format!("{} libres de {}",bytes(d.free),bytes(d.total)));
 }
 }});

 let total=files.iter().zip(&self.selected).filter(|(_,on)|**on).fold(0u64,|sum,(f,_)|sum.saturating_add(f.size_bytes));
 muted(ui,format!("{} de {} vídeos   ·   {}",self.selected.iter().filter(|x|**x).count(),files.len(),bytes(total)));
 ui.horizontal_wrapped(|ui|{
 ui.add(theme::input(&mut self.tools.dest).hint_text("Carpeta de destino"));
 if ui.button("Elegir destino").clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){self.tools.dest=p.display().to_string()}}
 });
 ui.horizontal_wrapped(|ui|{
 if ui.button("Todos").clicked(){self.selected.fill(true);self.preview=None}
 if ui.button("Ninguno").clicked(){self.selected.fill(false);self.preview=None}
 let dest=PathBuf::from(self.tools.dest.trim());
 if ui.add_enabled(dest.is_absolute()&&self.selected.contains(&true),Button::new("Revisar traslado")).clicked(){
 let s=self.scan.as_ref().unwrap();let items=s.files.iter().zip(&self.selected).filter(|(_,on)|**on).map(|(f,_)|{
 let from=PathBuf::from(&f.full_path);
 let rel=from.strip_prefix(&s.directory).map_err(|_|"Origen incorrecto")?;
 let to=dest.join(rel);
 Ok(Item{from,to,stamp:f.signature.clone()})
 }).collect::<Result<Vec<_>,String>>();
 self.start("Comprobando destinos",move|_,_|transfer::preview(items?).map(|j|Event::Tool(Output::Preview(j))).map_err(|e|e.to_string()));
 }
 });
 if let Some(s)=&self.scan{
 ScrollArea::vertical().id_salt("transfer-items").max_height(235.).show_rows(ui,32.,s.files.len(),|ui,rows|{
 for i in rows{ui.horizontal(|ui|{if theme::check(ui,&mut self.selected[i],"").changed(){self.preview=None}ui.add(Label::new(&s.files[i].full_path).truncate()).on_hover_text(&s.files[i].full_path);});}
 });
 }
 }else{if primary(ui,"Elegir carpeta de origen"){self.pick_batch();}}
 });
        if ui.button("Consultar traslados anteriores").clicked() {
            self.start("Leyendo traslados", |_, _| {
                transfer::jobs(&data())
                    .map(|j| Event::Tool(Output::History(j)))
                    .map_err(|e| e.to_string())
            })
        }
        for j in &self.tools.jobs {
            ui.horizontal_wrapped(|ui| {
                ui.strong(&j.state);
                muted(
                    ui,
                    format!(
                        "{} de {}   {}",
                        j.done,
                        j.items.len(),
                        j.items
                            .first()
                            .map(|i| i.to.display().to_string())
                            .unwrap_or_default()
                    ),
                );
                let resume = j.state == "Pendiente";
                // A job already undone has nothing left to do.
                if !resume && j.state != "Completado" {
                    return;
                }
                if ui
                    .button(if resume {
                        "Reanudar"
                    } else {
                        "Deshacer traslado"
                    })
                    .clicked()
                {
                    self.tools.confirm = Some(Pending::Move(
                        j.clone(),
                        if resume { "resume" } else { "undo" },
                    ))
                }
            });
        }
    }
    pub fn export(&mut self, id: usize, keep: bool) {
        let w = &self.library_data.works[id];
        let m = &self.edit;
        let local = self.library_data.local(w, &self.prefs);
        let mut locations = vec![];
        for (&season, ids) in &w.seasons {
            for &idx in ids {
                let f = &self.library_data.files[idx];
                locations.push(shelf::Location {
                    path: f.full_path.clone().into(),
                    stamp: f.signature.clone(),
                    season: w.series.then_some(season),
                    episode: f.detected.episode,
                });
            }
        }
        if !w.series && locations.len() != 1 {
            self.status =
                "La película tiene varias copias. Mantén una ubicación por título para exportar."
                    .into();
            return;
        }
        let req = shelf::Request {
            id: store::key(w),
            series: w.series,
            title: m.title.clone(),
            original: m.original.clone(),
            year: m.year.clone(),
            genre: m.genre.clone(),
            cast: m.cast.clone(),
            plot: m.plot.clone(),
            director: String::new(),
            imdb: m.imdb.clone(),
            artwork_url: if local {
                String::new()
            } else {
                m.poster.clone()
            },
            locations,
            keep,
        };
        self.start("Preparando ficha", move |_, _| {
            let plan = shelf::plan(&home(), &req).map_err(|e| e.to_string())?;
            Ok(Event::Tool(Output::Export(Box::new((req, plan)))))
        })
    }
    pub fn tool_modal(&mut self, ctx: &Context) {
        let Some(pending) = self.tools.confirm.as_ref() else {
            return;
        };
        let mut go = false;
        let mut cancel = false;
        let response = Modal::new(Id::new("tool-confirm")).show(ctx, |ui| {
            ui.set_width(415.);
            let label = match pending {
                Pending::Export(pair) => {
                    let (req, plan) = pair.as_ref();
                    ui.heading("Guardar ficha y archivos");
                    ui.label(plan.nfo.display().to_string());
                    if !req.series && plan.existing {
                        muted(ui, "La película ya tiene un NFO. Se conservará sin cambios.")
                    }
                    if let Some(routes) = &plan.routes {
                        muted(ui, routes.display().to_string())
                    }
                    if plan.poster.is_some() {
                        muted(ui, "Se conservará el cartel local cuando sea posible.")
                    } else if !req.artwork_url.is_empty() {
                        muted(ui, "Incluye el cartel descargado.")
                    }
                    if !plan.moves.is_empty() {
                        ui.strong("Se moverán estos archivos");
                        ScrollArea::vertical().max_height(180.).show(ui, |ui| {
                            for item in &plan.moves {
                                muted(ui, item.from.display().to_string());
                                ui.label(item.to.display().to_string());
                            }
                        });
                    }
                    "Guardar archivos"
                }
                Pending::Clean(action) => {
                    let label = match *action {
                        "stage" => "Apartar en cuarentena",
                        "restore" => "Restaurar",
                        _ => "Eliminar definitivamente",
                    };
                    ui.heading(label);
                    let rows: Vec<_> = self.tools.rows.iter().filter(|r| r.selected).collect();
                    ui.label(format!(
                        "{} seleccionado{}",
                        count(rows.len(), "elemento"),
                        if rows.len() == 1 { "" } else { "s" }
                    ));
                    if *action == "purge" {
                        ui.colored_label(palette().error, "Esta acción no se puede deshacer.");
                    }
                    ScrollArea::vertical().max_height(198.).show(ui, |ui| {
                        for r in rows {
                            ui.label(&r.path);
                        }
                    });
                    label
                }
                Pending::Move(j, action) => {
                    let reverse = *action == "undo" || j.reverse;
                    ui.heading(if reverse {
                        "Restaurar ubicaciones"
                    } else {
                        "Trasladar archivos"
                    });
                    ui.label(format!(
                        "{}   ·   {}",
                        count(j.items.len(), "vídeo"),
                        bytes(j.bytes)
                    ));
                    ScrollArea::vertical().max_height(202.).show(ui, |ui| {
                        for item in &j.items {
                            let (a, b) = if reverse {
                                (&item.to, &item.from)
                            } else {
                                (&item.from, &item.to)
                            };
                            muted(ui, a.display().to_string());
                            ui.label(b.display().to_string());
                            ui.separator();
                        }
                    });
                    "Confirmar traslado"
                }
            };
            ui.horizontal(|ui| {
                cancel = ui.button("Cancelar").clicked();
                go = primary(ui, label)
            });
        });
        if cancel || response.should_close() {
            self.tools.confirm = None;
            return;
        }
        if go && !self.smoke {
            let pending = self.tools.confirm.take().unwrap();
            let weights = if matches!(pending, Pending::Clean(_)) {
                self.tools.weights()
            } else {
                Default::default()
            };
            let cost = match &pending {
                Pending::Move(j, action) if *action != "undo" && !j.reverse => {
                    j.items.len().saturating_sub(j.done)
                }
                Pending::Clean(action) if *action != "restore" => weights.values().sum(),
                Pending::Export(pair) => export_cost(&pair.0, &pair.1),
                _ => 0,
            };
            if cost == 0 && matches!(pending, Pending::Export(_)) {
                self.status = "La ficha y el cartel ya estaban guardados.".into();
                return;
            }
            let Some(mut permit) = self.permit(cost) else {
                return;
            };
            self.mutating = true;
            match pending {
                Pending::Export(pair) => {
                    let (req, plan) = *pair;
                    self.start("Guardando ficha", move |_, _| {
                        let result = shelf::apply(
                            &data(),
                            &home(),
                            &req,
                            &plan.fingerprint,
                            art::encoded(&req.artwork_url),
                        );
                        // The files move before the details are written, so a later error
                        // must not hide the ones that changed location.
                        let paths: Vec<_> = plan
                            .moves
                            .iter()
                            .filter(|i| i.to.is_file() && !i.from.exists())
                            .map(|i| (i.from.display().to_string(), i.to.display().to_string()))
                            .collect();
                        match result {
                            Ok(saved) => {
                                permit.completed(cost);
                                if paths.is_empty() {
                                    return Ok(Event::Tool(Output::Saved(format!(
                                        "Guardado en {}",
                                        saved.folder.display()
                                    ))));
                                }
                                Ok(Self::after_move(paths.len(), &paths))
                            }
                            Err(e) if paths.is_empty() => Err(e.to_string()),
                            Err(e) => {
                                permit.completed(paths.len());
                                let mut event = Self::after_move(paths.len(), &paths);
                                if let Event::Changed(_, msg, _) = &mut event {
                                    *msg = format!("{msg}, pero no se guardó la ficha. {e}");
                                }
                                Ok(event)
                            }
                        }
                    })
                }
                Pending::Clean(action) => {
                    let items: Vec<_> = self
                        .tools
                        .rows
                        .iter()
                        .filter(|r| r.selected)
                        .map(|r| (r.key.clone(), r.stamp.clone()))
                        .collect();
                    self.start("Actualizando cuarentena", move |_, _| {
                        let n = items.len();
                        let errors = inventory::clean_tracked(
                            &data(),
                            items,
                            action,
                            &|_, _| Err("Papelera no disponible".into()),
                            &mut |k| permit.add(weights[k]),
                        )
                        .map_err(|e| e.to_string())?;
                        bins(format!(
                            "Completados   {} de {n}   {}",
                            n - errors.len(),
                            errors.first().cloned().unwrap_or_default()
                        ))
                    });
                }
                Pending::Move(j, action) => {
                    self.tools.jobs.clear();
                    self.tools.notice.clear();
                    self.start(TRANSFER, move |tx, stop| {
                        let rev = action == "undo" || j.reverse;
                        let paths: Vec<_> = j
                            .items
                            .iter()
                            .map(|i| {
                                let (a, b) = if rev {
                                    (&i.to, &i.from)
                                } else {
                                    (&i.from, &i.to)
                                };
                                (a.display().to_string(), b.display().to_string())
                            })
                            .collect();
                        // The files moved before a pause go too, in case the library was not
                        // updated then.
                        let before = if action == "resume" { j.done } else { 0 };
                        let total = paths.len() - before;
                        let mut moved = paths[..before].to_vec();
                        let _ = tx.send(Event::Progress(0, total));
                        let result = transfer::run_tracked(
                            &data(),
                            j.items,
                            j.id,
                            action.to_string(),
                            &|| !stop.load(Ordering::Relaxed),
                            &mut |a, b| {
                                moved.push((a.display().to_string(), b.display().to_string()));
                                permit.completed(moved.len() - before);
                                let _ = tx.send(Event::Progress(moved.len() - before, total));
                            },
                        );
                        let n = moved.len() - before;
                        let Err(e) = result else {
                            return Ok(Self::after_move(n, &moved));
                        };
                        let progress = format!("Se movieron {n} de {total}.");
                        let mut msg = if stop.load(Ordering::Relaxed) {
                            format!("Traslado en pausa. {progress} Pulsa Reanudar para seguir.")
                        } else {
                            format!("El traslado se detuvo. {progress} {e}")
                        };
                        let mut library = None;
                        if n > 0 {
                            if let Event::Changed(_, _, change) = Self::after_move(n, &moved) {
                                if change.is_none() {
                                    msg.push_str(" Repite el análisis para refrescar la biblioteca.");
                                }
                                library = change;
                            }
                        }
                        let jobs = transfer::jobs(&data()).unwrap_or_default();
                        Ok(Event::Tool(Output::Moved(n, msg, library, jobs)))
                    })
                }
            }
        }
    }
}

#[test]
fn hold_requires_continuous_press() {
    use eframe::egui::Event as Input;
    let ctx = Context::default();
    let mut hold = Hold::default();
    let pos = pos2(80., 24.);
    let press = |pressed| Input::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let mut frame = |t, focused, events, count| {
        let mut fired = false;
        let _ = ctx.run(
            RawInput {
                time: Some(t),
                focused,
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    fired |= hold.button(ui, count);
                });
            },
        );
        fired
    };
    frame(0., true, vec![Input::PointerMoved(pos)], 2);
    assert!(!frame(0.1, true, vec![press(true)], 2));
    assert!(!frame(1.99, true, vec![press(false)], 2));
    frame(2., true, vec![press(true)], 2);
    frame(2.5, true, vec![Input::PointerMoved(pos2(400., 400.))], 2);
    assert!(!frame(4.1, true, vec![Input::PointerMoved(pos)], 2));
    frame(4.2, true, vec![press(false)], 2);
    frame(4.3, true, vec![press(true)], 2);
    assert!(!frame(6.4, false, vec![], 2));
    frame(6.5, true, vec![press(false)], 2);
    frame(6.6, true, vec![press(true)], 2);
    assert!(!frame(8.61, true, vec![], 0));
    frame(8.7, true, vec![press(false)], 2);
    frame(8.8, true, vec![press(true)], 2);
    assert!(!frame(10.7, true, vec![], 2));
    assert!(frame(10.9, true, vec![], 2));
    assert!(!frame(13., true, vec![], 2));
}
#[test]
fn permanent_only_deletes_unchanged_selection() {
    use std::fs;
    let root = std::env::current_dir().unwrap().join(format!(
        "gm-clean-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&root).unwrap();
    let media = root.join("Media");
    fs::create_dir(&media).unwrap();
    for name in ["episode.nfo", "keep.nfo", "thumb.jpg", "episode.mp4"] {
        fs::write(media.join(name), name).unwrap();
    }
    let tree = media.join("episode.trickplay");
    fs::create_dir(&tree).unwrap();
    fs::write(tree.join("one.jpg"), "pic").unwrap();
    let report = cleanup::search(
        &media,
        vec![".nfo".into(), "thumb.jpg".into(), ".trickplay".into()],
        &|| true,
        &|_, _, _| {},
    )
    .unwrap();
    let mut items: Vec<_> = report
        .rows
        .into_iter()
        .filter(|r| !r.path.ends_with("keep.nfo"))
        .map(|r| (r.path, r.stamp))
        .collect();
    assert_eq!(items.len(), 3);
    fs::write(media.join("thumb.jpg"), "changed since search").unwrap();
    items.push((media.display().to_string(), String::new()));
    let data = root.join("data");
    let errors = inventory::delete_reviewed(&data, &items, &|_| {}).unwrap();
    assert_eq!(errors.len(), 2);
    assert!(!media.join("episode.nfo").exists() && !tree.exists());
    for name in ["keep.nfo", "thumb.jpg", "episode.mp4"] {
        assert!(media.join(name).is_file());
    }
    assert!(inventory::bins(&data).unwrap().is_empty());
    fs::remove_dir_all(root).unwrap();
}

// The NFO of a film is written once and an existing poster is not replaced.
fn export_cost(req: &shelf::Request, plan: &shelf::Plan) -> usize {
    let writes = req.series
        || !plan.existing
        || (plan.poster.is_none() && art::available(&req.artwork_url));
    usize::from(writes) + plan.moves.len()
}

impl Tools {
    pub fn transferred(&mut self, msg: &str, jobs: Vec<Job>) {
        self.notice = msg.to_owned();
        self.jobs = jobs;
    }
    fn weights(&self) -> std::collections::HashMap<String, usize> {
        self.rows
            .iter()
            .filter(|r| r.selected)
            .map(|r| (r.key.clone(), r.weight))
            .collect()
    }
}
