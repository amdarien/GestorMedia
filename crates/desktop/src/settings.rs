use super::*;
#[derive(Default)]
pub struct Config {
    pub profile: String,
    exclusion: String,
    token: String,
    loaded: bool,
    notice: String,
}
impl Desktop {
    pub fn persist(&mut self, next: store::Settings) {
        self.unsaved = None;
        if self.smoke {
            self.prefs = next;
            return;
        }
        if !self.prefs_ready {
            self.prefs = next;
            self.status = "No se pudieron leer tus preferencias guardadas. El cambio dura hasta que cierres GestorMedia.".into();
            return;
        }
        match store::save(&next) {
            Ok(()) => {
                self.prefs = next;
                self.status = "Preferencias guardadas".into()
            }
            Err(e) => self.status = format!("No se pudo guardar. {e}"),
        }
    }
    /// Shows the change now and saves it when the pointer is released. A slider or a color
    /// picker changes on every frame and each save waits for the disk.
    pub fn persist_soon(&mut self, next: store::Settings) {
        self.prefs = next;
        self.unsaved = Some(Instant::now());
    }
    pub fn save_when_idle(&mut self, ctx: &Context) {
        const WAIT: Duration = Duration::from_millis(400);
        let Some(changed) = self.unsaved else { return };
        if changed.elapsed() >= WAIT && !ctx.input(|i| i.pointer.any_down()) {
            self.persist(self.prefs.clone());
        } else {
            ctx.request_repaint_after(WAIT);
        }
    }
    pub fn use_profile(&mut self, name: String, p: &store::Profile) {
        self.pattern = p.pattern.clone();
        self.prefix = p.prefix.clone();
        self.suffix = p.suffix.clone();
        self.seq = p.seq;
        self.first = p.first.max(1);
        self.subtitles = p.subtitles;
        self.batch.nfo = p.nfo.unwrap_or(true);
        self.batch.recover = false;
        self.config.profile = name;
    }
    pub fn profiles(&mut self, ui: &mut Ui) -> bool {
        let mut remove = None;
        let mut use_saved = None;
        ui.menu_button("Mis perfiles", |ui| {
            if self.prefs.profiles.is_empty() {
                muted(ui, "Guarda tus reglas con un nombre.")
            }
            for (name, p) in &self.prefs.profiles {
                ui.horizontal(|ui| {
                    if ui.button(name).clicked() {
                        use_saved = Some((name.clone(), p.clone(), false));
                        ui.close_menu()
                    }
                    if !p.directory.is_empty()
                        && ui
                            .small_button("Abrir carpeta")
                            .on_hover_text(&p.directory)
                            .clicked()
                    {
                        use_saved = Some((name.clone(), p.clone(), true));
                        ui.close_menu();
                    }
                    if theme::dismiss(ui, &format!("Quitar el perfil {name}")).clicked() {
                        remove = Some(name.clone());
                        ui.close_menu()
                    }
                });
            }
        });
        let changed = use_saved.is_some();
        if let Some((name, p, open)) = use_saved {
            self.use_profile(name, &p);
            if open {
                self.path = p.directory;
                self.recursive = false;
                self.scan();
                return true;
            }
        }
        if let Some(k) = remove {
            let mut next = self.prefs.clone();
            next.profiles.remove(&k);
            self.persist(next)
        }
        ui.menu_button("Guardar perfil…", |ui| {
            ui.add(
                TextEdit::singleline(&mut self.config.profile)
                    .hint_text("Nombre del perfil")
                    .desired_width(145.),
            );
            let name = self.config.profile.trim().to_owned();
            let label = if self.prefs.profiles.contains_key(&name) {
                "Actualizar perfil"
            } else {
                "Guardar perfil"
            };
            if ui
                .add_enabled(
                    !name.is_empty() && !self.pattern.trim().is_empty(),
                    Button::new(label),
                )
                .clicked()
            {
                let mut next = self.prefs.clone();
                next.profiles.insert(
                    name,
                    store::Profile {
                        directory: self
                            .scan
                            .as_ref()
                            .map(|s| s.directory.clone())
                            .unwrap_or_default(),
                        nfo: Some(self.batch.nfo),
                        prefix: self.prefix.clone(),
                        suffix: self.suffix.clone(),
                        pattern: self.pattern.clone(),
                        seq: self.seq,
                        first: self.first,
                        subtitles: self.subtitles,
                    },
                );
                self.persist(next);
                ui.close_menu()
            }
        });
        changed
    }
    pub fn metadata_controls(&mut self, ui: &mut Ui) {
        muted(ui,"Guarda tu clave de TMDB en el Administrador de credenciales. Sin clave, TVmaze permite buscar series.");
        ui.horizontal_wrapped(|ui| {
            ui.add(
                theme::input(&mut self.config.token)
                    .password(true)
                    .hint_text("Clave o token de TMDB"),
            );
            if theme::animated_button(ui, "Guardar clave", false).clicked() && !self.smoke {
                let key = self
                    .config
                    .token
                    .trim()
                    .trim_start_matches("Bearer ")
                    .trim()
                    .to_owned();
                match metadata::tmdb_token("store".into(), Some(key)) {
                    Ok(_) => {
                        self.config.token.clear();
                        self.config.notice = "Clave guardada".into();
                        self.config.loaded = true
                    }
                    Err(e) => self.config.notice = e,
                }
            }
            if theme::animated_button(ui, "Olvidar clave", false).clicked() && !self.smoke {
                match metadata::tmdb_token("forget".into(), None) {
                    Ok(_) => {
                        self.config.notice = "Clave eliminada".into();
                        self.config.loaded = false
                    }
                    Err(e) => self.config.notice = e,
                }
            }
        });
        if !self.config.notice.is_empty() {
            ui.label(&self.config.notice);
        }
    }
    pub fn settings_ui(&mut self, ui: &mut Ui) {
        if self.news {
            information(ui);
            return;
        }
        ui.spacing_mut().item_spacing.y = 14.;
        self.license.show(ui, self.smoke);

        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if cfg!(feature = "trial") {
                ui.label("Versión de prueba independiente. Actualizaciones desactivadas.");
                return;
            }
            let mut next=self.prefs.clone();
            self.updater.panel(ui,next.beta_updates,next.updates);
            let changed=theme::switch(ui,&mut next.updates,"Descargar al abrir e instalar al cerrar").changed();
            let channel=theme::switch(ui,&mut next.beta_updates,"Incluir versiones beta").changed();
            muted(ui,"Las betas permiten probar funciones antes de la próxima versión oficial. También recibirás las versiones oficiales.");
            if changed || channel {
                self.persist(next);
                self.updater.configure(self.prefs.beta_updates,self.prefs.updates && !self.smoke);
            }
        });
        self.appearance_panel(ui);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Biblioteca y renombrado");
            let mut next = self.prefs.clone();
            if theme::switch(
                ui,
                &mut next.prefer_list,
                "Abrir la biblioteca en vista de lista",
            )
            .changed()
            {
                self.list_view = next.prefer_list;
                self.persist(next);
            }
            let mut next = self.prefs.clone();
            if theme::switch(
                ui,
                &mut next.show_gaps,
                "Avisar de huecos entre capítulos al renombrar",
            )
            .changed()
            {
                self.persist(next);
            }
        });
        card().show(ui,|ui|{
 ui.set_width(ui.available_width());
 ui.heading("Exclusiones de metadatos");
 muted(ui,"Los nombres se aplican en todos los discos. Una ruta cubre también sus subcarpetas. Las fichas excluidas se gestionan solo en local.");
 ui.horizontal_wrapped(|ui|{
 ui.add(theme::input(&mut self.config.exclusion).hint_text("Nombre o ruta"));
 let mut add=theme::animated_button(ui,"Añadir",false).clicked();
 if theme::animated_button(ui,"Elegir carpeta",false).clicked(){if let Some(p)=rfd::FileDialog::new().pick_folder(){self.config.exclusion=p.display().to_string();add=true}}
 let value=self.config.exclusion.trim().to_string();
 if add&&!value.is_empty()&&!self.prefs.exclusions.iter().any(|s|s.eq_ignore_ascii_case(&value)){let mut next=self.prefs.clone();next.exclusions.push(value);self.persist(next);self.config.exclusion.clear();}
 });
 for (i,rule) in self.prefs.exclusions.clone().iter().enumerate(){
 ui.horizontal_wrapped(|ui|{
 if ui.small_button("Quitar").clicked(){let mut next=self.prefs.clone();next.exclusions.remove(i);self.persist(next)}
 ui.label(rule);
 });
 }
 });
    }
    pub fn ficha(&mut self, ui: &mut Ui, id: usize) {
        if ui.button("←   Volver a la colección").clicked() {
            self.current = None;
            return;
        }
        let w = &self.library_data.works[id];
        let key = store::key(w);
        let series = w.series;
        let local = self.library_data.local(w, &self.prefs);

        if local {
            muted(ui, "Solo local · Carpeta excluida");
        }
        if !self.edit.genre.is_empty() {
            ui.colored_label(palette().accent, &self.edit.genre);
        }
        if !self.edit.plot.is_empty() {
            ui.label(&self.edit.plot);
        }
        if !self.edit.cast.is_empty() {
            muted(ui, &self.edit.cast)
        }
        ui.collapsing("Archivos de la ficha", |ui| {
            if ui.button("Revisar NFO y cartel").clicked() {
                self.export(id, true)
            }
            if !series && ui.button("Organizar película en su carpeta").clicked() {
                self.export(id, false)
            }
        });
        let mut save = false;
        ui.horizontal_wrapped(|ui| {
            if !local && primary(ui, "Actualizar metadatos") {
                let input = self.edit.clone();
                self.start("Buscando ficha", move |_, _| {
                    let token = metadata::tmdb_token("load".into(), None).unwrap_or_default();
                    metadata::lookup(&input, series, &token).map(Event::Lookup)
                })
            }
            save = ui
                .add_enabled(
                    !self.edit.title.trim().is_empty(),
                    Button::new("Guardar ficha"),
                )
                .clicked();
            muted(ui, &self.edit.source);
        });
        ui.collapsing("Identificar o corregir ficha",|ui|{
 for (name,v) in [("Título",&mut self.edit.title),("Año",&mut self.edit.year),("ID de IMDb",&mut self.edit.imdb),("Género",&mut self.edit.genre),("Reparto",&mut self.edit.cast)]{
 ui.horizontal(|ui|{ui.add_sized([96.,30.],Label::new(name));if ui.text_edit_singleline(v).changed(){self.edit.source="Manual".into()}});
 }
 if ui.text_edit_multiline(&mut self.edit.plot).changed(){self.edit.source="Manual".into()}
 muted(ui,"El ID es opcional y tiene prioridad en la búsqueda. Para buscar por nombre, deja el ID vacío.");
 });
        if save && !self.smoke {
            if self.edit.source.is_empty() {
                self.edit.source = "Manual".into()
            }
            let Some(mut permit) = self.permit(1) else {
                return;
            };
            match store::db(&data()).and_then(|db| store::record(&db, &key, &self.edit)) {
                Ok(()) => {
                    permit.completed(1);
                    drop(permit);
                    self.license.invalidate();
                    self.library_data.info.insert(key, self.edit.clone());
                    self.library_data.reindex();
                    self.status = "Ficha guardada".into();
                    self.filter()
                }
                Err(e) => self.status = e.to_string(),
            }
        }
    }
    pub fn metadata_bar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            muted(
                ui,
                format!(
                    "{} de {} títulos",
                    self.visible.len(),
                    self.library_data.works.len()
                ),
            );
            if !self.visible.is_empty()
                && ui
                    .button("Actualizar metadatos")
                    .on_hover_text(
                        "Busca los títulos filtrados. Conserva fichas manuales y exclusiones.",
                    )
                    .clicked()
                && !self.smoke
            {
                let mut tasks = vec![];
                for &i in &self.visible {
                    let w = &self.library_data.works[i];
                    let id = store::key(w);
                    if self.library_data.local(w, &self.prefs) {
                        continue;
                    }
                    let m = self
                        .library_data
                        .info
                        .get(&id)
                        .cloned()
                        .unwrap_or_else(|| metadata::initial(&w.title));
                    if m.source != "Manual" {
                        tasks.push((id, w.series, m))
                    }
                }
                let Some(mut permit) = self.permit(tasks.len()) else {
                    return;
                };
                self.start("Actualizando metadatos", move |tx, stop| {
                    let token = metadata::tmdb_token("load".into(), None).unwrap_or_default();
                    let db = store::db(&data()).map_err(|e| e.to_string())?;
                    let n = tasks.len();
                    let mut ok = 0;
                    for (i, (id, series, m)) in tasks.into_iter().enumerate() {
                        if stop.load(Ordering::Relaxed) {
                            break;
                        }
                        let _ = tx.send(Event::Progress(i, n));
                        if let Ok(info) = metadata::lookup(&m, series, &token) {
                            store::record(&db, &id, &info).map_err(|e| e.to_string())?;
                            ok += 1;
                            permit.completed(ok);
                        }
                        if n > 1 {
                            std::thread::sleep(Duration::from_millis(550))
                        }
                    }
                    Ok(Event::Imported(
                        ok,
                        n - ok,
                        store::load(&db).map_err(|e| e.to_string())?,
                    ))
                })
            }
        });
    }
}

fn information(ui: &mut Ui) {
    const REPO: &str = "https://github.com/amdarien/GestorMedia";
    let link = |ui: &mut Ui, label: &str, url: &str, accent: bool| {
        let button = theme::animated_button(ui, label, accent).on_hover_text(url);
        if button.clicked() {
            ui.ctx().open_url(OpenUrl::new_tab(url));
        }
    };
    ui.spacing_mut().item_spacing.y = 12.;
    card().show(ui,|ui|{
        ui.set_width(ui.available_width());
        ui.horizontal_wrapped(|ui|{
            ui.heading(RichText::new("GestorMedia").size(22.).strong());
            ui.colored_label(palette().accent,concat!("Versión ",env!("CARGO_PKG_VERSION")));
        });
        ui.label("Organiza tus películas y series, encuentra duplicados y renombra capítulos junto con sus subtítulos. Puedes revisar los cambios antes de aplicarlos.");
        ui.horizontal_wrapped(|ui|{
            link(ui,"Últimas notas y cambios","https://github.com/amdarien/GestorMedia/blob/main/CHANGELOG.md",true);
            link(ui,"Versiones anteriores","https://github.com/amdarien/GestorMedia/releases",false);
        });
    });
    card().show(ui,|ui|{
        ui.set_width(ui.available_width());
        ui.heading("FluxAir-Software");
        ui.label("Creamos GestorMedia para que sea más fácil mantener en orden una colección de vídeos, incluso cuando está repartida entre varios discos.");
        muted(ui,"También desarrollamos aplicaciones para negocios y comunidades de jugadores.");
        ui.horizontal_wrapped(|ui|{
            link(ui,"Conoce FluxAir","https://fluxair.pages.dev/#empresa",false);
            link(ui,"Ver repositorio",REPO,false);
        });
    });
    card().show(ui,|ui|{
        ui.set_width(ui.available_width());
        ui.heading("¿Te resulta útil GestorMedia?");
        ui.label("Una estrella ayuda a que más personas descubran el proyecto. Abre GitHub y pulsa Star en la parte superior del repositorio.");
        link(ui,"Dejar una estrella en GitHub",REPO,true);
    });
}
