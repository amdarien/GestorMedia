use super::{bytes, count, muted, palette, store::fold, theme};
use eframe::egui::*;
use gestormedia_core::{
    inventory,
    scanner::{default_video_extensions, natural_order},
};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};
pub struct Row {
    name: String,
    normalized: String,
    dir: bool,
    size: u64,
}
pub struct Folder {
    pub root: PathBuf,
    pub rows: Vec<Row>,
    skipped: usize,
    videos: usize,
}
pub fn read(root: PathBuf, cancel: &AtomicBool) -> Result<Folder, String> {
    let root = std::path::absolute(root).map_err(|e| e.to_string())?;
    inventory::safe(&root).map_err(|e| e.to_string())?;
    let extensions = default_video_extensions();
    let mut rows = Vec::new();
    let mut skipped = 0;
    let mut videos = 0;
    for entry in std::fs::read_dir(&root).map_err(|e| e.to_string())? {
        if cancel.load(Ordering::Relaxed) {
            return Err("Lectura cancelada".into());
        }
        let Ok(entry) = entry else {
            skipped += 1;
            continue;
        };
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || inventory::protected(&path) {
            continue;
        }
        let Ok(m) = entry.metadata() else {
            skipped += 1;
            continue;
        };
        if m.is_symlink() {
            continue;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x406 != 0 {
                continue;
            }
        }
        let dir = m.is_dir();
        if !dir {
            if !extensions.iter().any(|ext| {
                path.extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case(ext))
            }) {
                continue;
            }
            videos += 1;
        }
        rows.push(Row {
            normalized: fold(&name),
            name,
            dir,
            size: m.len(),
        });
    }
    rows.sort_unstable_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| natural_order(&a.normalized, &b.normalized))
    });
    Ok(Folder {
        root,
        rows,
        skipped,
        videos,
    })
}
#[derive(Default)]
pub struct Browser {
    pub rename: Option<(PathBuf, Option<String>)>,
    tabs: Vec<Folder>,
    active: usize,
    query: String,
    matches: Vec<usize>,
    selected: Option<usize>,
}
impl Browser {
    fn refresh(&mut self) {
        self.selected = None;
        let q = fold(self.query.trim());
        self.matches.clear();
        if let Some(t) = self.tabs.get(self.active) {
            self.matches.extend(
                t.rows
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v.normalized.contains(&q))
                    .map(|(i, _)| i),
            )
        }
    }
    pub fn opened(&mut self, folder: Folder, new: bool) {
        if let Some(i) = self.tabs.iter().position(|f| f.root == folder.root) {
            self.active = i;
            self.tabs[i] = folder
        } else if self.tabs.is_empty() || new {
            self.active = self.tabs.len();
            self.tabs.push(folder)
        } else {
            self.tabs[self.active] = folder
        }
        self.query.clear();
        self.refresh();
    }
    pub fn current(&self) -> Option<PathBuf> {
        self.tabs.get(self.active).map(|t| t.root.clone())
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        position: &str,
        profiles: &std::collections::BTreeMap<String, super::store::Profile>,
    ) -> Option<(PathBuf, bool)> {
        if self.tabs.is_empty() {
            return None;
        }
        let mut open = None;
        let mut switch = None;
        let mut close = None;
        ui.horizontal_wrapped(|ui| {
            for (i, t) in self.tabs.iter().enumerate() {
                let name = t
                    .root
                    .file_name()
                    .unwrap_or(t.root.as_os_str())
                    .to_string_lossy();
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            Button::new(name.as_ref())
                                .selected(i == self.active)
                                .corner_radius(10)
                                .truncate(),
                        )
                        .on_hover_text(t.root.display().to_string())
                        .clicked()
                    {
                        switch = Some(i)
                    }
                    if theme::dismiss(ui, &format!("Cerrar {name}")).clicked() {
                        close = Some(i)
                    }
                });
            }
        });
        if let Some(i) = close {
            self.tabs.remove(i);
            switch = Some(if i < self.active {
                self.active - 1
            } else {
                self.active.min(self.tabs.len().saturating_sub(1))
            });
        }
        if let Some(i) = switch {
            self.active = i;
            self.query.clear();
            self.refresh();
            if let Some(root) = self.current() {
                return Some((root, false));
            }
        }
        let root = self.current()?;
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(root.parent().is_some(), Button::new("Subir"))
                .clicked()
            {
                open = Some((root.parent().unwrap().to_owned(), false))
            }
            if ui.button("Actualizar lista").clicked() {
                open = Some((root.clone(), false))
            }
            if ui
                .add(
                    theme::input(&mut self.query)
                        .desired_width(192.)
                        .hint_text("Filtrar esta carpeta"),
                )
                .changed()
            {
                self.refresh()
            }
        });
        let tab = &self.tabs[self.active];
        muted(
            ui,
            format!(
                "{}   ·   {}{}",
                count(tab.rows.len() - tab.videos, "carpeta"),
                count(tab.videos, "vídeo"),
                if tab.skipped > 0 {
                    format!("   ·   {} sin leer", tab.skipped)
                } else {
                    String::new()
                }
            ),
        );
        if self.matches.is_empty() {
            ui.add_space(12.);
            ui.label(if self.query.is_empty() {
                "No hay carpetas ni vídeos en esta ubicación."
            } else {
                "No se encontraron coincidencias."
            });
            if !self.query.is_empty() && ui.button("Limpiar filtro").clicked() {
                self.query.clear();
                self.refresh();
            }
            return open;
        }
        let wide = ui.available_width() > 730. && position == "right";
        let mut click = None;
        let selected = &mut self.selected;
        let rows = &self.matches;
        let height = (ui.ctx().screen_rect().bottom() - ui.cursor().top() - 66.).clamp(165., 580.);
        ui.horizontal_top(|ui| {
            let width = ui.available_width() - if wide { 332. } else { 0. };
            ui.allocate_ui_with_layout(vec2(width, height), Layout::top_down(Align::Min), |ui| {
                ui.set_width(width);
                ScrollArea::vertical()
                    .id_salt(("files", &tab.root, &self.query))
                    .max_height(height)
                    .auto_shrink([false, false])
                    .show_rows(ui, 33., rows.len(), |ui, r| {
                        for i in r {
                            let idx = rows[i];
                            let row = &tab.rows[idx];
                            let (rect, response) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 33.),
                                Sense::click(),
                            );
                            if *selected == Some(idx)
                                || response.hovered()
                                || (palette().alternate && i % 2 == 1)
                            {
                                ui.painter().rect_filled(
                                    rect,
                                    5.,
                                    if *selected == Some(idx) {
                                        palette().line
                                    } else {
                                        palette().card
                                    },
                                );
                            }
                            response.widget_info(|| {
                                WidgetInfo::selected(
                                    WidgetType::SelectableLabel,
                                    response.enabled(),
                                    *selected == Some(idx),
                                    &row.name,
                                )
                            });
                            if response.has_focus() {
                                ui.painter().rect_stroke(
                                    rect.shrink(1.),
                                    5.,
                                    Stroke::new(2_f32, palette().accent),
                                    StrokeKind::Inside,
                                );
                            }
                            let c = rect.left_center() + vec2(17., 0.);
                            let p = ui.painter();
                            if row.dir {
                                let amber = palette().amber;
                                p.rect_filled(
                                    Rect::from_min_size(c - vec2(9., 7.), vec2(9., 6.)),
                                    2.,
                                    amber,
                                );
                                p.rect_filled(
                                    Rect::from_center_size(c + vec2(0., 1.), vec2(18., 12.)),
                                    2.,
                                    amber,
                                );
                            } else {
                                p.circle_stroke(c, 8., Stroke::new(1.5_f32, palette().ok));
                                p.add(Shape::convex_polygon(
                                    vec![c + vec2(-2., -4.), c + vec2(4., 0.), c + vec2(-2., 4.)],
                                    palette().ok,
                                    Stroke::NONE,
                                ));
                            }
                            let clip = Rect::from_min_max(
                                rect.min + vec2(37., 0.),
                                rect.max - vec2(103., 0.),
                            );
                            theme::line(
                                p,
                                clip.left_center(),
                                Align2::LEFT_CENTER,
                                &row.name,
                                FontId::proportional(14.),
                                ui.visuals().text_color(),
                                clip.width(),
                            );
                            p.text(
                                rect.right_center() - vec2(9., 0.),
                                Align2::RIGHT_CENTER,
                                if row.dir {
                                    "Abrir  ›".to_owned()
                                } else {
                                    bytes(row.size)
                                },
                                FontId::proportional(13.),
                                if row.dir {
                                    palette().accent
                                } else {
                                    palette().dim
                                },
                            );
                            if response.clicked() {
                                *selected = Some(idx)
                            }
                            if row.dir
                                && (response.double_clicked()
                                    || response.has_focus()
                                        && ui.input(|i| i.key_pressed(Key::Enter))
                                    || response.clicked()
                                        && response
                                            .interact_pointer_pos()
                                            .is_some_and(|p| p.x > clip.right()))
                            {
                                click = Some((idx, false))
                            }
                            response.on_hover_text(&row.name).context_menu(|ui| {
                                if row.dir {
                                    if ui.button("Renombrar vídeos…").clicked() {
                                        self.rename = Some((root.join(&row.name), None));
                                        ui.close_menu();
                                    }
                                    if !profiles.is_empty() {
                                        ui.menu_button("Renombrar con perfil", |ui| {
                                            for name in profiles.keys() {
                                                if ui.button(name).clicked() {
                                                    self.rename = Some((
                                                        root.join(&row.name),
                                                        Some(name.clone()),
                                                    ));
                                                    ui.close_menu();
                                                }
                                            }
                                        });
                                    }
                                }
                                if row.dir && ui.button("Abrir en otra pestaña").clicked() {
                                    click = Some((idx, true));
                                    ui.close_menu()
                                }
                                if ui.button("Copiar ruta").clicked() {
                                    ui.ctx()
                                        .copy_text(root.join(&row.name).display().to_string());
                                    ui.close_menu()
                                }
                            });
                        }
                    });
            });
            if wide {
                super::card().show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_width(280.);
                        ui.strong("Detalles");
                        if let Some(idx) = *selected {
                            let row = &tab.rows[idx];
                            ui.label(&row.name);
                            ui.separator();
                            if row.dir {
                                if ui.button("Abrir carpeta").clicked() {
                                    click = Some((idx, false))
                                }
                                if ui.button("Nueva pestaña").clicked() {
                                    click = Some((idx, true))
                                }
                            } else {
                                muted(ui, bytes(row.size))
                            }
                            if ui.button("Copiar ruta").clicked() {
                                ui.ctx()
                                    .copy_text(root.join(&row.name).display().to_string())
                            }
                        } else {
                            muted(
                                ui,
                                "Selecciona una carpeta o un vídeo para ver sus detalles.",
                            )
                        }
                    });
                });
            }
        });
        if !wide && position != "hidden" {
            if let Some(idx) = *selected {
                ui.horizontal_wrapped(|ui| {
                    ui.strong(&tab.rows[idx].name);
                    muted(ui, bytes(tab.rows[idx].size));
                    if ui.button("Copiar ruta").clicked() {
                        ui.ctx()
                            .copy_text(root.join(&tab.rows[idx].name).display().to_string());
                    }
                });
            }
        }
        if let Some((idx, new)) = click {
            open = Some((root.join(&tab.rows[idx].name), new))
        }
        open
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tabs_and_filter() {
        let make = |name: &str| Folder {
            root: PathBuf::from(name),
            rows: vec![Row {
                name: name.into(),
                normalized: fold(name),
                dir: true,
                size: 0,
            }],
            skipped: 0,
            videos: 0,
        };
        let mut b = Browser::default();
        b.opened(make("Cine"), true);
        b.opened(make("Series"), true);
        b.opened(make("Cine"), true);
        assert_eq!(b.tabs.len(), 2);
        b.query = "INE".into();
        b.refresh();
        assert_eq!(b.matches, vec![0]);
        b.opened(make("Películas"), false);
        assert_eq!(b.tabs.len(), 2);
        assert_eq!(b.current(), Some(PathBuf::from("Películas")));
        assert!(b.query.is_empty());
        b.query = " pelicul".into();
        b.refresh();
        assert_eq!(b.matches, vec![0]);
    }
}
