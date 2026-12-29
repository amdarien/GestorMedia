use super::*;
#[path = "rename_groups.rs"]
pub(super) mod groups;
use groups::Groups;
use renamer::PreviewStatus::*;
const SERIES: &str = "{nombre} S{temp:02}E{cap:02}.{ext}";
const MOVIE: &str = "{nombre} ({año}).{ext}";
#[derive(Default)]
pub struct Live {
    pending: Option<mpsc::Receiver<Result<Event, String>>>,
    due: Option<Instant>,
    pub failed: bool,
    relink: bool,
    groups: Groups,
    owner: Vec<usize>,
    edit: Option<usize>,
    custom: bool,
    stale: bool,
}
impl Live {
    pub fn index(&mut self, req: &RenamePreviewRequest, p: &RenamePreviewResult) {
        self.groups.index(req, p);
        let mut next = 0;
        self.owner = req
            .items
            .iter()
            .map(|i| {
                if i.companion_suffix.is_none() {
                    next += 1;
                }
                next - 1
            })
            .collect();
    }
}
fn success() -> Color32 {
    palette().ok
}
fn mono(t: impl Into<String>, color: Color32) -> RichText {
    RichText::new(t).monospace().size(12.).color(color)
}
fn label(t: impl Into<String>) -> RichText {
    RichText::new(t).font(FontId::new(12., FontFamily::Name("label".into())))
}
fn panel(fill: Color32, r: u8, pad: i8) -> Frame {
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1_f32, palette().line.gamma_multiply(0.65)))
        .corner_radius(r)
        .inner_margin(pad)
}
fn flow(ui: &mut Ui, stacked: bool, draw: impl FnOnce(&mut Ui)) {
    if stacked {
        ui.vertical(draw);
    } else {
        ui.horizontal(draw);
    }
}
fn field(ui: &mut Ui, name: &str, s: &mut String, w: f32, tint: Color32) -> bool {
    ui.vertical(|ui| {
        ui.set_width(w);
        ui.spacing_mut().item_spacing.y = 6.;
        ui.label(label(name));
        panel(palette().deep, 9, 0)
            .show(ui, |ui| {
                ui.add(
                    TextEdit::singleline(s)
                        .id(if name == "Plantilla de salida" {
                            Id::new("rename-template")
                        } else {
                            Id::new("rename-title")
                        })
                        .frame(false)
                        .font(FontId::monospace(14.))
                        .text_color(tint)
                        .margin(Margin::symmetric(12, 9))
                        .desired_width((w - 26.).max(30.)),
                )
                .changed()
            })
            .inner
    })
    .inner
}
fn action(ui: &mut Ui, text: &str, strong: bool, enabled: bool) -> bool {
    let p = palette();
    let ink = if strong { p.on } else { p.dim };
    if text.starts_with("Revisar (") && enabled {
        let (rect, res) = ui.allocate_exact_size(vec2(150., 38.), Sense::click());
        let rect = rect.translate(theme::magnetic(ui, &res, ui.style().animation_time > 0.));
        let pen = ui.painter();
        pen.rect_filled(rect, 10., p.accent);
        if res.has_focus() {
            pen.rect_stroke(
                rect.expand(2.),
                11.,
                Stroke::new(1.5_f32, p.text),
                StrokeKind::Outside,
            );
        }
        let c = rect.left_center() + vec2(21., 0.);
        pen.circle_stroke(c, 7., Stroke::new(1.5_f32, ink));
        pen.text(
            c,
            Align2::CENTER_CENTER,
            "!",
            FontId::proportional(13.),
            ink,
        );
        pen.text(
            rect.center() + vec2(10., 0.),
            Align2::CENTER_CENTER,
            text,
            FontId::new(14., FontFamily::Name("button".into())),
            ink,
        );
        res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
        return res.on_hover_cursor(CursorIcon::PointingHand).clicked();
    }
    let b = Button::new(RichText::new(format!("        {text}")).color(ink))
        .min_size(vec2(0., 38.))
        .corner_radius(10)
        .fill(if strong {
            p.accent
        } else {
            p.selected.gamma_multiply(0.72)
        })
        .stroke(Stroke::new(1_f32, p.accent.gamma_multiply(0.28)));
    let res = ui.add_enabled(enabled, b);
    let c = res.rect.left_center() + vec2(19., 0.);
    let stroke = Stroke::new(
        1.5_f32,
        if enabled {
            ink
        } else {
            ink.gamma_multiply(0.5)
        },
    );
    let pen = ui.painter();
    if strong {
        pen.circle_stroke(c, 7., stroke);
        pen.add(Shape::line(
            vec![c + vec2(-3., 0.), c + vec2(-1., 2.5), c + vec2(4., -3.)],
            stroke,
        ));
    } else {
        pen.add(Shape::line(
            vec![c + vec2(-2., -7.), c + vec2(-7., -2.), c + vec2(-2., 3.)],
            stroke,
        ));
        pen.add(Shape::line(
            vec![
                c + vec2(-7., -2.),
                c + vec2(2., -2.),
                c + vec2(6., 1.),
                c + vec2(6., 5.),
            ],
            stroke,
        ));
    }
    res.clicked()
}
impl Desktop {
    pub(super) fn preview_tick(&mut self, ctx: &Context, changed: bool) {
        if changed {
            self.live.due = Some(Instant::now() + Duration::from_millis(160));
            self.live.stale = self.live.pending.is_some();
            self.live.failed = false;
            self.batch.error.clear();
            self.batch.only_conflicts = false;
            self.batch.notes.clear();
            self.preview = None;
        }
        if self.rx.is_some() || self.scan.is_none() || self.confirm.is_some() {
            return;
        }
        if let Some(rx) = &self.live.pending {
            let result = match rx.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(40));
                    return;
                }
                Err(_) => Err("No se pudo calcular la vista previa.".to_owned()),
            };
            self.live.pending = None;
            if !self.live.stale {
                match result {
                    Ok(Event::Preview(req, p, n, notes, loose)) => {
                        self.batch.notes = notes;
                        self.batch.loose = loose;
                        self.live.index(&req, &p);
                        if self.smoke && std::env::var_os("GESTORMEDIA_GROUP_TEST").is_some() {
                            self.live.groups.expanded.insert(0);
                            self.live.groups.rebuild(&p);
                            if !n.is_empty() && std::env::var_os("GESTORMEDIA_NFO_TEST").is_some() {
                                self.live.groups.show();
                            }
                        }
                        self.batch.preview(&p);
                        self.batch.unmatched = n;
                        self.preview = Some((req, p));
                    }
                    Err(e) => {
                        self.batch.error = e;
                        self.live.failed = true;
                    }
                    _ => unreachable!(),
                }
            }
            self.live.stale = false;
            ctx.request_repaint();
        }
        if self.live.failed || self.preview.is_some() {
            return;
        }
        if let Some(due) = self.live.due {
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                ctx.request_repaint_after(wait);
                return;
            }
            self.live.due = None;
        }
        let scan = self.scan.as_ref().unwrap();
        if scan.files.is_empty() {
            return;
        }
        if self.pattern.trim().is_empty()
            || self.title.trim().is_empty()
            || self
                .corrections
                .iter()
                .zip(&self.selected)
                .any(|(v, on)| *on && !v.is_empty() && v.parse::<u32>().is_err())
        {
            self.batch.error =
                "Revisa el nombre base, la plantilla y los números de capítulo.".into();
            self.live.failed = true;
            ctx.request_repaint();
            return;
        }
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
        for (i, item) in req.items.iter_mut().enumerate() {
            item.episode_override = self.corrections[i].parse().ok();
            let name = self.batch.names[i].trim();
            if !name.is_empty() {
                item.name_override = Some(name.to_owned());
            }
        }
        let dir = scan.directory.clone();
        let links = self.live.groups.links.clone();
        let write_notes = self.prefs.write_gaps
            && (self.seq
                || req.items.iter().all(|i| {
                    !i.enabled || i.detected_episode.is_some() || i.episode_override.is_some()
                }));
        if self.recursive_scan() {
            seasons::prepare(&mut req, scan, self.seq);
        }
        let (nfo, subs, recover) = (
            self.batch.nfo,
            self.subtitles || (self.smoke && std::env::var_os("GESTORMEDIA_GROUP_TEST").is_some()),
            self.batch.recover,
        );
        let (tx, rx) = mpsc::channel();
        self.live.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = model::companions_with_links(&mut req, dir, nfo, subs, recover, &links)
                .map(|n| {
                    let p = renamer::build_preview(&req);
                    let notes = if write_notes {
                        gestormedia_core::history::missing_notes(&req, &p)
                    } else {
                        vec![]
                    };
                    let loose = if subs { 0 } else { model::loose_subtitles(&p) };
                    Event::Preview(Box::new(req), p, n, notes, loose)
                });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }
    fn options(&mut self, ui: &mut Ui) -> bool {
        let mut changed = false;
        ui.set_max_width(324.);
        ui.strong("Archivos asociados");
        changed |= theme::check(ui, &mut self.batch.nfo, "NFO").changed();
        if self.batch.nfo {
            changed |= theme::check(
                ui,
                &mut self.batch.recover,
                "Recuperar NFO por temporada y capítulo",
            )
            .changed();
        }
        changed |= theme::check(ui, &mut self.subtitles, "Subtítulos").changed();
        ui.separator();
        ui.strong("Numeración y formato");
        let mut write = self.prefs.write_gaps;
        if theme::check(ui, &mut write, "Crear TXT de capítulos faltantes")
            .on_hover_text(
                "Solo huecos internos de cada temporada. Nunca reemplaza un TXT existente.",
            )
            .changed()
        {
            let mut prefs = self.prefs.clone();
            prefs.write_gaps = write;
            self.persist(prefs);
            changed = true;
        }
        ui.horizontal(|ui| {
            changed |= theme::check(ui, &mut self.seq, "Secuencial").changed();
            if self.seq {
                ui.label("Desde");
                changed |= ui
                    .add(DragValue::new(&mut self.first).range(1..=99999))
                    .changed();
            }
        });
        for (name, s) in [("Prefijo", &mut self.prefix), ("Sufijo", &mut self.suffix)] {
            ui.horizontal(|ui| {
                ui.label(name);
                changed |= ui
                    .add(TextEdit::singleline(s).desired_width(180.))
                    .changed();
            });
        }
        ui.horizontal_wrapped(|ui| {
            for (name, tok) in [
                ("Temp", "{temp:02}"),
                ("Cap", "{cap:02}"),
                ("Cap 000", "{cap:03}"),
                ("Original", "{orig}"),
                ("Vaciar", ""),
            ] {
                if ui.button(name).clicked() {
                    if tok.is_empty() {
                        self.pattern.clear()
                    } else {
                        self.pattern.push_str(tok)
                    }
                    changed = true;
                }
            }
        });
        if !self.selected.is_empty() {
            ui.separator();
            ui.strong("Selección");
            ui.horizontal(|ui| {
                if ui.button("Todos").clicked() {
                    self.selected.fill(true);
                    changed = true;
                }
                if ui.button("Ninguno").clicked() {
                    self.selected.fill(false);
                    changed = true;
                }
                if ui.button("Invertir").clicked() {
                    for v in &mut self.selected {
                        *v = !*v;
                    }
                    changed = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Primeros");
                ui.add(DragValue::new(&mut self.batch.limit).range(1..=self.selected.len()));
                if ui.button("Seleccionar").clicked() {
                    for (i, v) in self.selected.iter_mut().enumerate() {
                        *v = i < self.batch.limit;
                    }
                    changed = true;
                }
            });
            if ui.button("Restablecer correcciones").clicked() {
                self.corrections.fill(String::new());
                self.batch.names.fill(String::new());
                changed = true;
            }
        }
        changed
    }
    fn rules(&mut self, ui: &mut Ui) -> bool {
        let p = palette();
        let mut changed = false;
        let small = ui.available_width() < 790.;
        panel(
            p.card.gamma_multiply(p.opacity),
            16,
            if small { 12 } else { 20 },
        )
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = vec2(8., 16.);
            flow(ui, small, |ui| {
                ui.spacing_mut().item_spacing.y = 8.;
                panel(p.deep, 10, 4).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.;
                        ui.spacing_mut().button_padding.x = if small { 7. } else { 14. };
                        let mode = if self.live.custom {
                            2
                        } else if self.pattern == SERIES {
                            0
                        } else if self.pattern == MOVIE {
                            1
                        } else {
                            2
                        };
                        for (i, text) in ["Serie (SxxExx)", "Película (Año)", "Personalizado"]
                            .iter()
                            .enumerate()
                        {
                            let active = mode == i;
                            if ui
                                .add(
                                    Button::new(
                                        RichText::new(*text)
                                            .size(if small { 12. } else { 14. })
                                            .color(if active { p.accent } else { p.dim }),
                                    )
                                    .corner_radius(6)
                                    .fill(if active {
                                        p.selected
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .stroke(Stroke::NONE),
                                )
                                .clicked()
                            {
                                self.live.custom = i == 2;
                                if i != 2 {
                                    self.pattern = if i == 0 { SERIES } else { MOVIE }.into();
                                    self.prefix.clear();
                                    self.suffix.clear();
                                    self.seq = false;
                                    self.first = 1;
                                    self.config.profile.clear();
                                    changed = true;
                                } else {
                                    ui.memory_mut(|m| m.request_focus(Id::new("rename-template")));
                                }
                            }
                        }
                    });
                });
                if !small && ui.available_width() > 335. {
                    ui.add_space(ui.available_width() - 301.);
                }
                ui.horizontal_wrapped(|ui| {
                    let profile = if self.config.profile.is_empty() {
                        if self.pattern == SERIES {
                            "Series TV"
                        } else if self.pattern == MOVIE {
                            "Cine"
                        } else {
                            "Personalizado"
                        }
                    } else {
                        self.config.profile.as_str()
                    };
                    let title = format!("Perfil: {}", profile.chars().take(16).collect::<String>());
                    ui.scope(|ui| {
                        ui.spacing_mut().interact_size.y = 28.;
                        ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(16);
                        ui.menu_button(label(title), |ui| {
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 5.;
                                if self.profiles(ui) {
                                    self.live.custom = false;
                                    changed = true;
                                }
                            });
                        });
                    });
                    if self.prefs.show_gaps
                        && self.pattern != MOVIE
                        && self.scan.as_ref().is_some_and(|s| !s.files.is_empty())
                    {
                        let (t, c) = if self.gaps.is_empty() {
                            ("Sin huecos de numeración".to_owned(), success())
                        } else {
                            ("Revisar numeración".to_owned(), p.warning)
                        };
                        let (r, _) = ui.allocate_exact_size(vec2(16., 16.), Sense::hover());
                        let center = r.center();
                        let st = Stroke::new(1.5_f32, c);
                        ui.painter().circle_stroke(center, 7., st);
                        if self.gaps.is_empty() {
                            ui.painter().add(Shape::line(
                                vec![
                                    center + vec2(-3., 0.),
                                    center + vec2(-1., 2.),
                                    center + vec2(3., -2.),
                                ],
                                st,
                            ));
                            ui.label(label(t).color(c));
                        } else {
                            ui.painter()
                                .line_segment([center - vec2(0., 3.5), center + vec2(0., 0.5)], st);
                            ui.painter().circle_filled(center + vec2(0., 3.2), 1., c);
                            ui.label(label(t).color(c))
                                .on_hover_text(format!("Faltan capítulos. {}", self.gaps));
                        }
                    }
                });
            });
            let w = ui.available_width();
            let stacked = w < 705.;
            let first = if stacked { w } else { w * 7. / 12. - 7. };
            flow(ui, stacked, |ui| {
                ui.spacing_mut().item_spacing = vec2(16., 10.);
                changed |= field(
                    ui,
                    "Plantilla de salida",
                    &mut self.pattern,
                    first,
                    p.accent,
                );
                ui.horizontal_top(|ui| {
                    let season = if stacked { 104. } else { w / 6. - 13. };
                    changed |= field(
                        ui,
                        "Nombre base",
                        &mut self.title,
                        if stacked {
                            w - season - 17.
                        } else {
                            w - first - season - 33.
                        },
                        p.text,
                    );
                    ui.vertical(|ui| {
                        ui.set_width(season);
                        ui.spacing_mut().item_spacing.y = 6.;
                        if self.recursive_scan() {
                            ui.label(label("Temporada"));
                            ui.add_sized(
                                [season - 2., 36.],
                                Label::new(RichText::new("Por carpeta").color(p.accent)),
                            );
                            return;
                        }
                        ui.label(label("Temporada"))
                            .on_hover_text("Si hay varias temporadas se conservan las detectadas.");
                        panel(p.deep, 9, 0).show(ui, |ui| {
                            ui.spacing_mut().button_padding.x = 12.;
                            ui.visuals_mut().widgets.inactive.weak_bg_fill = p.deep;
                            ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
                            changed |= ui
                                .add_sized(
                                    [season - 2., 36.],
                                    DragValue::new(&mut self.season).range(0..=999),
                                )
                                .changed();
                        });
                    });
                });
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.y = 6.;
                ui.spacing_mut().interact_size.y = 26.;
                ui.label(label("Tokens rápidos:").color(p.dim));
                for token in [
                    "{nombre}",
                    "S{temp:02}E{cap:02}",
                    "{año}",
                    "{calidad}",
                    ".{ext}",
                ] {
                    if ui
                        .add(
                            Button::new(mono(format!("+ {token}"), p.text))
                                .corner_radius(16)
                                .fill(p.high)
                                .stroke(Stroke::new(1_f32, p.line.gamma_multiply(0.65))),
                        )
                        .clicked()
                    {
                        if token == ".{ext}" && self.pattern.ends_with(token) {
                            continue;
                        }
                        let pos = if token == ".{ext}" {
                            self.pattern.len()
                        } else {
                            self.pattern
                                .strip_suffix(".{ext}")
                                .unwrap_or(&self.pattern)
                                .len()
                        };
                        let space = pos > 0
                            && !self.pattern[..pos].ends_with([' ', '.', '-', '_'])
                            && token != ".{ext}";
                        self.pattern
                            .insert_str(pos, &format!("{}{token}", if space { " " } else { "" }));
                        changed = true;
                        self.live.custom = true;
                    }
                }
                ui.menu_button(label("Opciones"), |ui| {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 5.;
                        changed |= self.options(ui);
                    });
                });
                if !self.batch.children.is_empty(){
                    let mut selected=None;
                    ui.menu_button(label(format!("Subcarpetas ({})",self.batch.children.len())),|ui|{
                        ui.set_width(310.);
                        ui.strong("Carpetas de la serie");
                        muted(ui,"Las temporadas detectadas ya están incluidas. Pulsa una carpeta para abrirla por separado.");
                        ScrollArea::vertical().max_height(185.).show(ui,|ui|{
                            for (path,included) in &self.batch.children{
                                let title=path.file_name().unwrap_or_default().to_string_lossy();
                                if ui.selectable_label(*included,title.as_ref()).clicked(){
                                    selected=Some(path.clone());ui.close_menu();
                                }
                            }
                        });
                        if ui.button("Elegir varias carpetas…").clicked(){ui.close_menu(); self.pick_seasons();}
                    });
                    if let Some(path)=selected{self.open_seasons(vec![path]);}
                }else if self.scan.is_some() && ui.button(label("Varias carpetas")).clicked(){self.pick_seasons();}
            });
        });
        changed
    }
    pub fn error_dialog(&mut self, ctx: &Context) {
        let Some(i) = self.batch.divert else { return };
        let Some((req, preview)) = &self.preview else {
            self.batch.divert = None;
            return;
        };
        if !self.batch.conflicts.contains(&i)
            || self.rx.is_some()
            || self.tab != 2
            || self.confirm.is_some()
        {
            self.batch.divert = None;
            return;
        }
        let item = req.items[i].clone();
        let video = item.companion_suffix.is_none().then(|| self.live.owner[i]);
        let mut go = false;
        let mut cancel = false;
        let response = Modal::new(Id::new("send-error")).show(ctx, |ui| {
            ui.set_max_width(410.);
            ui.heading("Mover a la carpeta Error");
            ui.label("Se moverá solo este archivo. Podrás deshacerlo desde Historial.");
            ui.monospace(&item.source_path);
            ui.monospace(format!("→ Error\\{}", preview.items[i].source_name));
            ui.horizontal(|ui| {
                cancel = ui.button("Cancelar").clicked();
                go = primary(ui, "Mover a Error");
            });
        });
        if response.should_close() || go || cancel {
            self.batch.divert = None;
        }
        if go {
            let Some(mut permit) = self.permit(1) else {
                return;
            };
            self.mutating = true;
            self.start("Moviendo a Error", move |_, _| {
                let mut db = Store::for_command(&data()).map_err(|e| e.to_string())?;
                let dest = db.to_error(&item).map_err(|e| e.to_string())?;
                permit.completed(1);
                let update = store::db(&data())
                    .and_then(|mut db| store::moved(&mut db, &[(item.source_path, dest)]));
                let msg = if update.is_ok() {
                    "Archivo movido a Error. Puedes deshacerlo desde Historial."
                } else {
                    "Archivo movido a Error. Vuelve a analizar la biblioteca."
                };
                Ok(Event::Diverted(video, msg.into(), update.ok()))
            });
        }
    }
    fn table(&mut self, ui: &mut Ui) {
        let p = palette();
        let w = ui.available_width() - 2.;
        let small = w < 630.;
        let pad = if small { 8. } else { 16. };
        let a = if small { 75. } else { 96. };
        let status = if small { 98. } else { 110. };
        let mid = (w + a - status) / 2.;
        let row_h = if p.compact { 34. } else { 41. };
        let text = |pen: &Painter, x: f32, y: f32, s: &str, c: Color32| {
            pen.text(
                pos2(x, y),
                Align2::LEFT_CENTER,
                s,
                FontId::monospace(12.),
                c,
            );
        };
        let outer = panel(p.card.gamma_multiply(p.opacity), 16, 0);
        outer.show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (head, _) = ui.allocate_exact_size(vec2(w, 41.), Sense::hover());
            let pen = ui.painter();
            pen.rect_filled(
                head,
                CornerRadius {
                    nw: 15,
                    ne: 15,
                    sw: 0,
                    se: 0,
                },
                p.deep.gamma_multiply(0.75),
            );
            for (offset, caption) in [
                (pad + 34., "EP."),
                (a, "NOMBRE ACTUAL"),
                (mid + 20., "NUEVO NOMBRE"),
                (w - pad - 50., "ESTADO"),
            ] {
                pen.text(
                    pos2(head.left() + offset, head.center().y),
                    Align2::LEFT_CENTER,
                    caption,
                    FontId::new(12., FontFamily::Name("label".into())),
                    p.dim,
                );
            }
            let Some((_, preview)) = &self.preview else {
                let (r, _) = ui.allocate_exact_size(vec2(w, 92.), Sense::hover());
                if self.scan.as_ref().is_none_or(|s| s.files.is_empty()) {
                    let b = Rect::from_center_size(r.center() - vec2(82., 0.), vec2(156., 36.));
                    if ui
                        .put(b, Button::new("Elegir carpeta"))
                        .on_hover_text("También puedes arrastrar vídeos o una carpeta")
                        .clicked()
                    {
                        self.pick_batch();
                    }
                    if ui
                        .put(b.translate(vec2(164., 0.)), Button::new("Varias carpetas"))
                        .clicked()
                    {
                        self.pick_seasons();
                    }
                } else {
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        if self.live.failed {
                            "Revisa las opciones del lote"
                        } else {
                            "Calculando vista previa…"
                        },
                        FontId::proportional(14.),
                        p.dim,
                    );
                }
                return;
            };
            let len = if self.batch.only_conflicts {
                self.batch.conflicts.len()
            } else {
                self.live.groups.rows.len()
            };
            let mut toggle = None;
            if ui.ctx().screen_rect().width() < 1024. || ui.ctx().screen_rect().height() < 610. {
                ui.set_min_height(41. + row_h * len.min(8) as f32);
            }
            let max = ui
                .available_height()
                .max(if small { row_h * 8. } else { 150. })
                .min(ui.ctx().screen_rect().height().max(200.));
            let mut rows = ScrollArea::vertical().id_salt("live-rows");
            if std::mem::take(&mut self.batch.scroll_top) {
                rows = rows.vertical_scroll_offset(0.);
            }
            rows.max_height(max).auto_shrink([false, true]).show_rows(
                ui,
                row_h,
                len,
                |ui, range| {
                    for row in range {
                        if !self.batch.only_conflicts {
                            if let Some(title) = self.live.groups.headings.get(&row) {
                                let (r, res) = ui.allocate_exact_size(
                                    vec2(ui.available_width(), row_h),
                                    Sense::hover(),
                                );
                                let pen = ui.painter();
                                pen.rect_filled(r, 0., p.selected);
                                theme::icon(
                                    pen,
                                    0,
                                    r.left_center() + vec2(22., 0.),
                                    Stroke::new(1.5_f32, p.accent),
                                );
                                theme::line(
                                    pen,
                                    r.left_center() + vec2(42., 0.),
                                    Align2::LEFT_CENTER,
                                    title,
                                    FontId::proportional(14.),
                                    p.accent,
                                    r.width() - 52.,
                                );
                                res.on_hover_text(title);
                                continue;
                            }
                        }
                        let i = if self.batch.only_conflicts {
                            self.batch.conflicts[row]
                        } else {
                            self.live.groups.rows[row]
                        };
                        let owner = self.live.owner[i];
                        let start = self.live.groups.starts[owner];
                        let count = self.live.groups.starts[owner + 1] - start - 1;
                        let child = i != start;
                        let grouped = !child && count > 0 && !self.batch.only_conflicts;
                        let item = &preview.items[i];
                        let (r, _) = ui
                            .allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
                        let mut body = r;
                        if grouped {
                            body.min.x += pad + 33.;
                            let hit = Rect::from_min_max(r.min, pos2(body.min.x, r.bottom()));
                            let btn =
                                ui.interact(hit, ui.id().with(("attachments", i)), Sense::click());
                            let expanded = self.live.groups.expanded.contains(&owner);
                            let hint = format!(
                                "{} {} anexo{}",
                                if expanded { "Ocultar" } else { "Mostrar" },
                                count,
                                if count == 1 { "" } else { "s" }
                            );
                            btn.widget_info(|| {
                                WidgetInfo::labeled(WidgetType::Button, true, &hint)
                            });
                            let pen = ui.painter();
                            let c = pos2(r.left() + pad + 13., r.center().y);
                            pen.rect_filled(
                                Rect::from_center_size(c, vec2(32., 24.)),
                                6.,
                                if btn.hovered() || btn.has_focus() {
                                    p.high
                                } else {
                                    p.selected
                                },
                            );
                            let arrow = if expanded {
                                [vec2(-4., -2.), vec2(0., 2.), vec2(4., -2.)]
                            } else {
                                [vec2(-2., -4.), vec2(2., 0.), vec2(-2., 4.)]
                            };
                            pen.add(Shape::line(
                                arrow.map(|v| c + v - vec2(7., 0.)).to_vec(),
                                Stroke::new(1.5_f32, p.accent),
                            ));
                            pen.text(
                                c + vec2(6., 0.),
                                Align2::CENTER_CENTER,
                                count.to_string(),
                                FontId::monospace(12.),
                                p.accent,
                            );
                            if btn
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(hint)
                                .clicked()
                            {
                                toggle = Some(owner);
                            }
                        }
                        let res =
                            ui.interact(body, ui.id().with(("rename-row", i)), Sense::click());
                        let pen = ui.painter();
                        let x = r.left();
                        let y = r.center().y;
                        if res.hovered() || (p.alternate && row % 2 == 1) {
                            pen.rect_filled(
                                body,
                                0.,
                                if res.hovered() {
                                    p.high
                                } else {
                                    p.low.gamma_multiply(0.5)
                                },
                            );
                        }
                        pen.hline(
                            r.x_range(),
                            r.top(),
                            Stroke::new(1_f32, p.line.gamma_multiply(0.36)),
                        );
                        let (state, ink) = match item.status {
                            Ready => ("Listo", success()),
                            Unchanged => ("Sin cambios", p.dim),
                            Disabled => ("Omitido", p.dim),
                            _ => ("Revisar", p.warning),
                        };
                        let c = if state == "Revisar" {
                            p.warning
                        } else if item.status == Disabled {
                            p.dim
                        } else {
                            p.accent
                        };
                        if child {
                            let kind = if item.source_name.to_lowercase().ends_with(".nfo") {
                                "NFO"
                            } else {
                                "SUB"
                            };
                            let corner = pos2(x + pad + 13., y);
                            pen.add(Shape::line(
                                vec![corner - vec2(0., 11.), corner, corner + vec2(11., 0.)],
                                Stroke::new(1.25_f32, p.dim),
                            ));
                            text(pen, x + pad + 34., y, kind, p.dim);
                        } else {
                            text(
                                pen,
                                x + pad + 34.,
                                y,
                                &format!("{:02}", item.effective_episode),
                                c,
                            );
                        }
                        let draw = |l: f32, end: f32, name: &str, highlight: bool| {
                            let bounds =
                                Rect::from_min_max(pos2(x + l, r.top()), pos2(x + end, r.bottom()));
                            let painter = pen.with_clip_rect(bounds.intersect(ui.clip_rect()));
                            let font = FontId::monospace(12.);
                            let tag = format!(
                                "S{:02}E{:02}",
                                item.effective_season, item.effective_episode
                            );
                            let full = painter.layout_no_wrap(name.to_owned(), font.clone(), p.dim);
                            if full.size().x + 8. > bounds.width() {
                                if highlight && name.contains(&tag) {
                                    let suffix = &name[name.find(&tag).unwrap()..];
                                    text(&painter, x + l, y, &format!("… {suffix}"), c);
                                    return;
                                }
                                theme::line(
                                    &painter,
                                    pos2(x + l, y),
                                    Align2::LEFT_CENTER,
                                    name,
                                    font,
                                    if highlight { p.text } else { p.dim },
                                    bounds.width(),
                                );
                                return;
                            }
                            if let Some((before, after)) =
                                name.split_once(&tag).filter(|_| highlight)
                            {
                                let first = painter.text(
                                    pos2(x + l, y),
                                    Align2::LEFT_CENTER,
                                    before,
                                    font.clone(),
                                    p.text,
                                );
                                let size =
                                    painter.layout_no_wrap(tag.clone(), font.clone(), c).size();
                                painter.rect_filled(
                                    Rect::from_min_size(
                                        pos2(first.right(), y - 10.),
                                        vec2(size.x + 8., 20.),
                                    ),
                                    4.,
                                    if state == "Revisar" {
                                        c.gamma_multiply(0.14)
                                    } else {
                                        p.selected.gamma_multiply(0.8)
                                    },
                                );
                                text(&painter, first.right() + 4., y, &tag, c);
                                text(&painter, first.right() + size.x + 8., y, after, p.text);
                            } else {
                                text(
                                    &painter,
                                    x + l,
                                    y,
                                    name,
                                    if highlight { p.text } else { p.dim },
                                );
                            }
                        };
                        draw(a, mid - 15., &item.source_name, false);
                        draw(mid + 20., w - status, &item.target_name, true);
                        let center = pos2(x + mid, y);
                        let st = Stroke::new(1.25_f32, p.dim);
                        pen.line_segment([center - vec2(6., 0.), center + vec2(6., 0.)], st);
                        pen.add(Shape::line(
                            vec![
                                center + vec2(1., -5.),
                                center + vec2(6., 0.),
                                center + vec2(1., 5.),
                            ],
                            st,
                        ));
                        let tag = pen.layout_no_wrap(
                            state.into(),
                            FontId::new(12., FontFamily::Name("label".into())),
                            ink,
                        );
                        let right = r.right() - pad;
                        let badge = Rect::from_min_max(
                            pos2(right - tag.size().x - 16., y - 10.),
                            pos2(right, y + 10.),
                        );
                        pen.rect_filled(badge, 5., ink.gamma_multiply(0.15));
                        pen.galley(badge.center() - tag.size() / 2., tag, ink);
                        theme::focus_ring(ui, &res, body, 6.);
                        res.widget_info(|| {
                            WidgetInfo::labeled(
                                WidgetType::Button,
                                true,
                                format!(
                                    "{}, nuevo nombre {}, {state}",
                                    item.source_name, item.target_name
                                ),
                            )
                        });
                        let link = model::relative(
                            &item.source_path,
                            &self.scan.as_ref().unwrap().directory,
                        );
                        let manual = child && self.live.groups.links.contains_key(&link);
                        if manual || (Groups::conflict(preview, i) && item.status != MissingSource)
                        {
                            res.context_menu(|ui| {
                                if manual && ui.button("Desvincular NFO").clicked() {
                                    self.live.groups.links.remove(&link);
                                    self.live.relink = true;
                                    ui.close_menu();
                                }
                                if Groups::conflict(preview, i)
                                    && item.status != MissingSource
                                    && ui.button("Mover a la carpeta Error…").clicked()
                                {
                                    self.batch.divert = Some(i);
                                    ui.close_menu();
                                }
                            });
                        }
                        if res
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_ui(|ui| {
                                ui.label(&link);
                                ui.label(&item.target_name);
                                if let Some(m) = &item.message {
                                    ui.label(m);
                                }
                                if manual {
                                    ui.label("Clic derecho para desvincular este NFO.");
                                }
                                ui.label("Haz clic para editar el vídeo y sus archivos asociados.");
                            })
                            .clicked()
                        {
                            self.live.edit = self.live.owner.get(i).copied();
                        }
                    }
                },
            );
            if let Some(owner) = toggle {
                if !self.live.groups.expanded.remove(&owner) {
                    self.live.groups.expanded.insert(owner);
                }
                self.live.groups.rebuild(preview);
            }
        });
    }
    fn edit_row(&mut self, ctx: &Context) -> bool {
        let Some(i) = self.live.edit else {
            return false;
        };
        let Some(scan) = &self.scan else { return false };
        if i >= scan.files.len() {
            self.live.edit = None;
            return false;
        }
        // The row menu needs a right click. This offers the same with the keyboard.
        let conflict = self.preview.as_ref().and_then(|(_, p)| {
            self.batch.conflicts.iter().copied().find(|&k| {
                self.live.owner.get(k) == Some(&i) && p.items[k].status != MissingSource
            })
        });
        let mut divert = false;
        let mut changed = false;
        let mut close = false;
        let response = Modal::new(Id::new("rename-edit")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 80.).clamp(235., 420.));
            ui.heading("Editar archivo");
            ui.label(&scan.files[i].file_name);
            changed |= theme::check(ui, &mut self.selected[i], "Incluir en el lote").changed();
            ui.label("Nombre base");
            changed |= ui
                .add(theme::input(&mut self.batch.names[i]).hint_text(&self.title))
                .changed();
            ui.label("Capítulo");
            changed |= ui
                .add(
                    theme::input(&mut self.corrections[i])
                        .char_limit(5)
                        .hint_text("Automático"),
                )
                .changed();
            for (pos, n) in batch::numbers(&scan.files[i].stem).iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.button(n).clicked() {
                        self.corrections[i] = n.clone();
                        changed = true;
                    }
                    if ui.button("Usar esta posición en todos").clicked() {
                        for (k, f) in scan.files.iter().enumerate() {
                            if self.selected[k] {
                                if let Some(v) = batch::numbers(&f.stem).get(pos) {
                                    self.corrections[k] = v.clone();
                                }
                            }
                        }
                        changed = true;
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                if conflict.is_some() {
                    divert = ui.button("Mover a la carpeta Error…").clicked();
                }
                if ui.button("Restablecer").clicked() {
                    self.batch.names[i].clear();
                    self.corrections[i].clear();
                    changed = true;
                }
                close = primary(ui, "Listo");
            });
        });
        if divert {
            self.batch.divert = conflict;
        }
        if close || divert || response.should_close() {
            self.live.edit = None;
        }
        changed
    }
    pub fn request_undo(&mut self) {
        self.journal.load(false, 0);
        if let Some(info) = self.journal.undo_latest() {
            self.undo_info = Some(info);
            self.journal.open = false;
            self.confirm = Some(true);
        } else {
            self.journal.open = false;
            self.status = "No hay un lote para deshacer.".into();
        }
    }
    pub fn rename(&mut self, ui: &mut Ui) {
        let p = palette();
        let w = ui.available_width();
        let small = w < 770.;
        ui.spacing_mut().item_spacing.y = 20.;
        let mut apply = false;
        let scan = self.scan.as_ref();
        let n = scan.map_or(0, |s| s.files.len());
        let dir = scan.map(|s| s.directory.clone()).unwrap_or_default();
        let (ready, conflicts, can) = self.preview.as_ref().map_or((0, 0, false), |(_, r)| {
            (r.ready_count, r.conflict_count, r.can_apply)
        });
        let mut pick = false;
        flow(ui, small, |ui| {
            ui.spacing_mut().item_spacing = vec2(10., 10.);
            ui.vertical(|ui| {
                ui.set_width(if small { w - 1. } else { w - 375. });
                ui.spacing_mut().item_spacing.y = 4.;
                ui.label(RichText::new("Renombrar por lotes").font(FontId::new(
                    if small { 24. } else { 28. },
                    theme::heading(ui),
                )));
                ui.spacing_mut().interact_size.y = 16.;
                ui.horizontal(|ui| {
                    if dir.is_empty() {
                        muted(ui, "Arrastra vídeos o selecciona una carpeta para empezar.");
                    } else {
                        ui.label(
                            label(match n {
                                0 => "Sin vídeos en".into(),
                                1 => "1 vídeo listo en".into(),
                                _ => format!("{n} vídeos listos en"),
                            })
                            .color(p.dim),
                        );
                        pick = ui
                            .add(
                                Label::new(mono(&dir, p.text))
                                    .truncate()
                                    .sense(Sense::click()),
                            )
                            .on_hover_text("Elegir otra carpeta")
                            .clicked();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().button_padding.x = if small { 10. } else { 17. };
                if action(ui, "Deshacer lote", false, true) {
                    self.request_undo();
                }
                let notes_only = ready == 0
                    && conflicts == 0
                    && self.preview.is_some()
                    && !self.batch.notes.is_empty();
                let title = if notes_only {
                    "Crear avisos TXT".to_owned()
                } else if n == 0 {
                    "Aplicar cambios".to_string()
                } else if conflicts > 0 {
                    format!("Revisar ({conflicts})")
                } else {
                    if ready == 1 {
                        "Aplicar a 1 archivo".into()
                    } else {
                        format!("Aplicar a {ready} archivos")
                    }
                };
                if action(ui, &title, true, can || conflicts > 0 || notes_only)
                    || (self.shell.apply_key && (can || conflicts > 0 || notes_only))
                {
                    if conflicts > 0 {
                        self.batch.only_conflicts = true;
                        self.batch.scroll_top = true;
                    } else {
                        apply = true;
                    }
                }
            });
        });
        if pick {
            self.pick_batch();
            return;
        }
        if self.scanned_subfolders && self.recursive_scan() {
            muted(ui, "Elige una serie para revisar sus temporadas.");
            if ui.button("Elegir serie o temporadas").clicked() {
                self.recursive = false;
                self.pick_batch();
            }
            return;
        }
        if let Some(first) = self
            .batch
            .conflicts
            .first()
            .and_then(|i| self.preview.as_ref()?.1.items.get(*i))
        {
            ui.horizontal_wrapped(|ui| {
                let text = format!(
                    "{} · {}",
                    model::relative(&first.source_path, &dir),
                    first.message.as_deref().unwrap_or("Revisa el nombre")
                );
                let res = ui
                    .add(
                        Label::new(RichText::new(&text).color(p.warning))
                            .wrap()
                            .sense(Sense::click()),
                    )
                    .on_hover_text(text);
                if first.status != MissingSource {
                    res.context_menu(|ui| {
                        if ui.button("Mover a la carpeta Error…").clicked() {
                            self.batch.divert = self.batch.conflicts.first().copied();
                            ui.close_menu();
                        }
                    });
                }
            });
        }
        let mut changed = false;
        if !self.batch.error.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(p.error, &self.batch.error);
                if ui.button("Reintentar").clicked() {
                    changed = true;
                }
            });
        }
        changed |= self.rules(ui);
        if n == 0 && !self.batch.children.is_empty() {
            ui.colored_label(
                p.warning,
                "No se detectaron temporadas. Abre Subcarpetas para elegir las carpetas de vídeos.",
            );
        }
        if !self.batch.notes.is_empty()
            || conflicts > 0
            || (self.preview.is_some()
                && (!self.batch.unmatched.is_empty()
                    || self.batch.loose > 0
                    || ready == 0
                    || self
                        .preview
                        .as_ref()
                        .is_some_and(|(_, v)| v.items.len() > n)))
        {
            ui.horizontal_wrapped(|ui| {
                muted(ui, &self.batch.summary);
                if conflicts > 0 {
                    ui.toggle_value(&mut self.batch.only_conflicts, "Solo conflictos");
                    muted(ui, "Pulsa una fila para corregirla o moverla a Error");
                }
                if !self.batch.unmatched.is_empty()
                    && ui
                        .button(
                            RichText::new(format!(
                                "{} NFO sin asociar",
                                self.batch.unmatched.len()
                            ))
                            .color(p.warning),
                        )
                        .on_hover_text("Ver archivos y asociarlos a vídeos")
                        .clicked()
                {
                    self.live.groups.show();
                }
                if self.batch.loose > 0
                    && self.preview.is_some()
                    && ui
                        .button(
                            RichText::new(format!(
                                "Incluir {}",
                                count(self.batch.loose, "subtítulo")
                            ))
                            .color(p.warning),
                        )
                        .on_hover_text(
                            "Si no los incluyes, conservarán el nombre anterior y el reproductor puede dejar de encontrarlos.",
                        )
                        .clicked()
                {
                    self.subtitles = true;
                    changed = true;
                }
                if let Some(path) = self.batch.notes.first() {
                    ui.colored_label(
                        p.accent,
                        format!(
                            "{} TXT {} · {}",
                            self.batch.notes.len(),
                            if self.batch.notes.len() == 1 {
                                "pendiente"
                            } else {
                                "pendientes"
                            },
                            path.file_name().unwrap_or_default().to_string_lossy()
                        ),
                    );
                }
                if ready == 0 && conflicts == 0 && self.batch.notes.is_empty() {
                    muted(ui, "Sin cambios");
                    if ui.button("Otra carpeta").clicked() {
                        self.pick_batch();
                    }
                }
            });
        }
        self.table(ui);
        changed |= std::mem::take(&mut self.live.relink);
        if let Some(scan) = &self.scan {
            changed |= self
                .live
                .groups
                .dialog(ui.ctx(), &self.batch, scan, &self.selected);
        }
        changed |= self.edit_row(ui.ctx());
        self.preview_tick(ui.ctx(), changed);
        if apply
            && !changed
            && self.preview.as_ref().is_some_and(|(_, r)| {
                r.can_apply || (r.conflict_count == 0 && !self.batch.notes.is_empty())
            })
        {
            self.confirm = Some(false);
        }
    }
}
