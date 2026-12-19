use super::*;
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
};
fn hash(v: &str) -> u64 {
    let mut h = DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}
fn path(url: &str) -> PathBuf {
    data()
        .join("Carteles")
        .join(format!("{:016x}.jpg", hash(url)))
}
pub fn download(url: &str) -> Option<String> {
    if !(url.starts_with("https://image.tmdb.org/t/p/w342/")
        || url.starts_with("https://static.tvmaze.com/uploads/"))
    {
        return None;
    }
    let file = path(url);
    if file.is_file() {
        return Some(url.to_owned());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(16)))
        .build()
        .into();
    let mut response = agent.get(url).call().ok()?;
    if response.status() != 200 {
        return None;
    }
    let raw = response
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()
        .ok()?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(raw))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(2000);
    limits.max_image_height = Some(3000);
    reader.limits(limits);
    let img = reader.decode().ok()?.thumbnail(342, 513).into_rgb8();
    let mut jpeg = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 87)
        .encode_image(&img)
        .ok()?;
    std::fs::create_dir_all(file.parent()?).ok()?;
    let mut writer = std::fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(file)
        .ok()?;
    writer.write_all(&jpeg).ok()?;
    Some(url.to_owned())
}
pub fn encoded(url: &str) -> Option<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    if url.is_empty() {
        return None;
    }
    let file = path(url);
    if file.metadata().ok()?.len() > 3_000_000 {
        return None;
    }
    Some(STANDARD.encode(std::fs::read(file).ok()?))
}
#[derive(Default)]
pub struct Posters {
    cache: HashMap<String, Option<TextureHandle>>,
}
impl Posters {
    fn texture(&mut self, ctx: &Context, url: &str) -> Option<TextureId> {
        if url.is_empty() {
            return None;
        }
        if self.cache.len() > 100 {
            self.cache.clear()
        }
        self.cache
            .entry(url.into())
            .or_insert_with(|| {
                let file = path(url);
                if file.metadata().ok()?.len() > 3_000_000 {
                    return None;
                }
                let reader = image::ImageReader::open(&file).ok()?;
                let (w, h) = reader.into_dimensions().ok()?;
                if w > 342 || h > 513 {
                    return None;
                }
                let rgba = image::open(file).ok()?.into_rgba8();
                let color =
                    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                Some(ctx.load_texture("Cartel", color, TextureOptions::LINEAR))
            })
            .as_ref()
            .map(TextureHandle::id)
    }
}
impl Desktop {
    pub fn gallery(&mut self, ui: &mut Ui) {
        let cols = ((ui.available_width() - 12.) / 194.).floor().clamp(1., 8.) as usize;
        let width = ((ui.available_width() - 12. - (cols - 1) as f32 * 13.) / cols as f32)
            .floor()
            .min(220.);
        let height = width * 1.31 + 80.;
        if self.visible.is_empty() {
            card().show(ui, |ui| {
                if self.library_data.works.is_empty() {
                    ui.strong("Tu colección empieza en Mis discos");
                    muted(ui, "Elige una carpeta y pulsa Analizar vídeos.");
                    if primary(ui, "Elegir ubicación") {
                        self.tab = 0
                    }
                } else {
                    ui.strong("Sin coincidencias");
                    if ui.button("Limpiar búsqueda").clicked() {
                        self.search.clear();
                        self.filter = 0;
                        self.filter()
                    }
                }
            });
            return;
        }
        ScrollArea::vertical()
            .id_salt(("gallery", self.filter, &self.search))
            .show_rows(ui, height, self.visible.len().div_ceil(cols), |ui, rows| {
                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 13.;
                        for &i in self.visible.iter().skip(row * cols).take(cols) {
                            let work = &self.library_data.works[i];
                            let key = store::key(work);
                            let meta = self.library_data.info.get(&key);
                            let title = meta.map_or(work.title.as_str(), |m| &m.title);
                            let (r, response) =
                                ui.allocate_exact_size(vec2(width, height), Sense::click());
                            let hover = theme::transition(
                                ui.ctx(),
                                Id::new(("gallery-hover", &key)),
                                response.hovered(),
                                self.prefs.motion && !self.smoke,
                            );
                            let rect = r.shrink(2.);
                            let p = ui.painter_at(rect);
                            p.rect_filled(
                                rect,
                                17.,
                                Color32::from_rgba_unmultiplied(
                                    34,
                                    39,
                                    46,
                                    (196. + 50. * hover
                                        - if response.is_pointer_button_down_on() {
                                            30.
                                        } else {
                                            0.
                                        }) as u8,
                                ),
                            );
                            response.widget_info(|| {
                                WidgetInfo::labeled(WidgetType::Button, response.enabled(), title)
                            });
                            if response.has_focus() {
                                p.rect_stroke(
                                    rect.shrink(1.),
                                    17.,
                                    Stroke::new(2_f32, ACCENT),
                                    StrokeKind::Inside,
                                );
                            }
                            let art = Rect::from_min_size(
                                rect.min + vec2(7., 7.),
                                vec2(rect.width() - 14., height - 81.),
                            );
                            if let Some(texture) =
                                meta.and_then(|m| self.posters.texture(ui.ctx(), &m.poster))
                            {
                                let crop = (1. - art.height() / (art.width() * 1.5)).max(0.) * 0.5;
                                p.add(
                                    epaint::RectShape::filled(art, 12., Color32::WHITE)
                                        .with_texture(
                                            texture,
                                            Rect::from_min_max(pos2(0., crop), pos2(1., 1. - crop)),
                                        ),
                                );
                            } else {
                                let seed = hash(&key);
                                let palette = [
                                    (114, 196, 203),
                                    (240, 161, 119),
                                    (183, 151, 221),
                                    (222, 189, 109),
                                    (112, 166, 227),
                                    (224, 134, 159),
                                    (133, 203, 165),
                                ];
                                let (a, b, c) = palette[seed as usize % palette.len()];
                                let ink = Color32::from_rgb(a, b, c);
                                p.rect_filled(art, 12., Color32::from_rgb(a / 4, b / 4, c / 4));
                                let q = p.with_clip_rect(art.shrink(4.).intersect(p.clip_rect()));
                                let unit = art.width();
                                let side = if seed & 8 == 0 { 1. } else { -1. };
                                for j in 0..22 {
                                    let t = j as f32 / 22.;
                                    let center = art.center()
                                        + vec2(side * (0.37 - t * 0.7), 0.46 + t * 0.26) * unit;
                                    let radius = (0.41 + t * 0.18) * unit;
                                    q.circle_stroke(
                                        center,
                                        radius,
                                        Stroke::new(1.25_f32, ink.gamma_multiply(0.84 - 0.54 * t)),
                                    );
                                }
                                let mut monogram = title
                                    .split_whitespace()
                                    .filter(|s| !s.starts_with('('))
                                    .take(2)
                                    .filter_map(|s| s.chars().next())
                                    .collect::<String>()
                                    .to_uppercase();
                                if let Some(number) = title.split_whitespace().next().filter(|n| {
                                    n.len() <= 3 && n.chars().all(|c| c.is_ascii_digit())
                                }) {
                                    monogram = number.into();
                                }
                                q.text(
                                    art.center() - vec2(0., unit * 0.12),
                                    Align2::CENTER_CENTER,
                                    &monogram,
                                    FontId::new(
                                        unit * if monogram.len() > 2 { 0.33 } else { 0.44 },
                                        theme::heading(ui),
                                    ),
                                    ink,
                                );
                            }
                            let badge = Rect::from_min_size(
                                art.min + vec2(10., 10.),
                                vec2(if work.series { 52. } else { 67. }, 24.),
                            );
                            p.rect_filled(badge, 9., Color32::from_black_alpha(170));
                            p.text(
                                badge.center(),
                                Align2::CENTER_CENTER,
                                if work.series { "Serie" } else { "Película" },
                                FontId::proportional(12.),
                                Color32::WHITE,
                            );
                            let text_p =
                                p.with_clip_rect(p.clip_rect().intersect(rect.shrink(12.)));
                            text_p.text(
                                rect.left_bottom() + vec2(15., -57.),
                                Align2::LEFT_TOP,
                                title,
                                FontId::new(16., theme::heading(ui)),
                                Color32::WHITE,
                            );
                            let count: usize = work.seasons.values().map(Vec::len).sum();
                            let sub = if work.series {
                                format!("{} temp.   ·   {} vídeos", work.seasons.len(), count)
                            } else {
                                meta.filter(|m| !m.genre.is_empty()).map_or_else(
                                    || {
                                        if count == 1 {
                                            "1 archivo".into()
                                        } else {
                                            format!("{count} archivos")
                                        }
                                    },
                                    |m| m.genre.clone(),
                                )
                            };
                            text_p.text(
                                rect.left_bottom() + vec2(15., -31.),
                                Align2::LEFT_TOP,
                                sub,
                                FontId::proportional(13.),
                                DIM,
                            );
                            if response
                                .on_hover_text(title)
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                            {
                                self.edit = meta
                                    .cloned()
                                    .unwrap_or_else(|| metadata::initial(&work.title));
                                self.current = Some(i)
                            }
                        }
                    });
                }
            });
    }
}
