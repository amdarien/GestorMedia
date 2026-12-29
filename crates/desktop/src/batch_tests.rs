use super::*;
use gestormedia_core::{
    renamer::{self, build_preview},
    scanner::*,
};
use std::{fs, sync::atomic::AtomicUsize};
static NEXT: AtomicUsize = AtomicUsize::new(0);
struct Sample {
    root: PathBuf,
    dir: PathBuf,
}
impl Sample {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "gm-batch-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let dir = root.join("The Bible T1");
        fs::create_dir_all(&dir).unwrap();
        Self { root, dir }
    }
    fn add(&self, n: &str) {
        fs::write(self.dir.join(n), n).unwrap();
    }
    fn req(&self) -> RenamePreviewRequest {
        let s = scan_directory(&ScanOptions {
            directory: self.dir.display().to_string(),
            recursive: false,
            extensions: default_video_extensions(),
        })
        .unwrap();
        model::request(
            &s,
            model::suggested(&s),
            "{nombre} S{temp:02}E{cap:02}.{ext}".into(),
            1,
            false,
            &vec![true; s.files.len()],
        )
    }
    fn attach(
        &self,
        r: &mut RenamePreviewRequest,
        subs: bool,
        recover: bool,
    ) -> Result<(), String> {
        model::companions(r, self.dir.display().to_string(), true, subs, recover).map(|_| ())
    }
    fn db(&self) -> Store {
        Store::for_command(&self.root.join("db")).unwrap()
    }
}
impl Drop for Sample {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).unwrap();
    }
}
#[test]
fn the_bible_attachments_round_trip() {
    let s = Sample::new();
    let names = [
        "Biblia 1x01.mp4",
        "Biblia 1x01.nfo",
        "Biblia 1x01.es.srt",
        "Biblia 1x01.forced.ass",
        "Biblia 1x02.mkv",
        "BIBLIA 1x02.NFO",
        "tvshow.nfo",
        "season.nfo",
        "movie.nfo",
        "poster.jpg",
        "otra.nfo",
    ];
    for name in names {
        s.add(name)
    }
    let mut db = s.db();
    let mut req = s.req();
    s.attach(&mut req, true, false).unwrap();
    let p = build_preview(&req);
    assert_eq!(p.ready_count, 6);
    assert!(p.can_apply);
    let mut b = batch::Batch::default();
    b.preview(&p);
    assert_eq!(b.summary, "2 vídeos   ·   2 NFO   ·   2 subtítulos");
    let result = db.apply_checked(&req, Some(&p)).unwrap();
    for (to, from) in [
        ("The Bible S01E01.mp4", names[0]),
        ("The Bible S01E01.nfo", names[1]),
        ("The Bible S01E01.es.srt", names[2]),
        ("The Bible S01E01.forced.ass", names[3]),
        ("The Bible S01E02.NFO", names[5]),
    ] {
        assert_eq!(fs::read_to_string(s.dir.join(to)).unwrap(), from);
    }
    assert_eq!(db.undo(&result.batch.batch_id).unwrap(), 6);
    for name in names {
        assert_eq!(fs::read_to_string(s.dir.join(name)).unwrap(), name);
    }
}
#[test]
fn recover_only_explicit_unique_episode() {
    let s = Sample::new();
    for name in [
        "The Bible S01E03.mp4",
        "La Biblia 1x03.nfo",
        "Otra 2x03.nfo",
        "tvshow.nfo",
        "cover.nfo",
    ] {
        s.add(name)
    }
    let mut r = s.req();
    s.attach(&mut r, false, false).unwrap();
    assert_eq!(r.items.len(), 1);
    let mut r = s.req();
    s.attach(&mut r, false, true).unwrap();
    let p = build_preview(&r);
    assert_eq!(p.ready_count, 1);
    assert_eq!(p.items[1].target_name, "The Bible S01E03.nfo");
    let mut db = s.db();
    let done = db.apply_checked(&r, Some(&p)).unwrap();
    assert!(s.dir.join("The Bible S01E03.nfo").is_file());
    db.undo(&done.batch.batch_id).unwrap();
    s.add("Otro S01E03.mkv");
    let mut r = s.req();
    s.attach(&mut r, false, true).unwrap();
    assert_eq!(r.items.len(), 2);
}
#[test]
fn nfo_collision_never_overwrites() {
    let s = Sample::new();
    for name in ["Viejo 1x02.mp4", "Viejo 1x02.nfo", "The Bible S01E02.nfo"] {
        s.add(name)
    }
    let mut r = s.req();
    s.attach(&mut r, false, false).unwrap();
    let p = build_preview(&r);
    assert!(!p.can_apply);
    let mut batch = batch::Batch::default();
    batch.preview(&p);
    assert_eq!(batch.conflicts.len(), 1);
    assert!(s.db().apply_checked(&r, Some(&p)).is_err());
    assert!(s.dir.join("Viejo 1x02.mp4").exists());
    assert_eq!(
        fs::read_to_string(s.dir.join("The Bible S01E02.nfo")).unwrap(),
        "The Bible S01E02.nfo"
    );
}
#[test]
fn changed_after_preview() {
    let s = Sample::new();
    for n in ["Antiguo 1x01.mp4", "Antiguo 1x01.nfo"] {
        s.add(n)
    }
    let mut r = s.req();
    s.attach(&mut r, true, false).unwrap();
    let p = build_preview(&r);
    fs::write(s.dir.join("Antiguo 1x01.nfo"), "editado").unwrap();
    assert!(s.db().apply_checked(&r, Some(&p)).is_err());
    assert!(s.dir.join("Antiguo 1x01.mp4").exists());
}
#[test]
fn duplicated_basename_is_ambiguous() {
    let s = Sample::new();
    for n in ["A 1x01.mp4", "A 1x01.mkv", "A 1x01.nfo"] {
        s.add(n)
    }
    assert!(s.attach(&mut s.req(), false, false).is_err());
}
#[test]
fn selected_sequential_and_extras() {
    let s = Sample::new();
    for name in [
        "A 1x01.mp4",
        "A 1x01.nfo",
        "A 1x03.mp4",
        "A 1x03.nfo",
        "A 1x03.es.srt",
        "A 1x03.commentary.nfo",
    ] {
        s.add(name)
    }
    let mut r = s.req();
    r.items[0].enabled = false;
    r.start_number = 99;
    r.numbering_mode = renamer::NumberingMode::SequentialOnly;
    s.attach(&mut r, false, false).unwrap();
    let p = build_preview(&r);
    assert_eq!(p.ready_count, 2);
    assert_eq!(p.items[2].target_name, "The Bible S01E99.nfo");
    assert!(s.db().apply_checked(&r, Some(&p)).is_ok());
    assert!(s.dir.join("A 1x01.nfo").exists());
    assert!(s.dir.join("A 1x03.es.srt").exists());
}
#[test]
fn long_unicode_paths_and_multiple_lots() {
    let s = Sample::new();
    let mut db = s.db();
    let start = Instant::now();
    for i in 1..=12 {
        let name = format!("Árbol y corazón — {i} 1x{i:02}");
        s.add(&format!("{name}.mp4"));
        s.add(&format!("{name}.nfo"));
        let mut r = s.req();
        s.attach(&mut r, false, false).unwrap();
        let preview = build_preview(&r);
        assert_eq!(preview.ready_count, 2);
        db.apply_checked(&r, Some(&preview)).unwrap();
    }
    assert_eq!(db.page(0, 20).unwrap().0, 12);
    eprintln!("12 lotes consecutivos: {:?}", start.elapsed());
    let mut r = s.req();
    r.default_name = "Ó".repeat(270);
    assert!(!build_preview(&r).can_apply);
}
#[test]
fn recover_numbered_notes_only_in_one_season() {
    let s = Sample::new();
    for file in [
        "The Bible S01E04.mkv",
        "Anterior - 04.es.NFO",
        "2024.nfo",
        "tvshow.nfo",
        "04.nfo",
    ] {
        s.add(file)
    }
    let mut r = s.req();
    assert_eq!(
        model::companions(&mut r, s.dir.display().to_string(), true, false, true)
            .unwrap()
            .len(),
        1
    );
    let p = build_preview(&r);
    assert_eq!(p.ready_count, 2);
    assert!(p
        .items
        .iter()
        .any(|i| i.target_name == "The Bible S01E04.es.NFO"));
    s.add("The Bible S02E04.mkv");
    let mut r = s.req();
    s.attach(&mut r, false, true).unwrap();
    assert_eq!(r.items.len(), 2);
}
#[test]
fn recovery_cannot_replace_two_old_notes_with_one() {
    let s = Sample::new();
    for file in ["The Bible S01E04.mkv", "Anterior 1x04.nfo", "04.nfo"] {
        s.add(file)
    }
    let mut r = s.req();
    s.attach(&mut r, false, true).unwrap();
    let p = build_preview(&r);
    assert!(!p.can_apply);
    assert!(s.db().apply_checked(&r, Some(&p)).is_err());
    assert!(!s.dir.join("The Bible S01E04.nfo").exists());
}
fn live_app(sample: &Sample) -> Desktop {
    let scan = scan_directory(&ScanOptions {
        directory: sample.dir.display().to_string(),
        recursive: false,
        extensions: default_video_extensions(),
    })
    .unwrap();
    let n = scan.files.len();
    let mut app = Desktop {
        tab: 2,
        title: "The Bible".into(),
        season: 1,
        pattern: "{nombre} S{temp:02}E{cap:02}.{ext}".into(),
        scan: Some(scan),
        selected: vec![true; n],
        corrections: vec![String::new(); n],
        ..Default::default()
    };
    app.batch.reset(n);
    app
}
fn wait_preview(app: &mut Desktop, ctx: &Context) {
    for _ in 0..500 {
        app.preview_tick(ctx, false);
        if app.preview.is_some() || !app.batch.error.is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    panic!("No se actualizó la vista previa");
}
#[test]
fn live_preview_rejects_stale_results_and_updates_notes() {
    let s = Sample::new();
    s.add("Viejo 1x02.mp4");
    s.add("Viejo 1x02.nfo");
    let mut app = live_app(&s);
    let ctx = Context::default();
    app.preview_tick(&ctx, false);
    app.title = "Nuevo".into();
    app.preview_tick(&ctx, true);
    app.corrections[0] = "5".into();
    app.preview_tick(&ctx, true);
    assert!(app.preview.is_none());
    wait_preview(&mut app, &ctx);
    let (_, p) = app.preview.as_ref().unwrap();
    assert_eq!(p.items[0].target_name, "Nuevo S01E05.mp4");
    assert_eq!(p.items[1].target_name, "Nuevo S01E05.nfo");
    app.selected[0] = false;
    app.preview_tick(&ctx, true);
    wait_preview(&mut app, &ctx);
    assert!(!app.preview.as_ref().unwrap().1.can_apply);
    assert!(s.dir.join("Viejo 1x02.nfo").exists());
}
#[test]
fn live_movie_pattern_and_invalid_input() {
    let s = Sample::new();
    s.add("211 [2018] 1080p.mpg");
    let mut app = live_app(&s);
    let ctx = Context::default();
    app.title = "211".into();
    app.pattern = "{nombre} ({año}) {calidad}.{ext}".into();
    wait_preview(&mut app, &ctx);
    assert_eq!(
        app.preview.as_ref().unwrap().1.items[0].target_name,
        "211 (2018) 1080p.mpg"
    );
    app.pattern.clear();
    app.preview_tick(&ctx, true);
    wait_preview(&mut app, &ctx);
    assert!(app.preview.is_none() && !app.batch.error.is_empty());
}
#[test]
fn gaps_create_only_missing_and_preserve_user_notes() {
    let s = Sample::new();
    for n in [1, 2, 3, 5, 6, 7] {
        s.add(&format!("Tiro de Gracia 1x{n:02}.mp4"));
    }
    let mut req = s.req();
    req.default_name = "Tiro de Gracia".into();
    let p = build_preview(&req);
    let notes = gestormedia_core::history::missing_notes(&req, &p);
    assert_eq!(notes, vec![s.dir.join("Tiro de Gracia S01E04.txt")]);
    let mut db = s.db();
    let (r, count) = db.apply_with_notes(&req, &p, &notes).unwrap();
    assert_eq!(count, 1);
    assert!(notes[0].is_file());
    db.undo(&r.batch.batch_id).unwrap();
    assert!(!notes[0].exists());
    fs::write(&notes[0], "Personal").unwrap();
    assert!(gestormedia_core::history::missing_notes(&req, &p).is_empty());
    assert!(db.apply_with_notes(&req, &p, &notes).is_err());
    assert_eq!(fs::read_to_string(&notes[0]).unwrap(), "Personal");
}
#[test]
fn already_renamed_only_notes_and_edited_copy() {
    let s = Sample::new();
    for n in [1, 3, 5] {
        s.add(&format!("The Bible S01E{n:02}.mkv"));
    }
    let req = s.req();
    let p = build_preview(&req);
    assert_eq!(p.ready_count, 0);
    let notes = gestormedia_core::history::missing_notes(&req, &p);
    let mut db = s.db();
    let (r, count) = db.apply_with_notes(&req, &p, &notes).unwrap();
    assert_eq!(count, 2);
    fs::write(&notes[0], "Revisión").unwrap();
    db.undo(&r.batch.batch_id).unwrap();
    assert!(notes[0].exists() && !notes[1].exists());
}
#[test]
fn error_first_and_reversible() {
    let s = Sample::new();
    s.add("A 1x01.mp4");
    s.add("B 1x02.mp4");
    s.add("C 1x02.mp4");
    let req = s.req();
    let p = build_preview(&req);
    let mut b = batch::Batch::default();
    b.preview(&p);
    let mut groups = rename_view::groups::Groups::default();
    groups.index(&req, &p);
    assert_eq!(groups.rows, vec![1, 2, 0]);
    assert_eq!(b.conflicts.len(), 2);
    let mut db = s.db();
    let dest = db.to_error(&req.items[1]).unwrap();
    assert!(PathBuf::from(dest).is_file());
    let id = db.page(0, 1).unwrap().1[0].batch_id.clone();
    db.undo(&id).unwrap();
    assert!(s.dir.join("B 1x02.mp4").is_file());
    s.add("Error/B 1x02.mp4");
    assert!(db.to_error(&req.items[1]).is_err());
    assert_eq!(
        fs::read_to_string(s.dir.join("B 1x02.mp4")).unwrap(),
        "B 1x02.mp4"
    );
}
#[test]
fn txt_preferences_and_seasons() {
    let s = Sample::new();
    for name in [
        "Serie 1x01.mkv",
        "Serie 1x03.mkv",
        "Serie 2x05.mkv",
        "Serie 2x07.mkv",
    ] {
        s.add(name);
    }
    let mut app = live_app(&s);
    let ctx = Context::default();
    wait_preview(&mut app, &ctx);
    assert_eq!(app.batch.notes.len(), 2);
    assert!(app.batch.notes[1].ends_with("The Bible S02E06.txt"));
    app.prefs.write_gaps = false;
    app.preview_tick(&ctx, true);
    wait_preview(&mut app, &ctx);
    assert!(app.batch.notes.is_empty());
}
#[test]
fn numbered_title_gap() {
    let s = Sample::new();
    for n in [1, 2, 3, 5, 6, 7] {
        s.add(&format!("{n} Tiro de Gracia.mp4"));
    }
    let mut r = s.req();
    r.default_name = "Tiro de Gracia".into();
    let p = build_preview(&r);
    assert_eq!(
        gestormedia_core::history::missing_notes(&r, &p),
        vec![s.dir.join("Tiro de Gracia S01E04.txt")]
    );
}
#[test]
fn collapsed_groups_and_manual_nfo_round_trip() {
    let s = Sample::new();
    for file in [
        "116 Familia.mpg",
        "116 Familia.nfo",
        "116 Familia.es.srt",
        "117 Familia.mpg",
        "Otra.es.NFO",
        "tvshow.nfo",
    ] {
        s.add(file);
    }
    let mut req = s.req();
    let pending =
        model::companions(&mut req, s.dir.display().to_string(), true, true, false).unwrap();
    assert_eq!(pending, ["Otra.es.NFO"]);
    let p = build_preview(&req);
    let mut groups = rename_view::groups::Groups::default();
    groups.index(&req, &p);
    assert_eq!(groups.rows, [0, 3]);
    groups.expanded.insert(0);
    groups.rebuild(&p);
    assert_eq!(groups.rows, [0, 1, 2, 3]);
    groups.expanded.clear();
    groups.rebuild(&p);
    assert_eq!(groups.rows, [0, 3]);
    let mut req = s.req();
    groups
        .links
        .insert(pending[0].clone(), req.items[1].source_path.clone());
    assert!(model::companions_with_links(
        &mut req,
        s.dir.display().to_string(),
        true,
        true,
        false,
        &groups.links
    )
    .unwrap()
    .is_empty());
    let p = build_preview(&req);
    assert!(p.can_apply);
    assert!(p.items[4].target_name.ends_with(".es.NFO"));
    assert_eq!(p.items[4].effective_episode, p.items[3].effective_episode);
    let mut db = s.db();
    let done = db.apply_checked(&req, Some(&p)).unwrap();
    assert_eq!(
        fs::read_to_string(&p.items[4].target_path).unwrap(),
        "Otra.es.NFO"
    );
    db.undo(&done.batch.batch_id).unwrap();
    for i in p.items {
        assert!(PathBuf::from(i.source_path).is_file());
    }
}
#[test]
fn conflicting_attachment_expands_its_group_first() {
    let s = Sample::new();
    for file in ["A 1x01.mpg", "B 1x02.mpg", "B 1x02.nfo", "Otra.nfo"] {
        s.add(file);
    }
    let mut req = s.req();
    let mut groups = rename_view::groups::Groups::default();
    groups
        .links
        .insert("Otra.nfo".into(), req.items[1].source_path.clone());
    model::companions_with_links(
        &mut req,
        s.dir.display().to_string(),
        true,
        true,
        false,
        &groups.links,
    )
    .unwrap();
    let p = build_preview(&req);
    assert!(!p.can_apply);
    groups.index(&req, &p);
    assert_eq!(groups.rows, [1, 2, 3, 0]);
    assert_eq!(p.conflict_count, 2);
}
#[test]
fn nfo_picker_keyboard_and_search() {
    use eframe::egui::Event as Input;
    let s = Sample::new();
    s.add("Uno 1x01.mpg");
    s.add("Dos 1x02.mpg");
    s.add("Otro.nfo");
    s.add("Ficha.nfo");
    let mut app = live_app(&s);
    let ctx = Context::default();
    wait_preview(&mut app, &ctx);
    let scan = app.scan.as_ref().unwrap();
    let mut g = rename_view::groups::Groups::default();
    g.show();
    let frame = |g: &mut rename_view::groups::Groups, events| {
        let mut changed = false;
        let _ = ctx.run(
            RawInput {
                events,
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(560., 530.))),
                ..Default::default()
            },
            |ctx| {
                changed |= g.dialog(ctx, &app.batch, scan, &app.selected);
            },
        );
        changed
    };
    for _ in 0..3 {
        frame(&mut g, vec![]);
    }
    let key = |key| {
        [true, false]
            .map(|pressed| Input::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .to_vec()
    };
    for q in ["Otro", "Uno"] {
        frame(&mut g, vec![]);
        frame(&mut g, vec![Input::Text(q.into())]);
        frame(&mut g, key(Key::Tab));
        frame(&mut g, vec![]);
        frame(&mut g, key(Key::Enter));
    }
    assert_eq!(
        g.links.get("Otro.nfo"),
        Some(&s.dir.join("Uno 1x01.mpg").display().to_string())
    );
    assert!(!g.open);
}

#[test]
fn seasons_parent_preview_apply_undo() {
    let s = Sample::new();
    let root = s.root.join("Vivir sin permiso");
    let dirs = [
        root.join("Vivir sin permiso t 1"),
        root.join("Vviir sin permiso 2"),
    ];
    for d in &dirs {
        fs::create_dir_all(d).unwrap();
        for name in ["01.mpg", "01.nfo", "01.es.srt", "03.mpg", "Otra.nfo"] {
            fs::write(d.join(name), name).unwrap();
        }
    }
    for extra in ["Error", "Extras", "Otra serie T1"] {
        fs::create_dir_all(root.join(extra)).unwrap();
        fs::write(root.join(extra).join("04.mpg"), "extra").unwrap();
    }
    let mut app = Desktop {
        smoke: true,
        tab: 2,
        subtitles: true,
        season: 1,
        pattern: "{nombre} S{temp:02}E{cap:02}.{ext}".into(),
        ..Default::default()
    };
    let ctx = Context::default();
    app.open_seasons(vec![root.clone()]);
    for _ in 0..500 {
        app.poll(&ctx);
        if app.rx.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(app.title, "Vivir sin permiso");
    let works = model::group(&app.scan.as_ref().unwrap().files);
    assert_eq!(works.len(), 1);
    assert_eq!(works[0].seasons.len(), 2);
    assert_eq!(app.selected.len(), 4);
    wait_preview(&mut app, &ctx);
    let (req, p) = app.preview.as_ref().unwrap();
    assert!(p.can_apply);
    assert_eq!(p.ready_count, 8);
    let mut groups = rename_view::groups::Groups::default();
    groups.index(req, p);
    assert_eq!(groups.headings.len(), 2);
    assert_eq!(app.batch.unmatched.len(), 2);
    assert_ne!(app.batch.unmatched[0], app.batch.unmatched[1]);
    let mut db = s.db();
    let (done, n) = db.apply_with_notes(req, p, &app.batch.notes).unwrap();
    assert_eq!(n, 2);
    for (i, dir) in dirs.iter().enumerate() {
        for ext in ["mpg", "nfo", "es.srt"] {
            assert!(dir
                .join(format!("Vivir sin permiso S0{}E01.{ext}", i + 1))
                .exists());
        }
        assert!(dir
            .join(format!("Vivir sin permiso S0{}E02.txt", i + 1))
            .exists());
        assert!(dir.join("Otra.nfo").exists());
    }
    db.undo(&done.batch.batch_id).unwrap();
    for item in &p.items {
        assert!(PathBuf::from(&item.source_path).exists());
    }
    assert!(app.batch.notes.iter().all(|p| !p.exists()));
}
#[test]
fn selected_folders_reset_numbering_and_scope() {
    let s = Sample::new();
    let root = s.root.join("Serie");
    let dirs = [root.join("Temporada 10"), root.join("T2"), root.join("T3")];
    for dir in &dirs {
        fs::create_dir_all(dir).unwrap();
        for n in ["a.mkv", "b.mkv"] {
            fs::write(dir.join(n), n).unwrap();
        }
    }
    let (scan, scopes) = seasons::scan(
        &root.display().to_string(),
        &dirs[..2],
        &|| true,
        &|_, _, _| {},
        &mut vec![],
    )
    .unwrap();
    assert_eq!(scopes.len(), 2);
    assert_eq!(scan.files.len(), 4);
    let mut req = model::request(
        &scan,
        "Serie".into(),
        "{nombre} S{temp:02}E{cap:02}.{ext}".into(),
        1,
        true,
        &[true; 4],
    );
    req.start_number = 7;
    seasons::prepare(&mut req, &scan, true);
    let p = build_preview(&req);
    assert_eq!(
        p.items
            .iter()
            .map(|i| (i.effective_season, i.effective_episode))
            .collect::<Vec<_>>(),
        [(2, 7), (2, 8), (10, 7), (10, 8)]
    );
}
#[test]
fn season_list_in_parent_name() {
    let s = Sample::new();
    let root = s.root.join("serie de prueba 1,2");
    let mut dirs = vec![];
    for (season, count, ext) in [(1, 13, "avi"), (2, 10, "mpg")] {
        let dir = root.join(format!("Serie de prueba T {season}"));
        fs::create_dir_all(&dir).unwrap();
        for ep in 1..=count {
            for suffix in [ext, "nfo"] {
                fs::write(
                    dir.join(format!("{season:02}x{ep:02} Serie de prueba.{suffix}")),
                    "fixture",
                )
                .unwrap();
            }
        }
        dirs.push(dir);
    }
    let base = root.display().to_string();
    for paths in [&[][..], dirs.as_slice()] {
        let (scan, _) = seasons::scan(&base, paths, &|| true, &|_, _, _| {}, &mut vec![]).unwrap();
        assert_eq!(scan.files.len(), 23);
        assert_eq!(model::suggested(&scan), "Serie de prueba");
        let mut req = model::request(
            &scan,
            model::suggested(&scan),
            "{nombre} S{temp:02}E{cap:02}.{ext}".into(),
            1,
            false,
            &[true; 23],
        );
        seasons::prepare(&mut req, &scan, false);
        assert!(model::companions(&mut req, base.clone(), true, true, false)
            .unwrap()
            .is_empty());
        let p = build_preview(&req);
        assert!(p.can_apply);
        assert_eq!(p.ready_count, 46);
        let mut groups = rename_view::groups::Groups::default();
        groups.index(&req, &p);
        assert_eq!(groups.headings.len(), 2);
        let mut db = s.db();
        let done = db.apply_checked(&req, Some(&p)).unwrap();
        assert!(dirs[0].join("Serie de prueba S01E13.avi").exists());
        assert!(dirs[1].join("Serie de prueba S02E10.mpg").exists());
        assert!(dirs[1].join("Serie de prueba S02E10.nfo").exists());
        db.undo(&done.batch.batch_id).unwrap();
        assert!(p
            .items
            .iter()
            .all(|i| PathBuf::from(&i.source_path).exists()));
    }
    assert_eq!(model::series_base("Serie 1, 2, 10"), "Serie");
    assert_eq!(model::series_base("Serie 2020"), "Serie 2020");
    assert_eq!(model::series_base("Una, dos"), "Una, dos");
}

#[test]
fn picker_detects_seasons_and_lists_other_folders() {
    let sample = Sample::new();
    let root = sample.root.join("Serie 1,2");
    for folder in ["Serie T 1", "Serie T 2", "Extras"] {
        let dir = root.join(folder);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("01.mpg"), "video").unwrap();
        fs::write(dir.join("01.nfo"), "nfo").unwrap();
    }
    let mut app = Desktop {
        tab: 2,
        smoke: true,
        pattern: "{nombre} S{temp:02}E{cap:02}.{ext}".into(),
        ..Default::default()
    };
    let ctx = Context::default();
    app.start("Eligiendo carpeta", move |_, _| {
        Ok(Event::ScanFolder(Some(root)))
    });
    for _ in 0..500 {
        app.poll(&ctx);
        if app.rx.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    assert_eq!(app.batch.children.len(), 3);
    assert_eq!(app.batch.children.iter().filter(|(_, on)| *on).count(), 2);
    wait_preview(&mut app, &ctx);
    let p = &app.preview.as_ref().unwrap().1;
    assert_eq!(p.ready_count, 4);
    assert_eq!(p.items[0].target_name, "Serie S01E01.mpg");
    assert_eq!(p.items[2].target_name, "Serie S02E01.mpg");
}

#[test]
fn free_limit_keeps_preview_and_all_51_files() {
    let sample = Sample::new();
    for n in 1..=51 {
        sample.add(&format!("Biblia 1x{n:02}.mp4"))
    }
    let mut req = sample.req();
    let preview = build_preview(&req);
    assert_eq!(preview.ready_count, 51);
    let mut app = Desktop {
        preview: Some((Box::new(req.clone()), preview)),
        ..Default::default()
    };
    app.change(false);
    assert!(app.rx.is_none() && app.preview.is_some());
    assert!(app.limit_notice.contains("51"));
    for n in 1..=51 {
        assert!(sample.dir.join(format!("Biblia 1x{n:02}.mp4")).exists())
    }
    req.items[0].enabled = false;
    let preview = build_preview(&req);
    let mut permit = license::reserve(preview.ready_count).unwrap();
    let mut db = sample.db();
    let result = db.apply_checked(&req, Some(&preview)).unwrap();
    permit.completed(result.renamed_count);
    assert_eq!(result.renamed_count, 50);
    assert_eq!(db.undo(&result.batch.batch_id).unwrap(), 50);
}

#[test]
fn subtitles_left_out_are_counted() {
    let s = Sample::new();
    for name in [
        "Biblia 1x01.mp4",
        "Biblia 1x01.es.srt",
        "Biblia 1x01.ASS",
        "Biblia 1x02.mp4",
        "Biblia 1x02.txt",
        "Otra 1x01.srt",
    ] {
        s.add(name);
    }
    let mut req = s.req();
    assert_eq!(model::loose_subtitles(&build_preview(&req)), 2);
    // A video outside the batch keeps its name, so its subtitles are fine.
    req.items[0].enabled = false;
    assert_eq!(model::loose_subtitles(&build_preview(&req)), 0);
}

#[test]
fn stopped_transfer_only_resets_the_view_if_something_moved() {
    let s = Sample::new();
    s.add("Biblia 1x01.mp4");
    let scan = scan_directory(&ScanOptions {
        directory: s.dir.display().to_string(),
        recursive: false,
        extensions: default_video_extensions(),
    })
    .unwrap();
    let file = scan.files[0].clone();
    let mut app = Desktop {
        tab: 5,
        scan: Some(scan),
        ..Default::default()
    };
    let ctx = Context::default();
    for moved in [0, 1] {
        let library = (moved == 1)
            .then(|| store::Update::Delta(Default::default(), vec![file.clone()]));
        app.start(tools::TRANSFER, move |_, _| {
            Ok(Event::Tool(tools::Output::Moved(
                moved,
                "Traslado en pausa.".into(),
                library,
                vec![],
            )))
        });
        while app.rx.is_some() {
            app.poll(&ctx);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(app.status, "Traslado en pausa.");
        assert_eq!(app.scan.is_some(), moved == 0);
        assert_eq!(app.library_data.works.len(), moved);
    }
}

#[test]
fn unread_preferences_are_not_replaced() {
    let mut app = Desktop::default();
    let mut next = app.prefs.clone();
    next.prefer_list = true;
    app.persist(next);
    assert!(app.prefs.prefer_list);
    assert!(app.status.contains("No se pudieron leer"));
}

#[test]
fn sizes_and_plurals() {
    assert_eq!(bytes(0), "0 B");
    assert_eq!(bytes(1536), "1.5 KB");
    assert_eq!(bytes(5 << 20), "5.0 MB");
    assert_eq!(bytes(1 << 30), "1.0 GB");
    assert_eq!(bytes(2 << 40), "2.00 TB");
    assert_eq!(count(1, "archivo"), "1 archivo");
    assert_eq!(count(0, "archivo"), "0 archivos");
}

#[test]
fn new_controls_show_focus_and_work_with_the_keyboard() {
    let ctx = Context::default();
    let (mut on, mut closed) = (false, 0);
    let mut frame = |key: Option<Key>| {
        let events = key
            .into_iter()
            .flat_map(|key| [true, false].map(|pressed| (key, pressed)))
            .map(|(key, pressed)| eframe::egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .collect();
        let out = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    theme::check(ui, &mut on, "Incluir");
                    closed += usize::from(theme::dismiss(ui, "Cerrar carpeta").clicked());
                });
            },
        );
        let ring = out.shapes.iter().any(|s| match &s.shape {
            Shape::Rect(r) => r.stroke.width >= 2.,
            _ => false,
        });
        (ring, on, closed)
    };
    assert_eq!(frame(None), (false, false, 0));
    frame(Some(Key::Tab));
    assert!(frame(None).0, "checkbox focus");
    frame(Some(Key::Space));
    assert!(frame(None).1);
    frame(Some(Key::Tab));
    assert!(frame(None).0, "close focus");
    frame(Some(Key::Enter));
    assert_eq!(frame(None).2, 1);
}
