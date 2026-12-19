use super::*;
use std::collections::{BTreeMap, VecDeque};

#[derive(Default, Clone, Copy)]
struct Reading {
    idle: u64,
    total: u64,
    process: u64,
    ram: u64,
    used: u64,
    resident: u64,
}
#[cfg(windows)]
fn read() -> Option<Reading> {
    use windows::Win32::{
        Foundation::FILETIME,
        System::{ProcessStatus::*, SystemInformation::*, Threading::*},
    };
    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let mut proc = PROCESS_MEMORY_COUNTERS::default();
    let mut times = [FILETIME::default(); 7];
    let [idle, kernel, user, start, end, pk, pu] = &mut times;
    // Each pointer refers to a live output buffer for the duration of the call.
    unsafe {
        GetSystemTimes(Some(idle), Some(kernel), Some(user)).ok()?;
        GetProcessTimes(GetCurrentProcess(), start, end, pk, pu).ok()?;
        GlobalMemoryStatusEx(&mut mem).ok()?;
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut proc,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        )
        .ok()
        .ok()?;
    }
    let [idle, k, u, _, _, pk, pu] =
        times.map(|v| (u64::from(v.dwHighDateTime) << 32) | u64::from(v.dwLowDateTime));
    Some(Reading {
        idle,
        total: k + u,
        process: pk + pu,
        ram: mem.ullTotalPhys,
        used: mem.ullTotalPhys.saturating_sub(mem.ullAvailPhys),
        resident: proc.WorkingSetSize as u64,
    })
}
#[cfg(not(windows))]
fn read() -> Option<Reading> {
    None
}
fn delta(a: Reading, b: Reading) -> Option<(f32, f32)> {
    let total = b.total.checked_sub(a.total)?;
    if total == 0 {
        return None;
    }
    let pct = |v: u64| 100. * v.min(total) as f32 / total as f32;
    Some((
        pct(total.saturating_sub(b.idle.checked_sub(a.idle)?)),
        pct(b.process.checked_sub(a.process)?),
    ))
}
#[derive(Default)]
pub struct Monitor {
    last: Option<(Instant, Reading)>,
    samples: VecDeque<[f32; 3]>,
    tasks: VecDeque<(String, u128, Option<usize>, bool)>,
    disks: Option<BTreeMap<String, (usize, u64)>>,
    paused: bool,
    pub overlay: bool,
}
impl Monitor {
    pub fn record(&mut self, name: &str, ms: u128, event: &Event) {
        let n = match event {
            Event::Scan(s, ..) => {
                self.disks = None;
                Some(s.files.len())
            }
            Event::Changed(n, ..) => {
                self.disks = None;
                Some(*n)
            }
            Event::Init(..) => {
                self.disks = None;
                None
            }
            Event::Duplicates(r) => Some(r.scanned),
            Event::Preview(_, p) => Some(p.items.len()),
            Event::Imported(n, ..) => Some(*n),
            Event::Folder(_) | Event::ScanFolder(_) | Event::Progress(..) => return,
            _ => None,
        };
        self.tasks
            .push_front((name.to_owned(), ms, n, matches!(event, Event::Error(_))));
        self.tasks.truncate(15);
    }
    pub fn warming(&self) -> bool {
        self.samples.len() < 5
    }
    fn tick(&mut self, ctx: &Context) {
        if self.paused {
            return;
        }
        let now = Instant::now();
        if let Some((t, _)) = self.last {
            let age = now.duration_since(t);
            if age < Duration::from_secs(1) {
                ctx.request_repaint_after(Duration::from_secs(1) - age);
                return;
            }
            if age > Duration::from_secs(3) {
                self.samples.clear();
                self.last = None;
            }
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        let Some(r) = read() else {
            self.last = None;
            self.samples.clear();
            return;
        };
        if let Some((_, prev)) = self.last {
            if let Some((cpu, app)) = delta(prev, r) {
                self.samples
                    .push_back([cpu, app, 100. * r.used as f32 / r.ram.max(1) as f32]);
                if self.samples.len() > 60 {
                    self.samples.pop_front();
                }
            }
        }
        self.last = Some((now, r));
    }
}
impl Desktop {
    pub fn performance(&mut self, ui: &mut Ui) {
        let m = &mut self.monitor;
        m.tick(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(if m.paused {
                    "Reanudar"
                } else {
                    "Pausar medición"
                })
                .clicked()
            {
                m.paused = !m.paused;
                if !m.paused {
                    m.last = None;
                    m.samples.clear();
                    ui.ctx().request_repaint();
                }
            }
            muted(
                ui,
                if m.paused {
                    "Medición en pausa"
                } else {
                    "Último minuto   ·   una muestra por segundo"
                },
            );
        });
        card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some((_, r)) = m.last {
                let colors = [
                    ACCENT,
                    Color32::from_rgb(252, 185, 110),
                    Color32::from_rgb(165, 155, 250),
                ];
                let values = m.samples.back();
                ui.columns(3, |cols| {
                    for (i, title) in ["CPU del equipo", "CPU de la app", "Memoria en uso"]
                        .iter()
                        .enumerate()
                    {
                        let col = &mut cols[i];
                        col.colored_label(colors[i], *title);
                        col.label(
                            RichText::new(
                                values.map_or_else(|| "…".into(), |v| format!("{:.1} %", v[i])),
                            )
                            .font(FontId::new(23., theme::heading(col))),
                        );
                    }
                });
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 108.), Sense::hover());
                let p = ui.painter_at(rect);
                if values.is_none() {
                    p.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "Midiendo el uso del equipo…",
                        FontId::proportional(14.),
                        DIM,
                    );
                }
                for i in 0..=4 {
                    p.hline(
                        rect.x_range(),
                        rect.top() + rect.height() * i as f32 / 4.,
                        Stroke::new(1_f32, LINE),
                    );
                }
                for (i, color) in colors.iter().enumerate() {
                    let points = m
                        .samples
                        .iter()
                        .rev()
                        .enumerate()
                        .map(|(n, v)| {
                            pos2(
                                rect.right()
                                    - rect.width() * n as f32
                                        / (m.samples.len().saturating_sub(1).max(1) as f32),
                                rect.bottom() - 2. - (rect.height() - 4.) * v[i] / 100.,
                            )
                        })
                        .collect::<Vec<_>>();
                    if let Some(point) = points.first() {
                        p.circle_filled(*point, 3., *color);
                    }
                    if points.len() > 1 {
                        p.add(Shape::line(points, Stroke::new(2_f32, *color)));
                    }
                }
                muted(
                    ui,
                    format!(
                        "RAM del equipo   {} de {}     ·     GestorMedia   {}",
                        bytes(r.used),
                        bytes(r.ram),
                        bytes(r.resident)
                    ),
                );
            } else {
                muted(
                    ui,
                    "Sin lectura del sistema. Las estadísticas locales siguen disponibles.",
                );
            }
        });
        ui.add_space(6.);
        ui.heading("Almacenamiento");
        let disks = m.disks.get_or_insert_with(|| {
            let mut map = BTreeMap::new();
            for f in &self.library_data.files {
                let root = std::path::Path::new(&f.full_path)
                    .components()
                    .next()
                    .map(|p| p.as_os_str().to_string_lossy().to_uppercase())
                    .unwrap_or_default();
                let pair = map.entry(root).or_insert((0usize, 0u64));
                pair.0 += 1;
                pair.1 = pair.1.saturating_add(f.size_bytes);
            }
            map
        });
        for d in &self.drives {
            let key = d.root.trim_end_matches(['\\', '/']).to_uppercase();
            let (count, size) = disks.get(&key).copied().unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{}  {}", d.root, d.label));
                muted(
                    ui,
                    format!("{count} vídeos   ·   {} indexados", bytes(size)),
                );
                if d.unavailable {
                    muted(ui, "Sin conexión")
                } else if d.total > 0 {
                    muted(
                        ui,
                        format!("{} libres de {}", bytes(d.free), bytes(d.total)),
                    )
                }
            });
            if d.total > 0 && !d.unavailable {
                ui.add(
                    ProgressBar::new(1. - d.free as f32 / d.total as f32)
                        .desired_height(5.)
                        .fill(ACCENT),
                );
            }
        }
        for (root, (count, size)) in disks.iter().filter(|(root, _)| {
            !self.drives.iter().any(|d| {
                d.root
                    .trim_end_matches(['\\', '/'])
                    .eq_ignore_ascii_case(root)
            })
        }) {
            muted(
                ui,
                format!(
                    "{root}   ·   {count} vídeos   ·   {} indexados   ·   Sin conexión",
                    bytes(*size)
                ),
            );
        }
        ui.add_space(6.);
        ui.heading("Actividad de esta sesión");
        for (name, ms, n, failed) in &m.tasks {
            ui.horizontal_wrapped(|ui| {
                ui.label(name);
                muted(ui, format!("{ms} ms"));
                if *failed {
                    ui.colored_label(Color32::LIGHT_RED, "Interrumpida");
                } else if let Some(n) = n {
                    muted(ui, format!("{n} elementos"));
                    if *ms > 0 && *n > 0 {
                        ui.colored_label(
                            ACCENT,
                            format!("{:.1} por segundo", *n as f64 * 1000. / *ms as f64),
                        );
                    }
                }
            });
            ui.separator();
        }
    }
}
#[test]
fn cpu_uses_deltas() {
    let a = Reading {
        idle: 20,
        total: 100,
        process: 2,
        ..Default::default()
    };
    let b = Reading {
        idle: 80,
        total: 200,
        process: 7,
        ..Default::default()
    };
    assert_eq!(delta(a, b), Some((40., 5.)));
    assert_eq!(delta(a, a), None);
    assert_eq!(delta(b, a), None);
    #[cfg(windows)]
    assert!(read().unwrap().ram > 0);
}
