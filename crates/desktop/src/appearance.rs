use super::*;
use serde::{Deserialize, Serialize};
use std::{cell::Cell, collections::BTreeMap};
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceSettings {
    pub theme_preset: String,
    pub backdrop_material: String,
    pub accent_color: String,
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
    pub compact: bool,
    pub alternate: bool,
    pub opacity: f32,
    pub light: bool,
}
fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
impl AppearanceSettings {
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
        Self::finish(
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
                ok: pair(0x4fdbc8, 0x006b5f),
                error: pair(0xffb4ab, 0xba1a1a),
                compact: self.density == "compact",
                alternate: self.alternating_row_colors,
                opacity: self.list_backdrop_opacity.min(100) as f32 / 100.,
            },
            custom,
        )
    }
    fn finish(mut p: StyleColors, custom: Option<Color32>) -> StyleColors {
        if let Some(c) = custom {
            p.on = if (299 * c.r() as u32 + 587 * c.g() as u32 + 114 * c.b() as u32) > 142000 {
                Color32::BLACK
            } else {
                Color32::WHITE
            }
        }
        p
    }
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
                s.visuals.widgets.hovered.bg_stroke = Stroke::new(1_f32, p.accent);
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
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.heading("Tema y material de ventana");
            ui.horizontal_wrapped(|ui| {
                for (id, name) in [
                    ("obsidian", "Obsidian"),
                    ("deep-tide", "Deep Tide"),
                    ("carbon", "Carbon"),
                    ("charcoal", "Charcoal"),
                    ("fjord", "Fjord"),
                    ("glacier", "Glacier"),
                    ("paper", "Paper"),
                ] {
                    let mut demo = a.clone();
                    demo.theme_preset = id.into();
                    let p = demo.colors();
                    let (r, res) = ui.allocate_exact_size(vec2(104., 68.), Sense::click());
                    ui.painter().rect_filled(r, 12., p.bg);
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
                        Rect::from_min_size(r.min + vec2(31., 12.), vec2(57., 10.)),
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
                    ui.selectable_value(&mut a.backdrop_material, id.into(), name);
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
            if !self.backdrop && a.backdrop_material != "solid" {
                muted(
                    ui,
                    "Se usará fondo sólido si Windows no admite este material.",
                );
            }
        });
        card().show(ui,|ui|{
 ui.set_width(ui.available_width());ui.heading("Escala y distribución");
 ui.horizontal_wrapped(|ui|{ui.label("Escala");ui.add(Slider::new(&mut a.ui_scale_percent,75..=175).step_by(5.).suffix(" %"));ui.label("Texto");for v in [87,100,112]{ui.selectable_value(&mut a.text_size_percent,v,format!("{v} %"));}});
 if ctx_limited(ui,a){muted(ui,"La escala se adapta al espacio disponible. Amplía la ventana para usar el valor elegido.");}
 ui.horizontal_wrapped(|ui|{ui.label("Densidad");ui.selectable_value(&mut a.density,"comfortable".into(),"Cómodo");ui.selectable_value(&mut a.density,"compact".into(),"Compacto");
 ui.label("Inspector");for (id,name) in [("right","Derecha"),("bottom","Abajo"),("hidden","Oculto")]{ui.selectable_value(&mut a.inspector_position,id.into(),name);}});
 ui.horizontal_wrapped(|ui|{ui.checkbox(&mut a.show_drive_space_in_sidebar,"Espacio en barra lateral");ui.checkbox(&mut a.alternating_row_colors,"Filas alternas");ui.checkbox(&mut a.animations_enabled,"Animaciones");});
 ui.add(Slider::new(&mut a.list_backdrop_opacity,0..=100).text("Opacidad de listas").suffix(" %"));
 if ui.button("Restablecer apariencia").clicked(){*a=AppearanceSettings::default();}
 });
        if before != *a {
            next.motion = a.animations_enabled;
            self.persist(next);
        }
    }
}
fn ctx_limited(ui: &Ui, a: &AppearanceSettings) -> bool {
    ui.ctx().zoom_factor() + 0.01 < a.ui_scale_percent as f32 / 100.
}
