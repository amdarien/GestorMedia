use super::*;
use serde::{Deserialize, Serialize};
use std::{cell::Cell, collections::BTreeMap};
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub theme_preset: String,
    pub backdrop_material: String,
    pub accent_color: String,
    pub overrides: BTreeMap<String, String>,
    pub ui_scale_percent: u16,
    pub text_size_percent: u16,
    pub density: String,
    pub animations_enabled: bool,
    pub show_drive_space_in_sidebar: bool,
    pub alternating_row_colors: bool,
    pub inspector_position: String,
    pub list_backdrop_opacity: u8,
    pub sidebar_section_order: Vec<String>,
    pub collapsed: bool,
    pub keybindings: BTreeMap<String, String>,
}
impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme_preset: "obsidian".into(),
            backdrop_material: "solid".into(),
            accent_color: "#14B8A6".into(),
            overrides: BTreeMap::new(),
            ui_scale_percent: 100,
            text_size_percent: 100,
            density: "comfortable".into(),
            animations_enabled: true,
            show_drive_space_in_sidebar: true,
            alternating_row_colors: true,
            inspector_position: "right".into(),
            list_backdrop_opacity: 80,
            sidebar_section_order: ["primary", "tools", "drives", "settings"]
                .map(String::from)
                .to_vec(),
            collapsed: false,
            keybindings: bindings(),
        }
    }
}
pub fn bindings() -> BTreeMap<String, String> {
    [
        ("Comandos", "Ctrl+K"),
        ("Abrir", "Ctrl+O"),
        ("Aplicar", "Ctrl+Enter"),
        ("Deshacer", "Ctrl+Z"),
        ("Inspector", "Ctrl+I"),
        ("Lateral", "Ctrl+Backslash"),
        ("Historial", "Ctrl+H"),
        ("Mis discos", "Ctrl+1"),
        ("Biblioteca", "Ctrl+2"),
        ("Renombrar", "Ctrl+3"),
        ("Duplicados", "Ctrl+4"),
        ("Limpieza", "Ctrl+5"),
        ("Traslados", "Ctrl+6"),
        ("Apariencia y ajustes", "Ctrl+7"),
    ]
    .into_iter()
    .map(|(k, v)| (k.into(), v.into()))
    .collect()
}
const THEMES: [(&str, &str); 7] = [
    ("obsidian", "Obsidian"),
    ("deep-tide", "Deep Tide"),
    ("paper", "Paper"),
    ("carbon", "Carbon"),
    ("charcoal", "Charcoal"),
    ("fjord", "Fjord"),
    ("glacier", "Glacier"),
];
pub fn theme_name(id: &str) -> &'static str {
    THEMES
        .iter()
        .find(|(key, _)| *key == id)
        .map_or("Obsidian", |(_, name)| name)
}
#[derive(Clone, Copy)]
pub struct StyleColors {
    pub bg: Color32,
    pub card: Color32,
    pub low: Color32,
    pub deep: Color32,
    pub high: Color32,
    pub line: Color32,
    pub dim: Color32,
    pub text: Color32,
    pub accent: Color32,
    pub on: Color32,
    pub selected: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub ok: Color32,
    /// Folders and series.
    pub amber: Color32,
    pub compact: bool,
    pub alternate: bool,
    pub opacity: f32,
    pub light: bool,
}
fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
fn heading(ui: &mut Ui, icon: usize, title: &str) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(vec2(28., 30.), Sense::hover());
        theme::icon(
            ui.painter(),
            icon,
            r.center(),
            Stroke::new(1.5_f32, palette().accent),
        );
        ui.heading(title);
    });
}
impl AppearanceSettings {
    pub fn merge_shortcuts(&mut self) {
        for (name, mut key) in bindings() {
            if self.keybindings.values().any(|k| k == &key) {
                key.clear();
            }
            self.keybindings.entry(name).or_insert(key);
        }
    }
    pub fn colors(&self) -> StyleColors {
        let light = matches!(self.theme_preset.as_str(), "paper" | "glacier");
        let (bg, low, card, deep, high) = match self.theme_preset.as_str() {
            "paper" => (0xf4fbf8, 0xeff5f2, 0xe9efec, 0xffffff, 0xe3eae7),
            "glacier" => (0xedf6ff, 0xe6f0fc, 0xe1eaf4, 0xffffff, 0xd6e5f5),
            "deep-tide" => (0x061b25, 0x0a2431, 0x102b39, 0x06151c, 0x173948),
            "carbon" => (0x101012, 0x171719, 0x202025, 0x09090a, 0x2b2b30),
            "charcoal" => (0x1a1a19, 0x20201e, 0x282825, 0x10100f, 0x363630),
            "fjord" => (0x131929, 0x1b2335, 0x212b42, 0x0d1422, 0x2c3751),
            _ => (0x0e1513, 0x161d1b, 0x1a211f, 0x090f0e, 0x252b2a),
        };
        let pair = |dark, day| rgb(if light { day } else { dark });
        let custom = Color32::from_hex(&self.accent_color)
            .ok()
            .filter(|c| c.a() == 255 && *c != rgb(0x14b8a6));
        let accent = custom.unwrap_or(pair(0x4fdbc8, 0x006b5f));
        self.finish(
            StyleColors {
                light,
                bg: rgb(bg),
                low: rgb(low),
                card: rgb(card),
                deep: rgb(deep),
                high: rgb(high),
                dim: pair(0xbbcac6, 0x3c4947),
                text: pair(0xdde4e1, 0x161d1b),
                line: pair(0x3c4947, 0xbbcac6),
                selected: pair(0x21514a, 0xb9e9e0),
                accent,
                on: pair(0x003731, 0xffffff),
                warning: pair(0xffb59e, 0x9b4426),
                ok: pair(0x10b981, 0x006b5f),
                error: pair(0xffb4ab, 0xba1a1a),
                amber: pair(0xeeba66, 0x9a5f00),
                compact: self.density == "compact",
                alternate: self.alternating_row_colors,
                opacity: self.list_backdrop_opacity.min(100) as f32 / 100.,
            },
            custom,
        )
    }
    fn finish(&self, mut p: StyleColors, custom: Option<Color32>) -> StyleColors {
        let color = |key: &str| {
            self.overrides
                .get(&format!("{}-{key}", self.theme_preset))
                .and_then(|v| Color32::from_hex(v).ok())
                .filter(|c| c.a() == 255)
        };
        if let Some(c) = custom {
            let tint = |base: Color32, n: f32| {
                let v = ((base.r() as u16 + base.g() as u16 + base.b() as u16) / 3) as u8;
                mix(Color32::from_gray(v), c, n)
            };
            p.bg = tint(p.bg, 0.035);
            p.deep = tint(p.deep, 0.025);
            p.low = tint(p.low, 0.055);
            p.card = tint(p.card, 0.06);
            p.high = tint(p.high, 0.08);
            p.text = tint(p.text, 0.02);
            p.dim = tint(p.dim, 0.065);
            p.line = tint(p.line, 0.14);
            p.selected = mix(p.card, c, if p.light { 0.12 } else { 0.17 });
        }
        let bg = |key: &str, base: Color32| color(key).map_or(base, |c| bound(c, p.light));
        p.bg = bg("bg", p.bg);
        p.deep = bg("deep", p.deep);
        p.low = bg("low", p.low);
        p.card = bg("card", p.card);
        p.high = bg("high", p.high);
        p.selected = bg("selected", p.selected);
        p.line = color("line").unwrap_or(p.line);
        let surfaces = [p.bg, p.deep, p.low, p.card, p.high, p.selected];
        let ink = if p.light {
            Color32::BLACK
        } else {
            Color32::WHITE
        };
        let readable = |mut c: Color32| {
            for _ in 0..24 {
                if surfaces.iter().all(|bg| contrast(c, *bg) >= 4.5) {
                    break;
                }
                c = mix(c, ink, 0.1);
            }
            c
        };
        if custom.is_some() || !self.overrides.is_empty() {
            p.text = readable(color("text").unwrap_or(p.text));
            p.dim = readable(color("dim").unwrap_or(p.dim));
            p.accent = readable(p.accent);
            p.ok = readable(color("ok").unwrap_or(if custom.is_some() { p.accent } else { p.ok }));
            p.warning = readable(color("warning").unwrap_or(p.warning));
            p.error = readable(color("error").unwrap_or(p.error));
            p.on = if contrast(p.accent, Color32::WHITE) > contrast(p.accent, Color32::BLACK) {
                Color32::WHITE
            } else {
                Color32::BLACK
            };
        }
        p
    }
}
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let blend = |x: u8, y: u8| ((x as f32) * (1. - t) + y as f32 * t).round() as u8;
    Color32::from_rgb(
        blend(a.r(), b.r()),
        blend(a.g(), b.g()),
        blend(a.b(), b.b()),
    )
}
fn luminance(c: Color32) -> f32 {
    let linear = |x: u8| {
        let x = x as f32 / 255.;
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(c.r()) + 0.7152 * linear(c.g()) + 0.0722 * linear(c.b())
}
fn contrast(a: Color32, b: Color32) -> f32 {
    let x = luminance(a);
    let y = luminance(b);
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}
fn bound(mut c: Color32, light: bool) -> Color32 {
    for _ in 0..20 {
        if light {
            if luminance(c) >= 0.57 {
                break;
            }
            c = mix(c, Color32::WHITE, 0.15);
        } else {
            if luminance(c) <= 0.085 {
                break;
            }
            c = mix(c, Color32::BLACK, 0.15);
        }
    }
    c
}
thread_local! {static COLORS:Cell<StyleColors>=Cell::new(AppearanceSettings::default().colors());}
pub fn palette() -> StyleColors {
    COLORS.with(Cell::get)
}
pub fn fonts(ctx: &Context) {
    let mut f = FontDefinitions::default();
    macro_rules! register {
        ($key:literal,$file:literal,$family:expr) => {{
            let mut names = f.families[&FontFamily::Proportional].clone();
            f.font_data.insert(
                $key.into(),
                FontData::from_static(include_bytes!(concat!("../fonts/", $file, ".ttf"))).into(),
            );
            names.insert(0, $key.into());
            f.families.insert($family, names);
        }};
    }
    register!("body", "InstrumentSans400", FontFamily::Proportional);
    register!(
        "label",
        "InstrumentSans500",
        FontFamily::Name("label".into())
    );
    register!(
        "button",
        "InstrumentSans600",
        FontFamily::Name("button".into())
    );
    register!(
        "title",
        "RedHatDisplay700",
        FontFamily::Name("title".into())
    );
    register!(
        "heading",
        "RedHatDisplay600",
        FontFamily::Name("heading".into())
    );
    register!("mono", "RedHatMono500", FontFamily::Monospace);
    ctx.set_fonts(f);
}
#[cfg(windows)]
fn material(frame: &eframe::Frame, kind: &str, dark: bool) -> bool {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(h) = frame.window_handle() else {
        return false;
    };
    let RawWindowHandle::Win32(win) = h.as_raw() else {
        return false;
    };
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const i32, size: u32) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const i32) -> i32;
    }
    let mode = match kind {
        "mica" => 2,
        "acrylic" => 3,
        _ => 1,
    };
    let hwnd = win.hwnd.get();
    crate::window::set_class_icons(hwnd);
    // The HWND belongs to this viewport. All inputs live through the synchronous DWM calls.
    unsafe {
        DwmSetWindowAttribute(hwnd, 20, &(dark as i32), 4);
        let active = DwmSetWindowAttribute(hwnd, 38, &mode, 4) >= 0 && mode != 1;
        let margins = [if active { -1 } else { 0 }; 4];
        DwmExtendFrameIntoClientArea(hwnd, margins.as_ptr()) >= 0 && active
    }
}
impl Desktop {
    pub fn apply_appearance(&mut self, ctx: &Context, frame: &eframe::Frame) {
        let a = &self.prefs.appearance;
        if self.applied.as_ref() != Some(a) {
            let p = a.colors();
            COLORS.with(|v| v.set(p));
            #[cfg(windows)]
            {
                self.backdrop = material(frame, &a.backdrop_material, !p.light);
            }
            self.applied = Some(a.clone());
            let factor = a.text_size_percent.clamp(87, 112) as f32 / 100.;
            ctx.style_mut(|s| {
                s.visuals = if p.light {
                    Visuals::light()
                } else {
                    Visuals::dark()
                };
                s.visuals.panel_fill = p.low;
                s.visuals.window_fill = p.card;
                s.visuals.extreme_bg_color = p.deep;
                s.visuals.override_text_color = Some(p.text);
                s.visuals.selection.bg_fill = p.selected;
                s.visuals.selection.stroke = Stroke::new(1_f32, p.accent);
                s.visuals.window_corner_radius = CornerRadius::same(16);
                s.visuals.widgets.noninteractive.bg_stroke =
                    Stroke::new(1_f32, p.line.gamma_multiply(0.6));
                for w in [
                    &mut s.visuals.widgets.inactive,
                    &mut s.visuals.widgets.hovered,
                    &mut s.visuals.widgets.active,
                    &mut s.visuals.widgets.open,
                ] {
                    w.corner_radius = CornerRadius::same(10);
                    w.weak_bg_fill = p.high;
                    w.bg_fill = p.high;
                    w.bg_stroke = Stroke::new(1_f32, p.line.gamma_multiply(0.6));
                    w.fg_stroke = Stroke::new(1.5_f32, p.text);
                }
                // Track of the sliders.
                s.visuals.widgets.inactive.bg_fill = p.line;
                s.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, p.accent);
                // egui also uses this style for the control with keyboard focus.
                s.visuals.widgets.active.bg_stroke = Stroke::new(2_f32, p.accent);
                s.visuals.widgets.active.weak_bg_fill = p.selected;
                s.visuals.widgets.hovered.weak_bg_fill = p.line;
                s.spacing.item_spacing = if p.compact {
                    vec2(6., 6.)
                } else {
                    vec2(8., 8.)
                };
                s.spacing.interact_size.y = if p.compact { 26. } else { 34. };
                s.spacing.button_padding = if p.compact {
                    vec2(8., 4.)
                } else {
                    vec2(12., 8.)
                };
                s.spacing.text_edit_width = 200.;
                s.spacing.scroll.floating_allocated_width = 5.;
                for (style, size, family) in [
                    (TextStyle::Body, 14., FontFamily::Proportional),
                    (TextStyle::Button, 14., FontFamily::Name("button".into())),
                    (TextStyle::Heading, 20., FontFamily::Name("heading".into())),
                    (TextStyle::Monospace, 13., FontFamily::Monospace),
                    (TextStyle::Small, 12., FontFamily::Proportional),
                ] {
                    s.text_styles
                        .insert(style, FontId::new((size * factor).max(12.), family));
                }
            });
        }
        let physical = ctx.screen_rect().size() * ctx.zoom_factor();
        let zoom = (a.ui_scale_percent.clamp(75, 175) as f32 / 100.)
            .min(physical.x / 545.)
            .min(physical.y / 505.)
            .max(0.75);
        if (ctx.zoom_factor() - zoom).abs() > 0.01 {
            ctx.set_zoom_factor(zoom);
        }
    }
    pub fn appearance_panel(&mut self, ui: &mut Ui) {
        let mut next = self.prefs.clone();
        let a = &mut next.appearance;
        let before = a.clone();
        let cols = if ui.available_width() >= 846. { 2 } else { 1 };
        ui.spacing_mut().item_spacing.x = 16.;
        ui.columns(cols,|columns|{
        let ui=&mut columns[0];
        ui.spacing_mut().item_spacing=vec2(8.,10.);
                card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            heading(ui,6,"Tema y material de ventana");
            ui.horizontal_wrapped(|ui| {
                let width=((ui.available_width()-16.)/3.).floor();
                for (id,name) in THEMES[..3].iter().copied() {
                    let mut demo = a.clone();
                    demo.theme_preset = id.into();
                    let p = demo.colors();
                    let (r, res) = ui.allocate_exact_size(vec2(width, 88.), Sense::click());
                    let t=if ui.style().animation_time>0.{theme::transition(ui.ctx(),res.id,res.hovered()||res.has_focus(),true)}else{0.};
                    let r=r.translate(vec2(0.,-2.*t));
                    ui.painter().rect_filled(r, 12., p.bg);
                    ui.painter().rect_filled(Rect::from_min_size(r.min+vec2(12.,31.),vec2(width-24.,14.)),4.,p.card);
                    if a.theme_preset==id{ui.painter().circle_filled(r.right_top()+vec2(-15.,16.),5.,p.accent);}
                    ui.painter().rect_stroke(
                        r,
                        12.,
                        Stroke::new(
                            1.5_f32,
                            if a.theme_preset == id {
                                palette().accent
                            } else {
                                palette().line
                            },
                        ),
                        StrokeKind::Inside,
                    );
                    ui.painter()
                        .circle_filled(r.min + vec2(18., 17.), 6., p.accent);
                    ui.painter().rect_filled(
                        Rect::from_min_size(r.min + vec2(31., 12.), vec2(width-60.,10.)),
                        5.,
                        p.high,
                    );
                    ui.painter().text(
                        r.left_bottom() + vec2(12., -10.),
                        Align2::LEFT_BOTTOM,
                        name,
                        FontId::proportional(14.),
                        p.text,
                    );
                    theme::focus_ring(ui, &res, r, 12.);
                    res.widget_info(|| WidgetInfo::selected(WidgetType::RadioButton, ui.is_enabled(), a.theme_preset == id, format!("Tema {name}")));
                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        a.theme_preset = id.into();
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (id, name) in [
                    ("acrylic", "Acrílico"),
                    ("mica", "Mica"),
                    ("solid", "Sólido"),
                ] {
                    if theme::animated_button(ui,name,a.backdrop_material==id).clicked(){a.backdrop_material=id.into();}
                }
                ui.label("Acento");
                let c = Color32::from_hex(&a.accent_color)
                    .unwrap_or(palette().accent)
                    .to_array();
                let mut rgb = [c[0], c[1], c[2]];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    a.accent_color = format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2]);
                }
            });
            ui.horizontal_wrapped(|ui|{
                for (id,name) in THEMES[3..].iter().copied() {
                    if theme::animated_button(ui,name,a.theme_preset==id).clicked(){a.theme_preset=id.into();}
                }
            });
            CollapsingHeader::new("Personalizar colores").default_open(self.smoke&&std::env::var_os("GESTORMEDIA_COLORS_TEST").is_some()).show(ui,|ui|{
                muted(ui,"El acento combina automáticamente con los fondos. Ajusta cada color de este tema y se conservará el contraste del texto.");
                let t=a.colors();
                let columns=(ui.available_width()/202.).floor().max(1.) as usize;
                Grid::new("color-options").num_columns(columns).show(ui,|ui|{
                    let mut column=0;
                    for (key,name,c)in [("bg","Fondo",t.bg),("low","Barra lateral",t.low),("deep","Barras y campos",t.deep),("card","Tarjetas",t.card),("high","Botones",t.high),("selected","Selección",t.selected),("line","Bordes",t.line),("text","Texto",t.text),("dim","Texto secundario",t.dim),("ok","Correcto",t.ok),("warning","Avisos",t.warning),("error","Errores",t.error)]{
                        let k=format!("{}-{key}",a.theme_preset);
                        let raw=a.overrides.get(&k).and_then(|s|Color32::from_hex(s).ok()).unwrap_or(c);
                        let mut rgb=[raw.r(),raw.g(),raw.b()];
                        ui.allocate_ui_with_layout(vec2(192.,32.),Layout::left_to_right(Align::Center),|ui|{
                            if ui.color_edit_button_srgb(&mut rgb).changed(){a.overrides.insert(k.clone(),format!("#{:02x}{:02x}{:02x}",rgb[0],rgb[1],rgb[2]));}
                            ui.label(name);
                            if a.overrides.contains_key(&k)&&theme::dismiss(ui,"Volver al color automático").clicked(){a.overrides.remove(&k);}
                        });column+=1;if column%columns==0{ui.end_row();}
                    }
                });
                if theme::animated_button(ui,"Restablecer colores",false).clicked(){
                    a.accent_color=AppearanceSettings::default().accent_color;
                    let prefix=format!("{}-",a.theme_preset);a.overrides.retain(|k,_|!k.starts_with(&prefix));
                }
            });
            if !self.backdrop && a.backdrop_material != "solid" {
                muted(
                    ui,
                    "Se usará fondo sólido si Windows no admite este material.",
                );
            }
        });

        let ui=&mut columns[cols-1];
        ui.spacing_mut().item_spacing=vec2(8.,10.);
        card().show(ui,|ui|{
            ui.set_width(ui.available_width());ui.set_min_height(266.);
            heading(ui,2,"Escala y tipografía");
            ui.label("Escala de interfaz · 75 % a 175 %");
            ui.spacing_mut().slider_width=(ui.available_width()-90.).max(115.);
            ui.add(Slider::new(&mut a.ui_scale_percent,75..=175).step_by(5.).suffix(" %"));
            if ctx_limited(ui,a){muted(ui,"Amplía la ventana para usar toda la escala elegida.");}
            ui.separator();
            ui.horizontal_wrapped(|ui|{ui.label("Tamaño de texto");for v in [87,100,112]{if theme::animated_button(ui,&format!("{v} %"),a.text_size_percent==v).clicked(){a.text_size_percent=v;}}});
            ui.horizontal_wrapped(|ui|{ui.label("Densidad");for (id,label) in [("comfortable","Cómodo"),("compact","Compacto")]{if theme::animated_button(ui,label,a.density==id).clicked(){a.density=id.into();}}});
            if theme::animated_button(ui,"Restablecer apariencia",false).clicked(){
                let keys=std::mem::take(&mut a.keybindings);
                *a=AppearanceSettings::default();a.keybindings=keys;
            }
        });
        });
        ui.columns(cols, |columns| {
            let ui = &mut columns[0];
            ui.spacing_mut().item_spacing = vec2(8., 8.);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(230.);
                heading(ui, 1, "Diseño y paneles");
                theme::switch(ui, &mut a.animations_enabled, "Animaciones de transición");
                theme::switch(
                    ui,
                    &mut a.show_drive_space_in_sidebar,
                    "Espacio de disco en la barra lateral",
                );
                theme::switch(
                    ui,
                    &mut a.alternating_row_colors,
                    "Filas alternas al renombrar",
                );
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label("Inspector");
                    for (id, name) in [
                        ("right", "Derecha"),
                        ("bottom", "Inferior"),
                        ("hidden", "Oculto"),
                    ] {
                        if theme::animated_button(ui, name, a.inspector_position == id).clicked() {
                            a.inspector_position = id.into();
                        }
                    }
                });
            });
            let ui = &mut columns[cols - 1];
            ui.spacing_mut().item_spacing = vec2(8., 8.);
            card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(230.);
                heading(ui, 0, "Metadatos y fondo");
                ui.spacing_mut().slider_width = (ui.available_width() - 94.).max(115.);
                ui.label("Opacidad de cristal en las listas");
                ui.add(Slider::new(&mut a.list_backdrop_opacity, 0..=100).suffix(" %"));
                ui.separator();
                self.metadata_controls(ui);
            });
        });
        self.shortcuts_panel(ui);
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.heading("Vista previa en vivo");
                muted(
                    ui,
                    format!(
                        "{}  ·  {} %  ·  {}",
                        theme_name(&a.theme_preset),
                        a.ui_scale_percent,
                        if a.density == "compact" {
                            "Compacto"
                        } else {
                            "Cómodo"
                        }
                    ),
                );
            });
            Frame::new()
                .fill(a.colors().low)
                .corner_radius(10)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        heading(ui, 0, "Series HD");
                        muted(ui, "Ejemplo de unidad");
                        ui.add(
                            ProgressBar::new(0.74)
                                .desired_width(150.)
                                .fill(a.colors().accent),
                        );
                        ui.label("74 %");
                    });
                });
        });
        if before != *a {
            next.motion = a.animations_enabled;
            self.persist_soon(next);
        }
    }
}
#[test]
fn default_themes_are_readable() {
    for (id, name) in THEMES {
        let a = AppearanceSettings {
            theme_preset: id.into(),
            ..Default::default()
        };
        let p = a.colors();
        for bg in [p.bg, p.card, p.low, p.deep, p.high] {
            for fg in [p.text, p.dim, p.accent, p.warning, p.error] {
                assert!(contrast(fg, bg) >= 4.5, "{name}");
            }
            assert!(contrast(p.amber, bg) >= 3., "{name}");
        }
        assert!(contrast(p.on, p.accent) >= 4.5, "{name}");
        assert_eq!(theme_name(id), name);
    }
}
fn ctx_limited(ui: &Ui, a: &AppearanceSettings) -> bool {
    ui.ctx().zoom_factor() + 0.01 < a.ui_scale_percent as f32 / 100.
}
#[test]
fn palette_contrast_and_saved_colors() {
    for theme in [
        "paper",
        "obsidian",
        "fjord",
        "glacier",
        "carbon",
        "deep-tide",
        "charcoal",
    ] {
        let mut a = AppearanceSettings {
            theme_preset: theme.into(),
            accent_color: "#ff0000".into(),
            ..Default::default()
        };
        let p = a.colors();
        assert!(p.selected.r() > p.selected.g());
        a.overrides.insert(format!("{theme}-bg"), "#1d1832".into());
        let t: AppearanceSettings =
            serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
        let p = t.colors();
        for bg in [p.bg, p.card, p.low, p.selected, p.deep, p.high] {
            for fg in [p.text, p.dim, p.accent] {
                assert!(contrast(fg, bg) >= 4.5);
            }
            // Icons need 3:1.
            assert!(contrast(p.amber, bg) >= 3., "{theme}");
        }
        assert!(contrast(p.on, p.accent) >= 4.5);
    }
}
