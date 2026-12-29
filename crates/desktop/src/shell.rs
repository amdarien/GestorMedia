use super::*;
#[derive(Default)]
pub struct Chrome {
    open: bool,
    instant: bool,
    bounds: Option<Rect>,
    path_input: String,
    logo: Option<TextureHandle>,
    query: String,
    index: usize,
    pub jump_keys: bool,
    pub apply_key: bool,
    capture: Option<String>,
    notice: String,
}
fn fuzzy(q: &str, s: &str) -> bool {
    let mut it = s.chars();
    q.chars()
        .filter(|c| !c.is_whitespace())
        .all(|c| it.any(|v| v == c))
}
/// Lower goes first. A loose match only counts in the title: the cast and genre of a full
/// library contain almost any sequence of letters and hid the title being searched.
fn rank(q: &str, text: &str) -> Option<u8> {
    let title = text.lines().next().unwrap_or_default();
    if title.starts_with(q) {
        Some(0)
    } else if title.contains(q) {
        Some(1)
    } else if text.contains(q) {
        Some(2)
    } else {
        fuzzy(q, title).then_some(3)
    }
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
                if !m.mac_cmd
                    && ((m.ctrl != m.alt)
                        || (!m.ctrl
                            && !m.alt
                            && matches!(
                                key,
                                Key::F1
                                    | Key::F2
                                    | Key::F3
                                    | Key::F4
                                    | Key::F5
                                    | Key::F6
                                    | Key::F7
                                    | Key::F8
                                    | Key::F9
                                    | Key::F10
                                    | Key::F11
                                    | Key::F12
                            )))
                    && *key != Key::Escape
                {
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
        let section = card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.heading("Atajos de teclado");
                if theme::animated_button(ui, "Restablecer atajos", false).clicked() {
                    let mut next = self.prefs.clone();
                    next.appearance.keybindings = appearance::bindings();
                    self.persist(next);
                }
            });
            muted(
                ui,
                "Pulsa una combinación para cambiarla. Los atajos funcionan dentro de GestorMedia.",
            );
            let cols = if ui.available_width() >= 800. { 2 } else { 1 };
            let actions = [
                ("Comandos", "Paleta de comandos"),
                ("Abrir", "Analizar carpeta"),
                ("Aplicar", "Aplicar renombrado"),
                ("Deshacer", "Deshacer último lote"),
                ("Inspector", "Alternar inspector"),
                ("Lateral", "Alternar barra lateral"),
                ("Historial", "Historial de lotes"),
            ];
            let mut row = |ui: &mut Ui, key: &str, name: &str| {
                let value = self
                    .prefs
                    .appearance
                    .keybindings
                    .get(key)
                    .map(String::as_str)
                    .unwrap_or("");
                let caption = if value.is_empty() {
                    "Sin asignar".into()
                } else {
                    value.replace("Backslash", "\\").replace("+", " + ")
                };
                Frame::new()
                    .fill(palette().deep)
                    .inner_margin(8)
                    .corner_radius(10)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if theme::animated_button(ui, &caption, true)
                                    .on_hover_text(format!("Cambiar atajo de {name}"))
                                    .clicked()
                                {
                                    self.shell.capture = Some(key.into());
                                    self.shell.notice.clear();
                                }
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    ui.label(name);
                                });
                            });
                        });
                    });
            };
            ui.spacing_mut().item_spacing.y = 8.;
            ui.columns(cols, |columns| {
                for (i, (key, name)) in actions
                    .into_iter()
                    .chain(TABS.into_iter().map(|s| (s, s)))
                    .enumerate()
                {
                    row(&mut columns[i % cols], key, name);
                }
            });
        });
        if std::mem::take(&mut self.shell.jump_keys)
            || (self.smoke && std::env::var_os("GESTORMEDIA_KEYS_TEST").is_some())
        {
            section
                .response
                .scroll_to_me_animation(Some(Align::Min), style::ScrollAnimation::none());
        }
        if let Some(name) = self.shell.capture.clone() {
            let modal=Modal::new(Id::new("bind-key")).show(ui.ctx(),|ui|{
                ui.set_width((ui.ctx().screen_rect().width()-80.).clamp(220.,400.));
                ui.heading(format!("Atajo · {name}"));
                ui.label("Pulsa Ctrl o Alt y una tecla. Puedes añadir Mayús o usar F1 a F12 sin modificadores.");
                if !self.shell.notice.is_empty(){ui.colored_label(palette().warning,&self.shell.notice);}
                ui.horizontal_wrapped(|ui|{
                    if theme::animated_button(ui,"Cancelar",false).clicked(){self.shell.capture=None;}
                    if theme::animated_button(ui,"Quitar atajo",false).clicked(){self.assign(&name,String::new());}
                });
            });
            if modal.should_close() {
                self.shell.capture = None;
            }
        }
    }
    fn assign(&mut self, name: &str, k: String) {
        let mut next = self.prefs.clone();
        let keys = &mut next.appearance.keybindings;
        if !k.is_empty() {
            if let Some((other, _)) = keys.iter().find(|(n, v)| *n != name && **v == k) {
                self.shell.notice = format!("{k} ya se usa para {other}. Elige otra combinación.");
                return;
            }
            if [
                "Ctrl+C",
                "Ctrl+X",
                "Ctrl+V",
                "Ctrl+A",
                "Ctrl+Y",
                "Ctrl+Shift+Z",
                "Alt+F4",
                "Alt+Tab",
                "Ctrl+Tab",
                "Ctrl+Plus",
                "Ctrl+Minus",
                "Ctrl+0",
                "Ctrl+Equals",
            ]
            .contains(&k.as_str())
            {
                self.shell.notice =
                    format!("{k} está reservado para el sistema o la edición de texto.");
                return;
            }
        }
        keys.insert(name.into(), k);
        self.persist(next);
        self.shell.capture = None;
        self.shell.notice.clear();
    }
    fn handle_keys(&mut self, ctx: &Context, busy: bool) {
        if self.tab != 6 || self.news {
            self.shell.capture = None;
        }
        let recording = self.shell.capture.clone();
        if recording.is_some() && ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.shell.capture = None;
            return;
        }
        if busy
            || self.confirm.is_some()
            || self.tools.confirm.is_some()
            || self.batch.divert.is_some()
            || self.shell.open
            || ctx.memory(|m| {
                m.any_popup_open() || (recording.is_none() && m.top_modal_layer().is_some())
            })
        {
            return;
        }
        let Some(k) = combination(ctx) else {
            if recording.is_some()
                && ctx.input(|i| {
                    i.events
                        .iter()
                        .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
                })
            {
                self.shell.notice = "Usa Ctrl o Alt con la tecla, o una tecla de función.".into();
            }
            return;
        };
        let name = if let Some(name) = recording {
            name
        } else {
            let Some((name, _)) = self
                .prefs
                .appearance
                .keybindings
                .iter()
                .find(|(_, v)| **v == k)
            else {
                return;
            };
            if name != "Comandos"
                && ctx
                    .memory(|m| m.focused())
                    .is_some_and(|id| TextEdit::load_state(ctx, id).is_some())
            {
                return;
            }
            name.clone()
        };
        ctx.input_mut(|i| {
            i.events.retain(|e| {
                !matches!(
                    e,
                    egui::Event::Key { pressed: true, .. } | egui::Event::Text(_)
                )
            })
        });
        if self.shell.capture.is_some() {
            self.assign(&name, k);
            return;
        }
        match name.as_str() {
            "Comandos" => {
                self.shell.open = true;
                self.shell.instant = true;
                self.shell.query.clear();
                self.shell.index = 0;
            }
            "Abrir" => {
                if self.tab == 2 {
                    self.journal.open = false;
                } else {
                    self.navigate(0);
                }
                self.pick_batch();
            }
            "Aplicar" if self.tab == 2 && !self.journal.open && self.batch.done.is_none() => {
                self.shell.apply_key = true
            }
            "Deshacer" => {
                self.navigate(2);
                self.request_undo();
            }
            "Historial" => {
                self.navigate(2);
                self.journal.load(false, 0);
            }
            "Lateral" => {
                let mut next = self.prefs.clone();
                next.appearance.collapsed = !next.appearance.collapsed;
                self.persist(next);
            }
            "Inspector" => {
                let mut next = self.prefs.clone();
                next.appearance.inspector_position =
                    if next.appearance.inspector_position == "hidden" {
                        "right"
                    } else {
                        "hidden"
                    }
                    .into();
                self.persist(next);
            }
            _ => {
                if let Some(i) = TABS.iter().position(|t| *t == name) {
                    self.navigate(i);
                }
            }
        }
    }
    pub fn top_bar(&mut self, ctx: &Context, busy: bool) {
        let p = palette();
        if self.smoke && std::env::var_os("GESTORMEDIA_SEARCH_TEST").is_some() {
            self.shell.open = true;
            self.shell.instant = true;
        }
        let available = !busy
            && self.confirm.is_none()
            && self.tools.confirm.is_none()
            && !ctx.memory(|m| m.any_popup_open());
        self.shell.apply_key = false;
        self.handle_keys(ctx, busy);
        TopBottomPanel::top("command")
            .exact_height(48.)
            .frame(
                Frame::new()
                    .fill(p.deep)
                    .inner_margin(Margin::symmetric(16, 6)),
            )
            .show(ctx, |ui| {
                let width = window::title_bar(ui, self.mutating);
                let center=ctx.screen_rect().center().x;
                let duration=if self.prefs.motion && !self.shell.instant{0.2}else{0.};
                let fraction=ctx.animate_bool_with_time_and_easing(Id::new("search-open"),self.shell.open,duration,|x|1.-(1.-x).powi(3));
                let limit=((width-center-14.)*2.).clamp(156.,486.);
                let capsule=Rect::from_center_size(pos2(center,24.),vec2(36.+(limit-36.)*fraction,36.));
                let mut rect=ui.max_rect();
                rect.max.x=capsule.left()-12.;
                let mut bar=ui.new_child(UiBuilder::new().max_rect(rect));
                bar.set_clip_rect(rect);
                bar.horizontal_centered(|ui|{
                    let width=rect.width()*2.;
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
                        theme::focus_ring(ui, &res, r, 8.);
                        res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, !busy, "Alternar barra lateral"));
                        if res.on_hover_text("Alternar barra lateral").clicked() {
                            let mut next = self.prefs.clone();
                            next.appearance.collapsed = !next.appearance.collapsed;
                            self.persist(next);
                        }
                        if width > 660. {
                            ui.label(RichText::new("GestorMedia").color(p.dim));
                            ui.label("›");
                        }
                        if ui.available_width()>92.{ui.add(Label::new(RichText::new(TABS[self.tab]).color(p.accent)).truncate());}
                    });

                });
                let mut tools=ui.max_rect();tools.min.x=capsule.right()+16.;tools.max.x=width-16.;
                if !self.shell.open && fraction<0.01 && tools.width()>40.{
                    let mut bar=ui.new_child(UiBuilder::new().max_rect(tools));
                    bar.set_clip_rect(tools.expand(4.));
                    bar.with_layout(Layout::right_to_left(Align::Center),|ui|{
                        if self.tab == 2 && tools.width()>94. {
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
                            if ui.available_width()>124. {
                                let w = (ui.available_width() - 16.).clamp(80., 448.);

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
                                        let response = response.on_hover_text(&self.shell.path_input);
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
                                        theme::focus_ring(ui, &res, box_rect, 6.);
                                        res.widget_info(|| {
                                            WidgetInfo::labeled(
                                                WidgetType::Button,
                                                !busy,
                                                "Elegir carpeta",
                                            )
                                        });
                                        pick =
                                            !busy && res.on_hover_text("Elegir carpeta").clicked();
                                    });
                                if pick {
                                    self.pick_batch();
                                }
                            }
                            return;
                        }

                        if self.tab==0{
                            let pos=&self.prefs.appearance.inspector_position;
                            let label=match pos.as_str(){"hidden"=>"Mostrar inspector","bottom"=>"Inspector abajo",_=>"Inspector a la derecha"};
                            let wide=tools.width()>186.;
                            let (r,res)=ui.allocate_exact_size(vec2(if wide{182.}else{36.},32.),if busy{Sense::hover()}else{Sense::click()});
                            let r=r.translate(theme::magnetic(ui,&res,self.prefs.motion&&!busy));
                            let pen=ui.painter();let c=r.left_center()+vec2(18.,0.);
                            let st=Stroke::new(1.4_f32,if res.hovered()||res.has_focus(){p.accent}else{p.dim});
                            pen.rect_filled(r,10.,if res.hovered(){p.high}else{p.card});
                            pen.rect_stroke(r,10.,if res.has_focus(){st}else{Stroke::new(1_f32,p.line)},StrokeKind::Inside);
                            pen.rect_stroke(Rect::from_center_size(c,vec2(17.,14.)),3.,st,StrokeKind::Middle);
                            match pos.as_str(){"bottom"=>{pen.hline(c.x-8. ..=c.x+8.,c.y+2.,st);},"hidden"=>{},_=>{pen.vline(c.x+2.,c.y-7. ..=c.y+7.,st);}}
                            if wide{pen.text(c+vec2(16.,0.),Align2::LEFT_CENTER,label,FontId::new(13.,FontFamily::Name("button".into())),p.text);}
                            res.widget_info(||WidgetInfo::labeled(WidgetType::Button,!busy,label));
                            if res.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(format!("{label} · Detalles de archivos y carpetas. Pulsa para alternar entre derecha, abajo y oculto.")).clicked(){
                                let mut next=self.prefs.clone();next.appearance.inspector_position=match pos.as_str(){"right"=>"bottom","bottom"=>"hidden",_=>"right"}.into();self.persist(next);
                            }
                        }
                    });
                }
                let pen=ui.painter().clone();
                let id=Id::new("global-query");
                let lens=pos2(capsule.left()+18.,24.);
                let res=ui.interact(Rect::from_center_size(lens,vec2(36.,36.)),Id::new("open-search"),Sense::click());
                pen.rect_filled(capsule,18.,p.card);
                pen.rect_stroke(capsule,18.,Stroke::new(1.4_f32,if self.shell.open||res.has_focus()||res.hovered(){p.accent}else{p.line}),StrokeKind::Inside);
                let stroke=Stroke::new(1.8_f32,p.accent);
                pen.circle_stroke(lens-vec2(1.5,1.5),6.,stroke);
                pen.line_segment([lens+vec2(3.,3.),lens+vec2(8.,8.)],stroke);
                res.widget_info(||WidgetInfo::labeled(WidgetType::Button,!busy,"Buscar"));
                if res.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Buscar títulos, discos o acciones").clicked()&&!busy{
                    self.shell.open = !self.shell.open;self.shell.instant=false;self.shell.index=0;self.shell.query.clear();ctx.request_repaint();
                }
                if self.shell.open && !busy {
                    let input_rect=Rect::from_min_max(pos2(capsule.left()+36.,10.),pos2((capsule.right()-30.).max(capsule.left()+38.),38.));
                    let mut input_ui=ui.new_child(UiBuilder::new().max_rect(input_rect));input_ui.set_clip_rect(input_rect.intersect(capsule));
                    let input=input_ui.put(input_rect,TextEdit::singleline(&mut self.shell.query).id(id).frame(false).margin(Margin::symmetric(2,5)).hint_text(if limit>300.{"Buscar títulos, discos o acciones"}else{"Buscar…"}));
                    input.request_focus();if input.changed(){self.shell.index=0;}
                    if fraction>0.85{
                        let c=capsule.right_center()-vec2(18.,0.);
                        let close=ui.interact(Rect::from_center_size(c,vec2(26.,26.)),Id::new("close-search"),Sense::click());
                        for a in [-1.,1.]{let d=vec2(4.,4.*a);pen.line_segment([c-d,c+d],Stroke::new(1.5_f32,p.dim));}
                        close.widget_info(||WidgetInfo::labeled(WidgetType::Button,true,"Cerrar búsqueda"));
                        if close.on_hover_text("Cerrar búsqueda").clicked(){self.shell.open=false;}
                    }
                }else{ui.memory_mut(|m|m.surrender_focus(id));}
                self.shell.bounds=Some(capsule);
            });
        if busy {
            self.shell.open = false;
        }
        if self.shell.open && available {
            self.command(ctx);
        }
    }
    fn command(&mut self, ctx: &Context) {
        let mut action = None;
        let mut close = false;
        let bar = self.shell.bounds.unwrap();
        let w = (ctx.screen_rect().width() - 32.).min(486.);
        let response = Area::new(Id::new("commands"))
            .order(Order::Foreground)
            .movable(false)
            .fixed_pos(pos2(ctx.screen_rect().center().x - w / 2., 51.))
            .show(ctx, |ui| {
                Frame::popup(ui.style())
                    .fill(palette().card)
                    .inner_margin(12)
                    .corner_radius(16)
                    .show(ui, |ui| {
                        ui.set_width(w - 26.);
                        let query = store::fold(self.shell.query.trim());
                        let mut choices = Vec::new();
                        for (i, label) in TABS
                            .iter()
                            .chain(["Abrir último lote", "Cambiar densidad"].iter())
                            .enumerate()
                        {
                            if fuzzy(&query, &store::fold(label)) {
                                choices.push((0, i, label.to_string()));
                            }
                        }
                        for (i, d) in self.drives.iter().enumerate() {
                            let label = format!("Explorar {}  {}", d.root, d.label);
                            if !d.unavailable && fuzzy(&query, &store::fold(&label)) {
                                choices.push((1, i, label));
                            }
                        }
                        let mut found: Vec<_> = self
                            .library_data
                            .search
                            .iter()
                            .enumerate()
                            .filter_map(|(i, s)| Some((rank(&query, s)?, i)))
                            .collect();
                        found.sort_unstable();
                        for (_, i) in found.into_iter().take(24) {
                            let work = &self.library_data.works[i];
                            let meta = self.library_data.info.get(&store::key(work));
                            choices.push((
                                2,
                                i,
                                format!("Biblioteca   ·   {}", store::title(work, meta)),
                            ));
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
                                        let (rect, r) = ui.allocate_exact_size(
                                            vec2(ui.available_width(), 34.),
                                            Sense::click(),
                                        );
                                        let p = palette();
                                        let selected = *index == j;
                                        if selected || r.hovered() {
                                            ui.painter().rect_filled(
                                                rect,
                                                9.,
                                                if selected { p.selected } else { p.high },
                                            );
                                        }
                                        let icon = match kind {
                                            1 => 0,
                                            2 => 1,
                                            _ if id == 7 => 2,
                                            _ => id.min(6),
                                        };
                                        theme::icon(
                                            ui.painter(),
                                            icon,
                                            rect.left_center() + vec2(20., 0.),
                                            Stroke::new(
                                                1.4_f32,
                                                if selected { p.accent } else { p.dim },
                                            ),
                                        );
                                        theme::line(
                                            ui.painter(),
                                            rect.left_center() + vec2(41., 0.),
                                            Align2::LEFT_CENTER,
                                            &text,
                                            FontId::proportional(14.),
                                            p.text,
                                            rect.width() - 54.,
                                        );
                                        r.widget_info(|| {
                                            WidgetInfo::selected(
                                                WidgetType::SelectableLabel,
                                                true,
                                                selected,
                                                &text,
                                            )
                                        });
                                        let r = r.on_hover_cursor(CursorIcon::PointingHand);
                                        if j == *index
                                            && ctx.input(|i| {
                                                i.key_pressed(Key::ArrowDown)
                                                    || i.key_pressed(Key::ArrowUp)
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
            });
        let outside = ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|pos| !bar.contains(pos) && !response.response.rect.contains(pos))
        });
        if outside || close || action.is_some() {
            ctx.memory_mut(|m| m.surrender_focus(Id::new("global-query")));
            ctx.request_repaint();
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
                    if self.prefs.appearance.accent_color != "#14B8A6" {
                        let (r, _) = ui.allocate_exact_size(vec2(36., 36.), Sense::hover());
                        let pen = ui.painter();
                        let c = r.center();
                        let st = Stroke::new(1.7_f32, p.accent);
                        pen.rect_filled(r, 9., p.selected);
                        pen.rect_stroke(r, 9., Stroke::new(1_f32, p.line), StrokeKind::Inside);
                        pen.rect_stroke(
                            Rect::from_center_size(c, vec2(22., 19.)),
                            4.,
                            st,
                            StrokeKind::Inside,
                        );
                        pen.hline(c.x - 10. ..=c.x + 10., c.y - 4., st);
                        for x in [-6., 0., 6.] {
                            pen.line_segment([c + vec2(x - 2., -9.), c + vec2(x + 1., -4.)], st);
                        }
                        pen.add(Shape::convex_polygon(
                            vec![c + vec2(-2., -1.5), c + vec2(5., 2.), c + vec2(-2., 6.)],
                            p.accent,
                            Stroke::NONE,
                        ));
                    } else {
                        let logo = self.shell.logo.get_or_insert_with(|| {
                            let icon = window::icon();
                            let original =
                                ::image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba)
                                    .unwrap();
                            let thumb = ::image::imageops::resize(
                                &original,
                                48,
                                48,
                                ::image::imageops::FilterType::Lanczos3,
                            );
                            ui.ctx().load_texture(
                                "Obsidian",
                                ColorImage::from_rgba_unmultiplied([48, 48], thumb.as_raw()),
                                TextureOptions::LINEAR,
                            )
                        });
                        ui.image((logo.id(), vec2(36., 36.)));
                    }
                    if !rail {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.;
                            ui.label(
                                RichText::new("GestorMedia")
                                    .font(FontId::new(19., theme::heading(ui))),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    env!("CARGO_PKG_VERSION"),
                                    self.license.label()
                                ))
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
                    for (i, name) in TABS.into_iter().enumerate() {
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
                        theme::focus_ring(ui, &res, r, 10.);
                        theme::icon(pen, i, c, Stroke::new(1.6_f32, color));
                        if !rail {
                            pen.text(
                                c + vec2(21., 0.),
                                Align2::LEFT_CENTER,
                                name,
                                FontId::new(14., FontFamily::Name("button".into())),
                                if active { p.accent } else { p.text },
                            );
                        }
                        res.widget_info(|| {
                            WidgetInfo::selected(
                                WidgetType::SelectableLabel,
                                res.enabled(),
                                active,
                                name,
                            )
                        });
                        if res
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(name)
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
    let matrix = "the matrix\naccion\nkeanu reeves";
    assert_eq!(rank("the", matrix), Some(0));
    assert_eq!(rank("matrix", matrix), Some(1));
    assert_eq!(rank("keanu", matrix), Some(2));
    assert_eq!(rank("mtrx", matrix), Some(3));
    // Scattered letters of the cast are not a match.
    assert_eq!(rank("knrv", matrix), None);
}
#[test]
fn centered_search_follows_click_focus_and_escape() {
    use eframe::egui::Event as Input;
    for (width, motion) in [(560., true), (1280., true), (560., false)] {
        let ctx = Context::default();
        appearance::fonts(&ctx);
        let mut app = Desktop::default();
        app.prefs.motion = motion;
        let pos = pos2(width / 2., 24.);
        let button = |pressed| Input::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let mut time = 0.;
        let mut frame = |app: &mut Desktop, events: Vec<Input>| {
            time += 1. / 60.;
            let raw = RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 530.))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| app.top_bar(ctx, false));
            let b = app.shell.bounds.unwrap();
            assert!((b.center().x - pos.x).abs() < 0.01);
            b.width()
        };
        frame(&mut app, vec![]);
        assert_eq!(frame(&mut app, vec![Input::PointerMoved(pos)]), 36.);
        frame(&mut app, vec![button(true)]);
        frame(&mut app, vec![button(false)]);
        assert!(app.shell.open);
        let mut sizes = Vec::new();
        for _ in 0..18 {
            sizes.push(frame(&mut app, vec![]));
        }
        assert!(sizes[17] > 200.);
        if motion {
            assert!(sizes.iter().any(|x| *x > 36. && *x < sizes[17]));
        }
        frame(&mut app, vec![Input::Text("renombrar".into())]);
        assert_eq!(app.shell.query, "renombrar");
        frame(
            &mut app,
            vec![Input::Key {
                key: Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
        );
        assert!(!app.shell.open);
    }
}
#[test]
fn shortcuts_record_restore_and_respect_focus() {
    let ctx = Context::default();
    let mut app = Desktop {
        smoke: true,
        tab: 6,
        ..Default::default()
    };
    let trigger = |app: &mut Desktop, key: Key, ctrl: bool| {
        let raw = RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers {
                    ctrl,
                    command: ctrl,
                    ..Default::default()
                },
            }],
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| app.handle_keys(ctx, false));
        let release = egui::Event::Key {
            key,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let _ = ctx.run(
            RawInput {
                events: vec![release],
                ..Default::default()
            },
            |_| {},
        );
    };
    app.shell.capture = Some("Inspector".into());
    trigger(&mut app, Key::K, true);
    assert!(app.shell.notice.contains("Comandos"));
    assert!(!app.shell.open);
    trigger(&mut app, Key::F6, false);
    assert_eq!(app.prefs.appearance.keybindings["Inspector"], "F6");
    assert!(app.shell.capture.is_none());
    trigger(&mut app, Key::F6, false);
    assert_eq!(app.prefs.appearance.inspector_position, "hidden");
    app.shell.capture = Some("Lateral".into());
    trigger(&mut app, Key::Escape, false);
    assert!(app.shell.capture.is_none());
    trigger(&mut app, Key::Backslash, true);
    assert!(app.prefs.appearance.collapsed);
    app.tab = 2;
    trigger(&mut app, Key::Enter, true);
    assert!(app.shell.apply_key && app.confirm.is_none());
    app.shell.apply_key = false;
    let _ = ctx.run(RawInput::default(), |ctx| {
        CentralPanel::default().show(ctx, |ui| {
            ui.text_edit_singleline(&mut String::new()).request_focus();
        });
    });
    trigger(&mut app, Key::Enter, true);
    assert!(!app.shell.apply_key);
}
#[test]
fn keep_existing_bindings_and_explicitly_disabled_keys() {
    let mut a = appearance::AppearanceSettings::default();
    a.keybindings.remove("Abrir");
    a.keybindings.insert("Biblioteca".into(), "Ctrl+O".into());
    a.keybindings.insert("Inspector".into(), String::new());
    a.merge_shortcuts();
    assert_eq!(a.keybindings["Abrir"], "");
    assert_eq!(a.keybindings["Biblioteca"], "Ctrl+O");
    assert_eq!(a.keybindings["Inspector"], "");
    let json = serde_json::to_string(&a).unwrap();
    assert!(serde_json::from_str::<appearance::AppearanceSettings>(&json).unwrap() == a);
}
