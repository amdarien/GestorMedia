use super::*;
pub fn glass() -> Frame {
    Frame::new()
        .fill(CARD)
        .corner_radius(13)
        .stroke(Stroke::new(1.0_f32, LINE))
        .inner_margin(17)
}
pub fn background(ctx: &Context) {
    ctx.layer_painter(LayerId::background())
        .rect_filled(ctx.screen_rect(), 0., BG);
}
pub fn heading(ui: &Ui) -> FontFamily {
    let name = FontFamily::Name("title".into());
    if ui.fonts(|f| f.families().contains(&name)) {
        name
    } else {
        FontFamily::Proportional
    }
}
pub fn work_row(ui: &mut Ui, w: &model::Work, meta: Option<&store::Meta>) -> bool {
    let title = meta
        .filter(|m| !m.title.is_empty())
        .map_or(w.title.as_str(), |m| &m.title);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 56.), Sense::click());
    if ui.is_rect_visible(r) {
        let p = ui.painter_at(r);
        if res.hovered() || res.has_focus() {
            p.rect_filled(r, 8., LINE);
        }
        let c = r.left_center() + vec2(20., 0.);
        let tint = if w.series {
            Color32::from_rgb(240, 182, 117)
        } else {
            ACCENT
        };
        let b = Rect::from_center_size(c, vec2(24., 17.));
        p.rect_stroke(b, 4., Stroke::new(1.5_f32, tint), StrokeKind::Middle);
        if w.series {
            p.line_segment(
                [c + vec2(-6., 12.), c + vec2(6., 12.)],
                Stroke::new(1.5_f32, tint),
            );
        }
        p.add(Shape::convex_polygon(
            vec![c + vec2(-2., -4.), c + vec2(4., 0.), c + vec2(-2., 4.)],
            tint,
            Stroke::NONE,
        ));
        let q = p.with_clip_rect(r.shrink2(vec2(5., 0.)).intersect(p.clip_rect()));
        q.text(
            r.min + vec2(44., 6.),
            Align2::LEFT_TOP,
            title,
            FontId::new(15., heading(ui)),
            Color32::WHITE,
        );
        let count = w.seasons.values().map(Vec::len).sum::<usize>();
        let subtitle = if w.series {
            format!("Serie   ·   {} temp.   ·   {count} vídeos", w.seasons.len())
        } else if count == 1 {
            "Película".into()
        } else {
            format!("Película   ·   {count} archivos")
        };
        q.text(
            r.min + vec2(44., 29.),
            Align2::LEFT_TOP,
            subtitle,
            FontId::proportional(13.),
            DIM,
        );
        p.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0_f32, LINE));
    }
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, res.enabled(), title));
    res.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(title)
        .clicked()
}
pub fn transition(ctx: &Context, id: Id, on: bool, motion: bool) -> f32 {
    if motion {
        ctx.animate_bool_with_time_and_easing(id, on, 0.14, |t| 1. - (1. - t).powi(3))
    } else {
        if on {
            1.
        } else {
            0.
        }
    }
}
pub fn drive_cards(ui: &mut Ui, drives: &[Drive], motion: bool) -> Option<PathBuf> {
    let mut selected = None;
    let cols = ((ui.available_width() + 12.) / 288.).floor().clamp(1., 4.) as usize;
    let cols = cols.min(drives.len().max(1));
    let width = ((ui.available_width() - 12. * (cols - 1) as f32) / cols as f32).floor();
    for group in drives.chunks(cols) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.;
            for d in group {
                let (r, res) = ui.allocate_exact_size(
                    vec2(width, 123.),
                    if d.unavailable {
                        Sense::hover()
                    } else {
                        Sense::click()
                    },
                );
                let hover = transition(
                    ui.ctx(),
                    res.id.with("hover"),
                    res.hovered() && !d.unavailable,
                    motion,
                );
                let rect = r;
                let p = ui.painter();
                let frac = if d.total > 0 {
                    (1. - d.free as f32 / d.total as f32).clamp(0., 1.)
                } else {
                    0.
                };
                let tint = if d.unavailable {
                    DIM
                } else if frac > 0.9 {
                    Color32::from_rgb(255, 177, 114)
                } else if d.network {
                    OK
                } else {
                    ACCENT
                };
                p.rect_filled(
                    rect,
                    13.,
                    Color32::from_rgba_unmultiplied(
                        35,
                        41,
                        48,
                        (155. + 58. * hover
                            - if res.is_pointer_button_down_on() {
                                32.
                            } else {
                                0.
                            }) as u8,
                    ),
                );
                p.rect_stroke(
                    rect,
                    13.,
                    Stroke::new(1_f32, Color32::from_white_alpha((14. + 72. * hover) as u8)),
                    StrokeKind::Inside,
                );
                res.widget_info(|| {
                    WidgetInfo::labeled(
                        WidgetType::Button,
                        res.enabled() && !d.unavailable,
                        format!("Explorar {}", d.root),
                    )
                });
                if res.has_focus() {
                    p.rect_stroke(
                        rect.shrink(1.),
                        13.,
                        Stroke::new(2_f32, ACCENT),
                        StrokeKind::Inside,
                    );
                }
                let center = rect.min + vec2(36., 36.);
                p.rect_filled(
                    Rect::from_center_size(center, vec2(40., 40.)),
                    13.,
                    tint.gamma_multiply(0.14),
                );
                p.rect_stroke(
                    Rect::from_center_size(center, vec2(21., 16.)),
                    4.,
                    Stroke::new(1.6_f32, tint),
                    StrokeKind::Middle,
                );
                p.line_segment(
                    [center - vec2(10., 0.), center + vec2(10., 0.)],
                    Stroke::new(1.4_f32, tint),
                );
                p.circle_filled(center + vec2(5., 4.), 1.6, tint);
                let label = if d.label.trim().is_empty() {
                    if d.network {
                        "Unidad de red"
                    } else {
                        "Disco local"
                    }
                } else {
                    &d.label
                };
                let clip = Rect::from_min_max(rect.min, rect.max - vec2(45., 0.))
                    .intersect(ui.clip_rect());
                p.with_clip_rect(clip).text(
                    rect.min + vec2(69., 17.),
                    Align2::LEFT_TOP,
                    label,
                    FontId::new(17., heading(ui)),
                    Color32::WHITE,
                );
                p.text(
                    rect.min + vec2(69., 39.),
                    Align2::LEFT_TOP,
                    &d.root,
                    FontId::proportional(13.),
                    DIM,
                );
                p.text(
                    rect.right_top() + vec2(-21., 21.),
                    Align2::RIGHT_TOP,
                    "›",
                    FontId::proportional(23.),
                    tint,
                );
                let track = Rect::from_min_size(rect.min + vec2(18., 72.), vec2(width - 36., 6.));
                p.rect_filled(track, 3., Color32::from_black_alpha(75));
                let used = frac;
                if used > 0. {
                    p.rect_filled(
                        Rect::from_min_size(track.min, vec2(track.width() * used, 6.)),
                        3.,
                        tint,
                    );
                }
                p.text(
                    rect.min + vec2(18., 89.),
                    Align2::LEFT_TOP,
                    if d.unavailable {
                        "Sin conexión".into()
                    } else {
                        format!("{} libres de {}", bytes(d.free), bytes(d.total))
                    },
                    FontId::proportional(13.),
                    DIM,
                );
                if !d.unavailable
                    && res
                        .on_hover_cursor(CursorIcon::PointingHand)
                        .on_hover_text(format!("Explorar {}", d.root))
                        .clicked()
                {
                    selected = Some(d.root.clone().into())
                }
            }
        });
        ui.add_space(3.);
    }
    selected
}
pub fn icon(p: &Painter, i: usize, c: Pos2, stroke: Stroke) {
    match i {
        4 => {
            p.line_segment([c + vec2(-2., 1.), c + vec2(7., -8.)], stroke);
            p.add(Shape::closed_line(
                vec![
                    c + vec2(-9., 4.),
                    c + vec2(-4., -1.),
                    c + vec2(2., 5.),
                    c + vec2(-1., 8.),
                    c + vec2(-9., 8.),
                ],
                stroke,
            ));
        }
        5 => {
            for n in [-1., 1.] {
                let q = c + vec2(0., -4. * n);
                p.line_segment([q - vec2(8., 0.), q + vec2(8., 0.)], stroke);
                p.line_segment([q + vec2(8. * n, 0.), q + vec2(4. * n, -4. * n)], stroke);
            }
        }
        7 => {
            p.add(Shape::line(
                vec![
                    c + vec2(-10., 1.),
                    c + vec2(-5., 1.),
                    c + vec2(-2., -8.),
                    c + vec2(2., 8.),
                    c + vec2(5., -1.),
                    c + vec2(10., -1.),
                ],
                stroke,
            ));
        }
        _ => {
            p.circle_stroke(c, 6.6, stroke);
            p.circle_stroke(c, 2., stroke);
            for j in 0..8 {
                let a = Vec2::angled(j as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + a * 7., c + a * 9.], stroke);
            }
        }
    }
}
#[cfg(windows)]
pub fn play(file: &std::path::Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(
            hwnd: isize,
            verb: *const u16,
            path: *const u16,
            args: *const u16,
            dir: *const u16,
            show: i32,
        ) -> isize;
    }
    let path: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    let verb: Vec<u16> = "open".encode_utf16().chain([0]).collect();
    // Pass only the video path to the registered player, without a command interpreter.
    unsafe {
        ShellExecuteW(
            0,
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            1,
        ) > 32
    }
}
#[cfg(not(windows))]
pub fn play(_: &std::path::Path) -> bool {
    false
}
