use super::*;
pub fn glass() -> Frame {
    Frame::new()
        .fill(palette().card.gamma_multiply(palette().opacity.max(0.3)))
        .corner_radius(16)
        .stroke(Stroke::new(1.0_f32, palette().line))
        .inner_margin(if palette().compact { 12 } else { 16 })
}
pub fn background(ctx: &Context, translucent: bool) {
    ctx.layer_painter(LayerId::background()).rect_filled(
        ctx.screen_rect(),
        0.,
        palette()
            .bg
            .gamma_multiply(if translucent { 0.82 } else { 1. }),
    );
}
/// Single-line field as tall as the buttons beside it.
pub fn input(value: &mut String) -> TextEdit<'_> {
    TextEdit::singleline(value).margin(Margin::symmetric(
        10,
        if palette().compact { 4 } else { 8 },
    ))
}
/// Checkbox with an outline that stands out from the card in every theme.
pub fn check(ui: &mut Ui, value: &mut bool, name: &str) -> Response {
    ui.scope(|ui| {
        let p = palette();
        let on = *value;
        let widgets = &mut ui.visuals_mut().widgets;
        for (w, stroke) in [
            (&mut widgets.inactive, Stroke::new(1.25_f32, p.dim)),
            (&mut widgets.hovered, Stroke::new(1.5_f32, p.accent)),
            // Pressed or focused.
            (&mut widgets.active, Stroke::new(2_f32, p.text)),
        ] {
            w.corner_radius = CornerRadius::same(4);
            w.bg_fill = if on { p.accent } else { p.deep };
            w.fg_stroke = Stroke::new(2_f32, if on { p.on } else { p.accent });
            w.bg_stroke = stroke;
        }
        ui.checkbox(value, name)
    })
    .inner
}
/// Small button with an ×. `name` says what it closes or removes.
pub fn dismiss(ui: &mut Ui, name: &str) -> Response {
    let (r, res) = ui.allocate_exact_size(vec2(26., 26.), Sense::click());
    let p = palette();
    if res.hovered() {
        ui.painter().rect_filled(r, 8., p.high);
    }
    let stroke = Stroke::new(1.5_f32, if res.hovered() { p.text } else { p.dim });
    for a in [-1., 1.] {
        let d = vec2(4., 4. * a);
        ui.painter()
            .line_segment([r.center() - d, r.center() + d], stroke);
    }
    focus_ring(ui, &res, r, 8.);
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), name));
    res.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(name)
}
/// Paints one line of text that ends in an ellipsis if it does not fit.
pub fn line(
    p: &Painter,
    pos: Pos2,
    align: Align2,
    value: &str,
    font: FontId,
    color: Color32,
    width: f32,
) -> Rect {
    let mut job = text::LayoutJob::simple_singleline(value.to_owned(), font, color);
    job.wrap.max_width = width.max(0.);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let galley = p.layout_job(job);
    let rect = align.anchor_size(pos, galley.size());
    p.galley(rect.min, galley, color);
    rect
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
    let title = store::title(w, meta);
    let (r, res) = ui.allocate_exact_size(vec2(ui.available_width(), 56.), Sense::click());
    if ui.is_rect_visible(r) {
        let p = ui.painter_at(r);
        let hover = hover_amount(ui, &res);
        if hover > 0. {
            p.rect_filled(r, 8., palette().line.gamma_multiply(hover));
        }
        focus_ring(ui, &res, r, 8.);
        let c = r.left_center() + vec2(20., 0.);
        let tint = if w.series {
            palette().amber
        } else {
            palette().accent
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
        let width = r.width() - 52.;
        line(
            &p,
            r.min + vec2(44., 6.),
            Align2::LEFT_TOP,
            title,
            FontId::new(15., heading(ui)),
            palette().text,
            width,
        );
        let videos = w.seasons.values().map(Vec::len).sum::<usize>();
        let subtitle = if w.series {
            format!(
                "Serie   ·   {} temp.   ·   {}",
                w.seasons.len(),
                count(videos, "vídeo")
            )
        } else if videos == 1 {
            "Película".into()
        } else {
            format!("Película   ·   {}", count(videos, "archivo"))
        };
        line(
            &p,
            r.min + vec2(44., 29.),
            Align2::LEFT_TOP,
            &subtitle,
            FontId::monospace(13.),
            palette().dim,
            width,
        );
        p.hline(
            r.x_range(),
            r.bottom() - 0.5,
            Stroke::new(1.0_f32, palette().line),
        );
    }
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, res.enabled(), title));
    res.on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(title)
        .clicked()
}
pub fn transition(ctx: &Context, id: Id, on: bool, motion: bool) -> f32 {
    if motion {
        ctx.animate_bool_with_time_and_easing(id, on, 0.12, |t| 1. - (1. - t).powi(3))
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
    let cols = ((ui.available_width() + 12.) / 276.).floor().clamp(1., 6.) as usize;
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
                    palette().dim
                } else if frac > 0.85 {
                    palette().warning
                } else if d.network {
                    palette().ok
                } else {
                    palette().accent
                };
                p.rect_filled(
                    rect,
                    13.,
                    if hover > 0.1 {
                        palette().high
                    } else {
                        palette().card
                    },
                );
                p.rect_stroke(
                    rect,
                    13.,
                    Stroke::new(
                        1_f32,
                        palette().line.lerp_to_gamma(palette().accent, hover * 0.6),
                    ),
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
                        Stroke::new(2_f32, palette().accent),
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
                line(
                    p,
                    rect.min + vec2(69., 17.),
                    Align2::LEFT_TOP,
                    label,
                    FontId::new(17., heading(ui)),
                    palette().text,
                    width - 69. - 45.,
                );
                p.text(
                    rect.min + vec2(69., 39.),
                    Align2::LEFT_TOP,
                    &d.root,
                    FontId::monospace(13.),
                    palette().dim,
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
                    FontId::monospace(13.),
                    palette().dim,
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
        0 => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(18., 14.)),
                3.,
                stroke,
                StrokeKind::Middle,
            );
            p.line_segment([c + vec2(-8., 1.), c + vec2(8., 1.)], stroke);
            p.circle_filled(c + vec2(5., 4.), 1.1, stroke.color);
        }
        1 => {
            for (x, y) in [(-5., -5.), (-5., 5.), (5., -5.), (5., 5.)] {
                p.rect_stroke(
                    Rect::from_center_size(c + vec2(x, y), vec2(7., 7.)),
                    1.,
                    stroke,
                    StrokeKind::Middle,
                );
            }
        }
        2 => {
            p.add(Shape::closed_line(
                vec![
                    c + vec2(-8., 8.),
                    c + vec2(-7., 3.),
                    c + vec2(5., -9.),
                    c + vec2(9., -5.),
                    c + vec2(-3., 7.),
                ],
                stroke,
            ));
            p.line_segment([c + vec2(1., 8.), c + vec2(9., 8.)], stroke);
        }
        3 => {
            for x in [-3., 3.] {
                p.rect_stroke(
                    Rect::from_center_size(c + vec2(x, x), vec2(12., 12.)),
                    2.,
                    stroke,
                    StrokeKind::Middle,
                );
            }
        }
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
pub fn magnetic(ui: &Ui, res: &Response, motion: bool) -> Vec2 {
    if !motion || !res.enabled() || ui.input(|i| i.any_touches()) {
        return Vec2::ZERO;
    }
    let delta = ui
        .input(|i| i.pointer.hover_pos())
        .map_or(Vec2::ZERO, |pos| {
            let d = pos - res.rect.center();
            let pull = (1. - res.rect.distance_to_pos(pos) / 36.).clamp(0., 1.);
            vec2((d.x * 0.085).clamp(-4., 4.), (d.y * 0.14).clamp(-3., 3.)) * pull
        });
    vec2(
        ui.ctx()
            .animate_value_with_time(res.id.with("mag-x"), delta.x, 0.12),
        ui.ctx()
            .animate_value_with_time(res.id.with("mag-y"), delta.y, 0.12),
    )
}
fn tween(ui: &Ui, id: Id, on: bool) -> f32 {
    transition(ui.ctx(), id, on, ui.style().animation_time > 0.)
}
// The focus indicator must follow Tab immediately, even during a hover fade.
pub fn focus_ring(ui: &Ui, res: &Response, rect: Rect, radius: f32) {
    if res.has_focus() {
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(2_f32, palette().accent),
            StrokeKind::Inside,
        );
    }
}

fn feedback(ui: &Ui, id: Id, on: bool, enter: f32, leave: f32) -> f32 {
    if ui.style().animation_time <= 0. {
        return if on { 1. } else { 0. };
    }
    ui.ctx()
        .animate_bool_with_time_and_easing(id, on, if on { enter } else { leave }, |t| {
            1. - (1. - t).powi(3)
        })
}

fn hover_amount(ui: &Ui, res: &Response) -> f32 {
    feedback(
        ui,
        res.id.with("hover"),
        res.hovered() && !ui.input(|i| i.any_touches()),
        0.12,
        0.20,
    )
}

fn press_amount(ui: &Ui, res: &Response) -> f32 {
    feedback(
        ui,
        res.id.with("down"),
        res.is_pointer_button_down_on(),
        0.08,
        0.15,
    )
}

pub fn primary_feedback(ui: &Ui, res: &Response) {
    let hover = hover_amount(ui, res);
    let down = press_amount(ui, res);
    let pen = ui.painter();
    pen.rect_filled(res.rect, 8., Color32::WHITE.gamma_multiply(0.09 * hover));
    pen.rect_filled(res.rect, 8., Color32::BLACK.gamma_multiply(0.14 * down));
    if res.has_focus() {
        pen.rect_stroke(
            res.rect.shrink(2.),
            6.,
            Stroke::new(2_f32, palette().on),
            StrokeKind::Inside,
        );
    }
}

pub fn animated_button(ui: &mut Ui, name: &str, active: bool) -> Response {
    let p = palette();
    let font = FontId::new(
        14.,
        if ui.fonts(|f| f.families().contains(&FontFamily::Name("button".into()))) {
            FontFamily::Name("button".into())
        } else {
            FontFamily::Proportional
        },
    );
    let galley =
        ui.painter()
            .layout_no_wrap(name.into(), font, if active { p.accent } else { p.text });
    let (rect, res) = ui.allocate_exact_size(vec2(galley.size().x + 22., 32.), Sense::click());
    let t = hover_amount(ui, &res);
    let down = press_amount(ui, &res);
    let r = if ui.style().animation_time > 0. {
        rect.shrink(down).translate(vec2(0., down))
    } else {
        rect
    };
    let pen = ui.painter();
    pen.rect_filled(r, 9., if active { p.selected } else { p.high });
    pen.rect_filled(r, 9., p.accent.gamma_multiply(t * 0.13));
    pen.rect_stroke(
        r,
        9.,
        Stroke::new(1_f32, p.accent.gamma_multiply(t)),
        StrokeKind::Inside,
    );
    focus_ring(ui, &res, r, 9.);
    pen.galley(r.center() - galley.size() / 2., galley, p.text);
    res.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), name));
    res.on_hover_cursor(CursorIcon::PointingHand)
}
pub fn switch(ui: &mut Ui, value: &mut bool, name: &str) -> Response {
    let p = palette();
    let width = ui.available_width();
    let galley = ui.painter().layout(
        name.into(),
        FontId::proportional(14.),
        p.text,
        (width - 58.).max(100.),
    );
    let (rect, mut res) =
        ui.allocate_exact_size(vec2(width, (galley.size().y + 6.).max(30.)), Sense::click());
    if res.clicked() {
        *value = !*value;
        res.mark_changed();
    }
    res.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *value, name));
    let t = tween(ui, res.id.with("switch"), *value);
    let hover = hover_amount(ui, &res);
    let track = Rect::from_center_size(rect.right_center() - vec2(22., 0.), vec2(42., 22.));
    let pen = ui.painter();
    pen.galley(
        rect.left_center() - vec2(0., galley.size().y / 2.),
        galley,
        p.text,
    );
    pen.rect_filled(track, 11., p.line);
    pen.rect_filled(track, 11., p.accent.gamma_multiply(t));
    pen.rect_stroke(
        track.expand(2.),
        14.,
        Stroke::new(1_f32, p.accent.gamma_multiply(hover)),
        StrokeKind::Outside,
    );
    focus_ring(ui, &res, track.expand(3.), 14.);
    pen.circle_filled(
        track.left_center() + vec2(11. + 20. * t, 0.),
        8.,
        p.text.lerp_to_gamma(p.on, t),
    );
    res.on_hover_cursor(CursorIcon::PointingHand)
}
#[test]
fn settings_switch_click_and_motion() {
    let ctx = Context::default();
    let mut on = false;
    let mut time = 0.;
    let mut frame = |events: Vec<eframe::egui::Event>| {
        time += 0.016;
        let mut point = Pos2::ZERO;
        let mut fraction = 0.;
        let _ = ctx.run(
            RawInput {
                time: Some(time),
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    let res = switch(ui, &mut on, "Animaciones");
                    point = res.rect.center();
                    fraction = transition(ctx, Id::new("sample-state"), on, true);
                });
            },
        );
        (on, point, fraction)
    };
    let (_, pos, _) = frame(vec![]);
    let press = |pressed| eframe::egui::Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(vec![eframe::egui::Event::PointerMoved(pos), press(true)]);
    assert!(frame(vec![press(false)]).0);
    let t = frame(vec![]).2;
    assert!(t > 0. && t < 1.);
    assert_eq!(transition(&ctx, Id::new("sample-state"), false, false), 0.);
    assert_eq!(transition(&ctx, Id::new("sample-state"), true, false), 1.);
}
