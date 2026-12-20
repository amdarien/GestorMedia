use super::*;
use eframe::egui::viewport::ResizeDirection;

pub fn icon() -> IconData {
    let rgba = image::load_from_memory_with_format(
        include_bytes!("../obsidian.ico"),
        image::ImageFormat::Ico,
    )
    .expect("Icono Obsidian")
    .into_rgba8();
    IconData {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    }
}

fn edge(r: Rect, p: Pos2) -> Option<(ResizeDirection, CursorIcon)> {
    use ResizeDirection::*;
    if !r.contains(p) {
        return None;
    }
    let dx = p.x - r.left();
    let dy = p.y - r.top();
    let x = dx.min(r.width() - dx);
    let y = dy.min(r.height() - dy);
    if x > 5. && y > 5. {
        return None;
    }
    let west = dx < r.width() / 2.;
    let north = dy < r.height() / 2.;
    Some(if x < 12. && y < 12. {
        match (west, north) {
            (true, true) => (NorthWest, CursorIcon::ResizeNorthWest),
            (true, false) => (SouthWest, CursorIcon::ResizeSouthWest),
            (false, true) => (NorthEast, CursorIcon::ResizeNorthEast),
            (false, false) => (SouthEast, CursorIcon::ResizeSouthEast),
        }
    } else if x <= 5. {
        (if west { West } else { East }, CursorIcon::ResizeHorizontal)
    } else {
        (
            if north { North } else { South },
            CursorIcon::ResizeVertical,
        )
    })
}
pub fn resize(ctx: &Context) {
    let hit = ctx.input(|i| {
        if i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false) {
            return None;
        }
        edge(i.screen_rect(), i.pointer.hover_pos()?)
    });
    if let Some((dir, cursor)) = hit {
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
        }
        if !ctx.is_using_pointer() {
            ctx.set_cursor_icon(cursor);
        }
    }
}

pub fn title_bar(ui: &mut Ui, writing: bool) -> f32 {
    let p = palette();
    let max = ui.input(|i| i.viewport().maximized.unwrap_or(false));
    let width = ui.ctx().screen_rect().width();
    let button = if width < 760. { 36. } else { 46. };
    let inset = if max { 0. } else { 5. };
    let end = width - inset - 3. * button;
    let title = Rect::from_min_max(pos2(inset, inset), pos2(end, 48.));
    let drag = ui.interact(title, Id::new("title-drag"), Sense::click_and_drag());
    if drag.double_clicked() {
        ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!max));
    } else if drag.drag_started_by(PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    let painter = ui.painter().with_clip_rect(ui.ctx().screen_rect());
    for i in 0..3 {
        let rect = Rect::from_min_max(
            pos2(end + i as f32 * button, inset),
            pos2(end + (i + 1) as f32 * button, 47.),
        );
        let response = ui.interact(rect, Id::new(("window-button", i)), Sense::click());
        let c = pos2(rect.center().x, 24.);
        let hot = response.hovered() || response.has_focus();
        let locked = i == 2 && writing;
        if hot && !locked {
            painter.rect_filled(
                Rect::from_center_size(c, vec2(button - 4., 34.)),
                7.,
                if i == 2 {
                    Color32::from_rgb(196, 43, 53)
                } else {
                    p.high
                },
            );
        }
        let stroke = Stroke::new(
            1.4_f32,
            if locked {
                p.dim.gamma_multiply(0.35)
            } else if hot && i == 2 {
                Color32::WHITE
            } else {
                p.text
            },
        );
        let line = |a: Vec2, b: Vec2| {
            painter.line_segment([c + a, c + b], stroke);
        };
        match i {
            0 => line(vec2(-5.5, 0.), vec2(5.5, 0.)),
            1 => {
                if max {
                    painter.add(Shape::line(
                        vec![
                            c + vec2(-3., -3.),
                            c + vec2(-3., -6.),
                            c + vec2(6., -6.),
                            c + vec2(6., 3.),
                            c + vec2(3., 3.),
                        ],
                        stroke,
                    ));
                }
                painter.rect_stroke(
                    if max {
                        Rect::from_center_size(c + vec2(-1.5, 1.5), vec2(9., 9.))
                    } else {
                        Rect::from_center_size(c, vec2(11., 11.))
                    },
                    1.,
                    stroke,
                    StrokeKind::Middle,
                );
            }
            _ => {
                line(vec2(-5., -5.), vec2(5., 5.));
                line(vec2(-5., 5.), vec2(5., -5.));
            }
        }
        let name = match i {
            0 => "Minimizar",
            1 if max => "Restaurar",
            1 => "Maximizar",
            _ if locked => "Espera a que termine la escritura",
            _ => "Cerrar",
        };
        response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, !locked, name));
        if response.on_hover_text(name).clicked() && !locked {
            ui.ctx().send_viewport_cmd(match i {
                0 => ViewportCommand::Minimized(true),
                1 => ViewportCommand::Maximized(!max),
                _ => ViewportCommand::Close,
            });
        }
    }
    end - 12.
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_edges_and_corners_only() {
        use ResizeDirection::*;
        let r = Rect::from_min_size(Pos2::ZERO, vec2(550., 510.));
        for (x, y, dir) in [
            (1., 1., NorthWest),
            (545., 1., NorthEast),
            (1., 509., SouthWest),
            (549., 509., SouthEast),
            (300., 1., North),
            (300., 509., South),
            (2., 100., West),
            (548., 100., East),
        ] {
            assert_eq!(edge(r, pos2(x, y)).unwrap().0, dir);
        }
        for point in [
            pos2(540., 24.),
            pos2(200., 26.),
            pos2(200., 200.),
            pos2(-1., 10.),
        ] {
            assert!(edge(r, point).is_none());
        }
    }
    #[test]
    fn icon_full_size_with_alpha() {
        let i = icon();
        assert_eq!((i.width, i.height), (256, 256));
        assert_eq!(i.rgba[3], 0);
    }

    fn gesture(
        width: f32,
        x: f32,
        drag: bool,
        writing: bool,
        max: bool,
        double: bool,
    ) -> Vec<ViewportCommand> {
        let ctx = Context::default();
        appearance::fonts(&ctx);
        let mut app = Desktop {
            mutating: writing,
            tab: 2,
            ..Default::default()
        };
        let mut commands = Vec::new();
        let pos = pos2(x, 24.);
        let mut frames = vec![vec![], vec![eframe::egui::Event::PointerMoved(pos)]];
        for _ in 0..if double { 2 } else { 1 } {
            let button = |pressed| eframe::egui::Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frames.push(vec![button(true)]);
            if drag {
                frames.push(vec![eframe::egui::Event::PointerMoved(pos + vec2(30., 0.))]);
            }
            frames.push(vec![button(false)]);
        }
        for events in frames {
            let mut input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 530.))),
                events,
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&ViewportId::ROOT)
                .unwrap()
                .maximized = Some(max);
            let output = ctx.run(input, |ctx| app.top_bar(ctx, writing));
            commands.extend(
                output.viewport_output[&ViewportId::ROOT]
                    .commands
                    .iter()
                    .cloned(),
            );
        }
        commands
    }
    #[test]
    fn caption_clicks_drag_and_write_guard() {
        for (w, b) in [(560., 36.), (1280., 46.)] {
            let click = |n: f32, writing, max| {
                gesture(w, w - 5. - b * (n + 0.5), false, writing, max, false)
            };
            assert!(click(2., false, false)
                .iter()
                .any(|c| matches!(c, ViewportCommand::Minimized(true))));
            assert!(click(1., false, false)
                .iter()
                .any(|c| matches!(c, ViewportCommand::Maximized(true))));
            assert!(click(1., false, true)
                .iter()
                .any(|c| matches!(c, ViewportCommand::Maximized(false))));
            assert!(click(0., false, false)
                .iter()
                .any(|c| matches!(c, ViewportCommand::Close)));
            assert!(!click(0., true, false)
                .iter()
                .any(|c| matches!(c, ViewportCommand::Close)));
        }
        assert!(gesture(1280., 260., true, false, false, false)
            .iter()
            .any(|c| matches!(c, ViewportCommand::StartDrag)));
        assert!(gesture(1280., 260., false, false, false, true)
            .iter()
            .any(|c| matches!(c, ViewportCommand::Maximized(true))));
        assert!(!gesture(1280., 820., true, false, false, false)
            .iter()
            .any(|c| matches!(c, ViewportCommand::StartDrag)));
    }
}
#[cfg(windows)]
pub fn set_class_icons(hwnd: isize) {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }
    #[link(name = "user32")]
    extern "system" {
        fn LoadImageW(
            instance: isize,
            name: *const u16,
            kind: u32,
            w: i32,
            h: i32,
            flags: u32,
        ) -> isize;
        fn SetClassLongPtrW(window: isize, index: i32, value: isize) -> usize;
        fn GetSystemMetrics(index: i32) -> i32;
        fn SendMessageW(window: isize, msg: u32, w: usize, l: isize) -> isize;
    }
    // Shared resource handles remain valid for the class lifetime. Windows may ask
    // the class instead of the window for its taskbar or task switcher image.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        if module == 0 {
            return;
        }
        for (index, metric, kind) in [(-14, 11, 1), (-34, 49, 0)] {
            let size = GetSystemMetrics(metric);
            let handle = LoadImageW(module, 32512usize as *const u16, 1, size, size, 0x8000);
            if handle != 0 {
                SetClassLongPtrW(hwnd, index, handle);
                SendMessageW(hwnd, 0x80, kind, handle);
            }
        }
    }
}
