use super::*;
#[derive(Default)]
pub struct Chrome {
    open: bool,
    path_input: String,
    query: String,
    index: usize,
    capture: Option<String>,
    notice: String,
}
fn fuzzy(q: &str, s: &str) -> bool {
    let mut it = s.chars();
    q.chars()
        .filter(|c| !c.is_whitespace())
        .all(|c| it.any(|v| v == c))
}
fn combination(ctx: &Context) -> Option<String> {
    ctx.input(|i| {
        i.events.iter().find_map(|e| {
            if let egui::Event::Key {
                key,
                pressed: true,
                repeat: false,
                modifiers: m,
                ..
            } = e
            {
                if m.ctrl || m.alt {
                    return Some(format!(
                        "{}{}{}{}",
                        if m.ctrl { "Ctrl+" } else { "" },
                        if m.alt { "Alt+" } else { "" },
                        if m.shift { "Shift+" } else { "" },
                        key.name()
                    ));
                }
            }
            None
        })
    })
}
use eframe::egui;
impl Desktop {
    fn navigate(&mut self, i: usize) {
        self.tab = i;
        self.news = false;
        self.journal.open = false;
        if i == 1 {
            self.current = None;
        }
        self.shell.capture = None;
    }
    pub fn shortcuts_panel(&mut self, ui: &mut Ui) {
        ui.collapsing("Atajos de teclado", |ui| {
            let mut next = self.prefs.clone();
            for name in std::iter::once("Comandos").chain(TABS) {
                ui.horizontal(|ui| {
                    let value = next
                        .appearance
                        .keybindings
                        .get(name)
                        .cloned()
                        .unwrap_or_default();
                    let label = if self.shell.capture.as_deref() == Some(name) {
                        "Pulsa Ctrl o Alt y una tecla…"
                    } else {
                        &value
                    };
                    if ui.button(label).clicked() {
                        self.shell.capture = Some(name.into());
                        self.shell.notice.clear();
                    }
                    ui.label(name);
                });
            }
            if !self.shell.notice.is_empty() {
                ui.colored_label(palette().error, &self.shell.notice);
            }
            if ui.button("Restablecer atajos").clicked() {
                next.appearance.keybindings = appearance::bindings();
                self.shell.capture = None;
                self.shell.notice.clear();
                self.persist(next);
            }
        });
    }
    pub fn top_bar(&mut self, ctx: &Context, busy: bool) {
        let p = palette();
        let available = !busy
            && self.confirm.is_none()
            && self.tools.confirm.is_none()
            && !ctx.memory(|m| m.any_popup_open());
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.shell.capture = None;
        }
        if available && !self.shell.open {
            if let Some(k) = combination(ctx) {
                let mut next = self.prefs.clone();
                if let Some(name) = self.shell.capture.clone() {
                    if next
                        .appearance
                        .keybindings
                        .iter()
                        .any(|(n, v)| *n != name && *v == k)
                        || ["Ctrl+C", "Ctrl+X", "Ctrl+V", "Ctrl+A", "Ctrl+Z", "Alt+F4"]
                            .contains(&k.as_str())
                    {
                        self.shell.notice = format!("{k} ya está en uso.");
                    } else {
                        next.appearance.keybindings.insert(name, k);
                        self.persist(next);
                        self.shell.capture = None;
                        self.shell.notice.clear();
                    }
                } else if let Some((name, _)) =
                    next.appearance.keybindings.iter().find(|(_, v)| **v == k)
                {
                    if name == "Comandos" {
                        self.shell.open = true;
                        self.shell.query.clear();
                        self.shell.index = 0;
                    } else if let Some(i) = TABS.iter().position(|t| *t == name) {
                        self.navigate(i);
                    }
                }
            }
        }
        let width = ctx.screen_rect().width();
        TopBottomPanel::top("command")
            .exact_height(48.)
            .frame(
                Frame::new()
                    .fill(p.deep)
                    .inner_margin(Margin::symmetric(16, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_enabled_ui(!busy, |ui| {
                        let (r, res) = ui.allocate_exact_size(vec2(32., 32.), Sense::click());
                        let c = r.center();
                        ui.painter().rect_stroke(
                            Rect::from_center_size(c, vec2(19., 15.)),
                            3.,
                            Stroke::new(1.5_f32, p.dim),
                            StrokeKind::Middle,
                        );
                        ui.painter().vline(
                            c.x - 3.,
                            c.y - 7. ..=c.y + 7.,
                            Stroke::new(1.5_f32, p.dim),
                        );
                        if res.on_hover_text("Alternar barra lateral").clicked() {
                            let mut next = self.prefs.clone();
                            next.appearance.collapsed = !next.appearance.collapsed;
                            self.persist(next);
                        }
                        if width > 760. {
                            ui.label(RichText::new("GestorMedia").color(p.dim));
                            ui.label("›");
                        }
                        ui.label(RichText::new(TABS[self.tab]).color(p.accent));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.tab == 2 {
                            if ui
                                .add_enabled(
                                    !busy,
                                    Button::new(
                                        RichText::new(if self.journal.open {
                                            "         Volver"
                                        } else {
                                            "         Historial"
                                        })
                                        .size(12.)
                                        .color(p.dim),
                                    )
                                    .fill(p.selected.gamma_multiply(0.75))
                                    .corner_radius(10)
                                    .stroke(Stroke::new(1_f32, p.accent.gamma_multiply(0.3))),
                                )
                                .clicked()
                            {
                                if self.journal.open {
                                    self.journal.open = false;
                                } else {
                                    self.journal.load(false, 0);
                                }
                            }
                            let c = ui.min_rect().left_center() + vec2(17., 0.);
                            let pen = ui.painter().clone();
                            let stroke = Stroke::new(1.25_f32, p.dim);
                            pen.circle_stroke(c, 6., stroke);
                            pen.add(Shape::line(
                                vec![c + vec2(0., -4.), c, c + vec2(3., 2.)],
                                stroke,
                            ));
                            if width > 490. {
                                let w = (ui.available_width() - 16.).clamp(80., 448.);
                                ui.add_space(((ui.available_width() - w) / 2.).max(0.));
                                let id = Id::new("rename-path");
                                if !ui.memory(|m| m.has_focus(id)) {
                                    self.shell.path_input = self
                                        .scan
                                        .as_ref()
                                        .map(|s| s.directory.clone())
                                        .unwrap_or_default();
                                }
                                let mut pick = false;
                                Frame::new()
                                    .fill(p.card)
                                    .corner_radius(10)
                                    .stroke(Stroke::new(1_f32, p.line.gamma_multiply(0.65)))
                                    .inner_margin(Margin::symmetric(9, 0))
                                    .show(ui, |ui| {
                                        let response = ui.add_enabled(
                                            !busy,
                                            TextEdit::singleline(&mut self.shell.path_input)
                                                .id(id)
                                                .frame(false)
                                                .desired_width((w - 52.).max(28.))
                                                .font(FontId::monospace(12.))
                                                .margin(Margin::symmetric(2, 8))
                                                .hint_text("Pega una ruta y pulsa Intro"),
                                        );
                                        if response.lost_focus()
                                            && ui.input(|i| i.key_pressed(Key::Enter))
                                            && !self.shell.path_input.trim().is_empty()
                                        {
                                            self.path = self.shell.path_input.clone();
                                            self.recursive = false;
                                            self.scan();
                                        }
                                        let (box_rect, res) =
                                            ui.allocate_exact_size(vec2(20., 30.), Sense::click());
                                        let c = box_rect.center();
                                        pen.rect_filled(
                                            Rect::from_center_size(c, vec2(14., 10.)),
                                            2.,
                                            p.accent,
                                        );
                                        pen.rect_filled(
                                            Rect::from_min_size(c - vec2(7., 7.), vec2(7., 4.)),
                                            1.,
                                            p.accent,
                                        );
                                        pick =
                                            !busy && res.on_hover_text("Elegir carpeta").clicked();
                                    });
                                if pick {
                                    self.pick_batch();
                                }
                            }
                            return;
                        }
                        if width > 850. {
                            let mut next = self.prefs.clone();
                            let label = match next.appearance.inspector_position.as_str() {
                                "hidden" => "Activar inspector",
                                "bottom" => "Inspector abajo",
                                _ => "Inspector a la derecha",
                            };
                            if ui.add_enabled(!busy, Button::new(label)).clicked() {
                                next.appearance.inspector_position =
                                    match next.appearance.inspector_position.as_str() {
                                        "right" => "bottom",
                                        "bottom" => "hidden",
                                        _ => "right",
                                    }
                                    .into();
                                self.persist(next);
                            }
                            muted(
                                ui,
                                format!(
                                    "{} %  ·  {}",
                                    (ctx.zoom_factor() * 100.).round(),
                                    if !self.backdrop {
                                        "Sólido"
                                    } else if self.prefs.appearance.backdrop_material == "mica" {
                                        "Mica"
                                    } else {
                                        "Acrílico"
                                    }
                                ),
                            );
                        }
                        let key = self
                            .prefs
                            .appearance
                            .keybindings
                            .get("Comandos")
                            .map_or("Ctrl+K", String::as_str);
                        let label = if width > 1000. {
                            format!("Buscar títulos o acciones                 {key}")
                        } else {
                            format!("Buscar    {key}")
                        };
                        if ui
                            .add_enabled(
                                !busy,
                                Button::new(RichText::new(label).color(p.dim)).corner_radius(16),
                            )
                            .clicked()
                        {
                            self.shell.open = true;
                            self.shell.query.clear();
                            self.shell.index = 0;
                        }
                    });
                });
            });
        if self.shell.open && available {
            self.command(ctx);
        }
    }
    fn command(&mut self, ctx: &Context) {
        let mut action = None;
        let mut close = false;
        let response = Modal::new(Id::new("commands")).show(ctx, |ui| {
            ui.set_width((ctx.screen_rect().width() - 80.).min(575.));
            let input = ui.add(
                TextEdit::singleline(&mut self.shell.query)
                    .desired_width(f32::INFINITY)
                    .hint_text("Buscar títulos, discos o acciones")
                    .margin(Margin::same(10)),
            );
            input.request_focus();
            if input.changed() {
                self.shell.index = 0;
            }
            let query = self.shell.query.trim().to_lowercase();
            let mut choices = Vec::new();
            for (i, label) in TABS
                .iter()
                .chain(["Abrir último lote", "Cambiar densidad"].iter())
                .enumerate()
            {
                if fuzzy(&query, &label.to_lowercase()) {
                    choices.push((0, i, label.to_string()));
                }
            }
            for (i, d) in self.drives.iter().enumerate() {
                let label = format!("Explorar {}  {}", d.root, d.label);
                if !d.unavailable && fuzzy(&query, &label.to_lowercase()) {
                    choices.push((1, i, label));
                }
            }
            for (i, s) in self
                .library_data
                .search
                .iter()
                .enumerate()
                .filter(|(_, s)| fuzzy(&query, s))
                .take(24)
            {
                let work = &self.library_data.works[i];
                let _ = s;
                choices.push((2, i, format!("Biblioteca   ·   {}", work.title)));
            }
            let n = choices.len();
            if n == 0 {
                muted(ui, "No hay coincidencias");
            } else {
                let index = &mut self.shell.index;
                *index = (*index).min(n - 1);
                if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
                    *index = (*index + 1) % n;
                }
                if ctx.input(|i| i.key_pressed(Key::ArrowUp)) {
                    *index = (*index + n - 1) % n;
                }
                if ctx.input(|i| i.key_pressed(Key::Enter)) {
                    action = Some((choices[*index].0, choices[*index].1));
                }
                ScrollArea::vertical()
                    .max_height((ctx.screen_rect().height() - 200.).min(400.))
                    .show(ui, |ui| {
                        for (j, (kind, id, text)) in choices.into_iter().enumerate() {
                            let r = ui.add_sized(
                                [ui.available_width(), 32.],
                                SelectableLabel::new(*index == j, text),
                            );
                            if j == *index
                                && ctx.input(|i| {
                                    i.key_pressed(Key::ArrowDown) || i.key_pressed(Key::ArrowUp)
                                })
                            {
                                r.scroll_to_me(None);
                            }
                            if r.clicked() {
                                action = Some((kind, id));
                            }
                        }
                    });
            }
            muted(ui, "↑ ↓   Navegar      Enter   Abrir      Esc   Cerrar");
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                close = true;
            }
        });
        if response.should_close() || close || action.is_some() {
            self.shell.open = false;
        }
        if let Some((kind, id)) = action {
            match (kind, id) {
                (0, 7) => {
                    self.navigate(2);
                    self.journal.load(false, 0);
                }
                (0, 8) => {
                    let mut next = self.prefs.clone();
                    next.appearance.density = if next.appearance.density == "compact" {
                        "comfortable"
                    } else {
                        "compact"
                    }
                    .into();
                    self.persist(next);
                }
                (0, _) => self.navigate(id),
                (1, _) => {
                    self.navigate(0);
                    self.browse(self.drives[id].root.clone().into(), true);
                }
                _ => {
                    self.navigate(1);
                    self.open_work(id);
                }
            }
        }
    }
    pub fn open_work(&mut self, id: usize) {
        let w = &self.library_data.works[id];
        self.edit = self
            .library_data
            .info
            .get(&store::key(w))
            .cloned()
            .unwrap_or_else(|| metadata::initial(&w.title));
        self.current = Some(id);
    }
    pub fn sidebar(&mut self, ctx: &Context, busy: bool) {
        let rail = ctx.screen_rect().width() < 1024. || self.prefs.appearance.collapsed;
        let p = palette();
        let panel = SidePanel::left("navigation").resizable(!rail);
        let panel = if rail {
            panel.exact_width(64.)
        } else {
            panel.default_width(240.).width_range(220. ..=260.)
        };
        panel
            .frame(
                Frame::new()
                    .fill(p.low)
                    .inner_margin(if rail { 8 } else { 12 }),
            )
            .show(ctx, |ui| {
                let short = ctx.screen_rect().height() < 640.;
                ui.spacing_mut().item_spacing.y = if short { 4. } else { 8. };
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(36., 36.), Sense::hover());
                    let c = rect.center();
                    ui.painter()
                        .rect_filled(rect, 10., p.selected.gamma_multiply(0.8));
                    ui.painter().rect_stroke(
                        rect,
                        10.,
                        Stroke::new(1_f32, p.accent.gamma_multiply(0.5)),
                        StrokeKind::Inside,
                    );
                    ui.painter().rect_stroke(
                        Rect::from_center_size(c, vec2(19., 16.)),
                        3.,
                        Stroke::new(1.5_f32, p.accent),
                        StrokeKind::Inside,
                    );
                    for dx in [-6., 0., 6.] {
                        ui.painter().line_segment(
                            [c + vec2(dx - 2., -7.), c + vec2(dx + 1., -4.)],
                            Stroke::new(1.5_f32, p.accent),
                        );
                    }
                    ui.painter().add(Shape::convex_polygon(
                        vec![c + vec2(-2., -3.), c + vec2(4., 1.), c + vec2(-2., 5.)],
                        p.accent,
                        Stroke::NONE,
                    ));
                    if !rail {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            ui.label(
                                RichText::new("GestorMedia")
                                    .font(FontId::new(19., theme::heading(ui))),
                            );
                            ui.label(
                                RichText::new(concat!("v", env!("CARGO_PKG_VERSION"), " Desktop"))
                                    .monospace()
                                    .size(12.)
                                    .color(p.accent),
                            );
                        });
                    }
                });
                if !short {
                    ui.add_space(12.);
                }
                ui.add_enabled_ui(!busy, |ui| {
                    for i in 0..7 {
                        if i == 2 {
                            if !short && !rail {
                                ui.add_space(12.);
                                ui.label(RichText::new("HERRAMIENTAS").color(p.dim).size(12.));
                            } else {
                                ui.separator();
                            }
                        }
                        if i == 6 {
                            let storage = self.tab != 2
                                && !rail
                                && !short
                                && self.prefs.appearance.show_drive_space_in_sidebar
                                && ui.available_height() > 152.;
                            ui.add_space(
                                (ui.available_height() - if storage { 144. } else { 52. }).max(0.),
                            );
                            if storage {
                                let (total, free) = self
                                    .drives
                                    .iter()
                                    .filter(|d| !d.unavailable && !d.network)
                                    .fold((0u64, 0u64), |(a, b), d| {
                                        (a.saturating_add(d.total), b.saturating_add(d.free))
                                    });
                                if total > 0 {
                                    let used = 1. - free as f32 / total as f32;
                                    muted(ui, "Almacenamiento local");
                                    ui.add(
                                        ProgressBar::new(used)
                                            .desired_height(6.)
                                            .fill(if used > 0.85 { p.warning } else { p.accent }),
                                    );
                                    ui.label(
                                        RichText::new(format!("{} libres", bytes(free)))
                                            .monospace()
                                            .color(p.dim),
                                    );
                                }
                            }
                            ui.separator();
                        }
                        let active = i == self.tab;
                        let (r, res) = ui.allocate_exact_size(
                            vec2(
                                ui.available_width(),
                                if short || p.compact { 34. } else { 42. },
                            ),
                            Sense::click(),
                        );
                        let pen = ui.painter();
                        let c = r.left_center() + vec2(if rail { r.width() / 2. } else { 22. }, 0.);
                        let color = if active { p.accent } else { p.dim };
                        let hover = theme::transition(
                            ctx,
                            res.id,
                            res.hovered(),
                            self.prefs.motion && !self.smoke,
                        );
                        pen.rect_filled(
                            r,
                            10.,
                            if active {
                                p.selected
                            } else {
                                p.high.gamma_multiply(hover)
                            },
                        );
                        if active {
                            pen.rect_stroke(
                                r,
                                10.,
                                Stroke::new(1_f32, p.accent.gamma_multiply(0.3)),
                                StrokeKind::Inside,
                            );
                        }
                        if res.has_focus() {
                            pen.rect_stroke(
                                r,
                                21.,
                                Stroke::new(1_f32, p.accent),
                                StrokeKind::Inside,
                            );
                        }
                        theme::icon(pen, i, c, Stroke::new(1.6_f32, color));
                        if !rail {
                            pen.text(
                                c + vec2(21., 0.),
                                Align2::LEFT_CENTER,
                                TABS[i],
                                FontId::new(14., FontFamily::Name("button".into())),
                                if active { p.accent } else { p.text },
                            );
                        }
                        res.widget_info(|| {
                            WidgetInfo::selected(
                                WidgetType::SelectableLabel,
                                res.enabled(),
                                active,
                                TABS[i],
                            )
                        });
                        if res
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(TABS[i])
                            .clicked()
                        {
                            self.navigate(i);
                        }
                    }
                });
            });
    }
}
#[test]
fn command_matches() {
    assert!(fuzzy("rnmb", "renombrar"));
    assert!(!fuzzy("zzz", "renombrar"));
}
