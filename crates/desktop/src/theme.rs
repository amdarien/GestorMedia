use super::*;
pub fn glass() -> Frame {
    Frame::new()
        .fill(Color32::from_rgb(27, 35, 51))
        .corner_radius(14)
        .stroke(Stroke::new(1_f32, Color32::from_white_alpha(22)))
        .shadow(Shadow {
            offset: [0, 4],
            blur: 14,
            spread: 0,
            color: Color32::from_black_alpha(27),
        })
        .inner_margin(18)
}
pub fn background(ctx: &Context) {
    let p = ctx.layer_painter(LayerId::background());
    let r = ctx.screen_rect();
    p.rect_filled(r, 0., BG);
    for (c, radius, col) in [
        (
            pos2(r.width() * 0.65, -90.),
            560.,
            Color32::from_rgb(70, 68, 151),
        ),
        (
            r.right_center() + vec2(140., -50.),
            510.,
            Color32::from_rgb(21, 100, 118),
        ),
        (
            r.left_bottom() + vec2(0., 120.),
            480.,
            Color32::from_rgb(46, 58, 115),
        ),
    ] {
        let mut m = Mesh::default();
        m.colored_vertex(c, col.gamma_multiply(0.22));
        for i in 0..=48 {
            let a = i as f32 * std::f32::consts::TAU / 48.;
            m.colored_vertex(c + Vec2::angled(a) * radius, Color32::TRANSPARENT);
            if i > 0 {
                m.add_triangle(0, i, i + 1)
            }
        }
        p.add(Shape::mesh(m));
    }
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
                    17.,
                    Color32::from_rgba_unmultiplied(
                        40,
                        51,
                        77,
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
                    17.,
                    Stroke::new(1_f32, Color32::from_white_alpha((29. + 72. * hover) as u8)),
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
                        17.,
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
                    FontId::proportional(16.),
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
