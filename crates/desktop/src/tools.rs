use super::*;
use gestormedia_core::shelf;
type Export = Box<(shelf::Request, shelf::Plan)>;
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
    path: String,
    key: String,
    stamp: String,
    selected: bool,
    size: u64,
}
pub enum Output {
    Saved(String),
    Export(Export),
    Rows(Vec<Row>, bool, String),
    Preview(Job),
    History(Vec<Job>),
}
pub enum Pending {
    Export(Export),
    Clean(&'static str),
    Move(Job, &'static str),
}
#[derive(Default)]
pub struct Tools {
    root: String,
    pattern: String,
    rows: Vec<Row>,
    bin: bool,
    dest: String,
    jobs: Vec<Job>,
    pub confirm: Option<Pending>,
}
fn bins(msg: String) -> Result<Event, String> {
    let rows = inventory::bins(&data())
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|b| Row {
            path: b.path,
            key: b.id,
            stamp: String::new(),
            selected: false,
            size: b.bytes,
        })
        .collect();
    Ok(Event::Tool(Output::Rows(rows, true, msg)))
}
impl Desktop {
    pub fn tool_result(&mut self, result: Output) {
        match result {
            Output::Saved(path) => self.status = format!("Guardado en {path}"),
            Output::Export(pair) => {
                self.tools.confirm = Some(Pending::Export(pair));
                self.status = "Revisa los archivos que se guardarán".into()
            }
            Output::Rows(rows, bin, msg) => {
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
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Metadatos y residuos");
            muted(
                ui,
                "Filtra por extensión o nombre. Revisa las rutas antes de apartar archivos.",
            );
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(&mut self.tools.root).hint_text("Carpeta o disco"));
                if ui.button("Elegir carpeta").clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        self.tools.root = p.display().to_string()
                    }
                }
                if ui.button("Todos los discos locales").clicked() {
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
                ui.add(
                    TextEdit::singleline(&mut self.tools.pattern)
                        .hint_text("Ej. .nfo, .trickplay, thumb.jpg"),
                );
                for tag in [".nfo", ".trickplay", "thumb.jpg", "*-thumb.jpg"] {
                    if ui.button(tag).clicked() {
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
                        self.tools.rows.clear();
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
        if self.tools.rows.is_empty() {
            muted(
                ui,
                if self.tools.bin {
                    "La cuarentena está vacía."
                } else {
                    "Los resultados aparecerán aquí. Selecciona los que quieras apartar en cuarentena."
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
        ui.horizontal_wrapped(|ui| {
            ui.strong(if self.tools.bin {
                "Cuarentena"
            } else {
                "Resultados"
            });
            if ui.button("Todos").clicked() {
                self.tools.rows.iter_mut().for_each(|r| r.selected = true)
            }
            if ui.button("Ninguno").clicked() {
                self.tools.rows.iter_mut().for_each(|r| r.selected = false)
            }
            ui.add_enabled_ui(count > 0, |ui| {
                if self.tools.bin {
                    if ui.button("Restaurar").clicked() {
                        self.tools.confirm = Some(Pending::Clean("restore"))
                    }
                    if ui.button("Eliminar definitivamente").clicked() {
                        self.tools.confirm = Some(Pending::Clean("purge"))
                    }
                } else if primary(ui, "Apartar en cuarentena") {
                    self.tools.confirm = Some(Pending::Clean("stage"))
                }
            });
        });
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
                        ui.checkbox(&mut row.selected, "");
                        muted(ui, bytes(row.size));
                        ui.add(Label::new(&row.path).truncate())
                            .on_hover_text(&row.path);
                    });
                }
            },
        );
    }
    pub fn transfer_ui(&mut self, ui: &mut Ui) {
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
 ui.add(TextEdit::singleline(&mut self.tools.dest).hint_text("Carpeta de destino"));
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
 for i in rows{ui.horizontal(|ui|{if ui.checkbox(&mut self.selected[i],"").changed(){self.preview=None}ui.add(Label::new(&s.files[i].full_path).truncate()).on_hover_text(&s.files[i].full_path);});}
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
                    ui.label(format!("{} elementos seleccionados", rows.len()));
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
                    ui.label(format!("{} vídeos   ·   {}", j.items.len(), bytes(j.bytes)));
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
            self.mutating = true;
            match self.tools.confirm.take().unwrap() {
                Pending::Export(pair) => {
                    let (req, plan) = *pair;
                    self.start("Guardando ficha", move |_, _| {
                        let result = shelf::apply(
                            &data(),
                            &home(),
                            &req,
                            &plan.fingerprint,
                            art::encoded(&req.artwork_url),
                        )
                        .map_err(|e| e.to_string())?;
                        let paths: Vec<_> = result
                            .moves
                            .iter()
                            .map(|i| (i.from.display().to_string(), i.to.display().to_string()))
                            .collect();
                        if paths.is_empty() {
                            return Ok(Event::Tool(Output::Saved(
                                result.nfo.display().to_string(),
                            )));
                        }
                        Ok(Self::after_move(paths.len(), &paths))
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
                    self.tools.rows.clear();
                    self.start("Actualizando cuarentena", move |_, _| {
                        let n = items.len();
                        let errors =
                            inventory::clean(&data(), items, action).map_err(|e| e.to_string())?;
                        bins(format!(
                            "Completados   {} de {n}   {}",
                            n - errors.len(),
                            errors.first().cloned().unwrap_or_default()
                        ))
                    });
                }
                Pending::Move(j, action) => {
                    self.tools.jobs.clear();
                    self.start("Trasladando vídeos", move |_, stop| {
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
                        transfer::run(&data(), j.items, j.id, action.to_string(), &|| {
                            !stop.load(Ordering::Relaxed)
                        })
                        .map_err(|e| {
                            format!("{e} Consulta los traslados anteriores para reanudar.")
                        })?;
                        Ok(Self::after_move(paths.len(), &paths))
                    })
                }
            }
        }
    }
}
