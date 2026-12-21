use super::*;
use fluxair_update::{Installer, Release};
#[derive(Default)]
pub struct Updates {
    release: Option<Release>,
    installer: Option<Installer>,
    status: String,
    check: Option<mpsc::Receiver<Result<Option<Release>, String>>>,
    download: Option<mpsc::Receiver<Result<Installer, String>>>,
    bytes: Option<mpsc::Receiver<(u64, Option<u64>)>>,
    progress: (u64, Option<u64>),
    open: bool,
    automatic: bool,
    cancel: Arc<AtomicBool>,
}
impl Updates {
    pub fn configure(&mut self, beta: bool, enabled: bool) {
        *self = Self::default();
        if enabled {
            self.check(beta, true)
        }
    }
    pub fn finish(&mut self) {
        if self.automatic {
            if let Some(f) = self.installer.take() {
                if f.install_on_exit().is_err() {
                    f.discard()
                }
            }
        }
    }
    pub fn indicator(&mut self, ui: &mut Ui) {
        if self.download.is_some() {
            let (n, total) = self.progress;
            let text = match total {
                Some(t) if t > 0 => format!("Descargando · {} %", n * 100 / t),
                _ => format!("Descargando · {}", bytes(n)),
            };
            if ui.button(text).clicked() {
                self.open = true;
            }
        } else if self.installer.is_some()
            && ui
                .button(if self.automatic {
                    "Actualizar al cerrar"
                } else {
                    "Actualización lista"
                })
                .clicked()
        {
            self.open = true;
        }
    }
    pub fn check(&mut self, beta: bool, automatic: bool) {
        self.check_version(env!("CARGO_PKG_VERSION"), beta, automatic)
    }
    fn check_version(&mut self, current: &'static str, beta: bool, automatic: bool) {
        if self.check.is_some() || self.download.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.automatic = automatic;
        self.check = Some(rx);
        self.status = "Buscando actualizaciones…".into();
        std::thread::spawn(move || {
            let result = fluxair_update::available_in(current, beta)
                .map_err(|_| "No se pudo verificar el catálogo. Revisa tu conexión.".to_string());
            let _ = tx.send(result);
        });
    }
    fn download(&mut self) {
        let Some(r) = self.release.clone() else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        let (events, progress) = mpsc::channel();
        self.bytes = Some(progress);
        self.download = Some(rx);
        self.progress = (0, None);
        self.cancel = Arc::default();
        let cancel = self.cancel.clone();
        self.status = "Descargando y verificando el instalador…".into();
        std::thread::spawn(move || {
            let result = r.download(|n, total| {
                !cancel.load(Ordering::Relaxed) && events.send((n, total)).is_ok()
            });
            if cancel.load(Ordering::Relaxed) {
                if let Ok(f) = result {
                    f.discard()
                }
                let _ = tx.send(Err("Descarga cancelada".into()));
            } else if let Err(mpsc::SendError(Ok(f))) =
                tx.send(result.map_err(|_| {
                    "La descarga o su verificación falló. Puedes reintentarlo.".into()
                }))
            {
                f.discard()
            }
        });
    }
    pub fn panel(&mut self, ui: &mut Ui, beta: bool, auto: bool) {
        ui.strong(if beta {
            "Actualizaciones · Oficiales y betas"
        } else {
            "Actualizaciones · Solo oficiales"
        });
        muted(
            ui,
            format!(
                "Versión {} {}   ·   {}",
                env!("CARGO_PKG_VERSION"),
                if fluxair_update::official(env!("CARGO_PKG_VERSION")) {
                    "oficial"
                } else {
                    "beta"
                },
                if self.status.is_empty() {
                    "Sin comprobar"
                } else {
                    &self.status
                }
            ),
        );
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.check.is_none() && self.download.is_none(),
                    Button::new("Buscar actualizaciones"),
                )
                .clicked()
            {
                self.check(beta, auto)
            }
            if self.release.is_some() && ui.button("Ver actualización").clicked() {
                self.open = true
            }
        });
    }
    pub fn tick(&mut self, ctx: &Context, busy: bool, motion: bool) {
        if self.check.is_some() || self.download.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100))
        }
        if let Some(rx) = &self.check {
            match rx.try_recv() {
                Ok(Ok(next)) => {
                    if next.as_ref().map(|v| &v.version)
                        != self.release.as_ref().map(|v| &v.version)
                    {
                        if let Some(f) = self.installer.take() {
                            f.discard()
                        }
                    }
                    self.release = next;
                    self.open = self.release.is_some() && !self.automatic;
                    self.status = if self.release.is_some() {
                        "Nueva versión disponible"
                    } else {
                        "Estás al día"
                    }
                    .into();
                    self.check = None;
                    if self.automatic && self.release.is_some() && self.installer.is_none() {
                        self.download()
                    }
                }
                Ok(Err(e)) => {
                    self.status = e;
                    self.check = None
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = "Consulta interrumpida".into();
                    self.check = None
                }
                _ => {}
            }
        }
        if let Some(rx) = &self.bytes {
            for progress in rx.try_iter() {
                self.progress = progress
            }
        }
        if let Some(rx) = &self.download {
            match rx.try_recv() {
                Ok(result) => {
                    self.download = None;
                    self.bytes = None;
                    match result {
                        Ok(f) => {
                            self.installer = Some(f);
                            self.status = if self.automatic {
                                "Descarga verificada. Se instalará al cerrar GestorMedia."
                            } else {
                                "Instalador verificado"
                            }
                            .into()
                        }
                        Err(e) => self.status = e,
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = "Descarga interrumpida".into();
                    self.download = None
                }
                _ => {}
            }
        }
        if self.open && !busy && self.check.is_none() {
            let response = Modal::new(Id::new("update")).show(ctx, |ui| {
                ui.set_width(355.);
                ui.heading(format!(
                    "GestorMedia {}",
                    self.release.as_ref().map_or("", |r| &r.version)
                ));
                if let Some(r) = &self.release {
                    ui.strong(if fluxair_update::official(&r.version) {
                        "Versión oficial"
                    } else {
                        "Versión beta · En pruebas"
                    });
                }
                ui.label(&self.status);
                if self.download.is_some() {
                    let (n, t) = self.progress;
                    if let Some(total) = t.filter(|v| *v > 0) {
                        ui.add(ProgressBar::new(n as f32 / total as f32).show_percentage());
                    } else {
                        if motion {
                            ui.spinner();
                        }
                    }
                    ui.label(bytes(n));
                    if ui.button("Seguir en segundo plano").clicked() {
                        self.open = false;
                    }
                    if ui.button("Cancelar descarga").clicked() {
                        self.cancel.store(true, Ordering::Relaxed)
                    }
                } else {
                    ui.horizontal(|ui| {
                        if ui
                            .button(if self.automatic {
                                "Seguir trabajando"
                            } else {
                                "Más tarde"
                            })
                            .clicked()
                        {
                            self.open = false
                        }
                        if self.automatic
                            && self.installer.is_some()
                            && ui.button("Posponer").clicked()
                        {
                            self.automatic = false;
                            self.status = "Instalación aplazada".into();
                            self.open = false;
                        }
                        if self.installer.is_some() {
                            if primary(ui, "Instalar ahora") {
                                let f = self.installer.take().unwrap();
                                if f.launch().is_ok() {
                                    self.open = false;
                                    ctx.send_viewport_cmd(ViewportCommand::Close)
                                } else {
                                    f.discard();
                                    self.status = "No se pudo iniciar el instalador".into()
                                }
                            }
                        } else if primary(ui, "Descargar") {
                            self.download()
                        }
                    });
                }
            });
            if response.should_close() && self.download.is_none() {
                self.open = false
            }
        }
    }
}
impl Drop for Updates {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Some(f) = self.installer.take() {
            f.discard()
        }
    }
}

#[test]
fn update_preferences_are_backward_compatible() {
    let old: store::Settings = serde_json::from_str(r#"{"updates":false}"#).unwrap();
    assert!(!old.updates && !old.beta_updates);
    let mut prefs = store::Settings::default();
    assert!(prefs.updates && !prefs.beta_updates);
    prefs.beta_updates = true;
    let saved: store::Settings =
        serde_json::from_str(&serde_json::to_string(&prefs).unwrap()).unwrap();
    assert!(saved.beta_updates && saved.updates);
}
#[test]
fn automatic_download_from_published_catalog() {
    if std::env::var_os("GM_TEST_DOWNLOAD").is_none() {
        return;
    }
    let ctx = Context::default();
    for beta in [false, true] {
        let mut u = Updates::default();
        u.check_version("2.2.0", beta, true);
        let start = Instant::now();
        while u.check.is_some() || u.download.is_some() {
            let _ = ctx.run(Default::default(), |ctx| u.tick(ctx, false, false));
            assert!(start.elapsed() < Duration::from_secs(320));
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(
            u.automatic && !u.open && u.installer.is_some(),
            "{}",
            u.status
        );
        let version = &u.release.as_ref().unwrap().version;
        println!("Canal beta {beta} · {version} · {} bytes", u.progress.0);
        assert!(u.progress.0 > 0);
        u.configure(false, false);
        assert!(u.installer.is_none() && !u.automatic);
    }
}
