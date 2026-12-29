// Windows limits plain paths to 260 characters. The temporary name of a rename adds
// 51 characters, so a valid path can exceed the limit only while it is being changed.
use gestormedia_core::{
    cleanup,
    history::{signature, Store},
    inventory,
    renamer::{NumberingMode, RenameItemInput, RenamePreviewRequest},
    scanner::{default_video_extensions, scan_directory, ScanOptions},
    template::TextCaseMode,
    transfer::{self, Item},
};
use std::{fs, path::PathBuf};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

struct Sample(PathBuf);
impl Sample {
    fn new() -> Result<Self> {
        let root = std::env::current_dir()?.join(uuid::Uuid::new_v4().to_string());
        fs::create_dir(&root)?;
        Ok(Self(root))
    }
    // A folder whose own path has exactly the requested length.
    fn deep(&self, name: &str, length: usize) -> Result<PathBuf> {
        let mut dir = self.0.join(name);
        loop {
            let left = length - dir.to_string_lossy().encode_utf16().count();
            if left == 0 {
                break;
            }
            // Never leave a single character, which could not hold a separator and a name.
            let part = match left - 1 {
                n if n <= 40 => n,
                41 => 39,
                _ => 40,
            };
            dir.push("ñ".repeat(part));
        }
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }
}
impl Drop for Sample {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn request(dir: &std::path::Path, title: &str) -> Result<RenamePreviewRequest> {
    let scan = scan_directory(&ScanOptions {
        directory: dir.display().to_string(),
        recursive: false,
        extensions: default_video_extensions(),
    })?;
    assert!(scan.warnings.is_empty());
    Ok(RenamePreviewRequest {
        organize: false,
        preserve_ext: true,
        pattern: "{nombre} S{temp:02}E{cap:02}.{ext}".into(),
        default_season: 1,
        default_name: title.into(),
        use_batch_name: true,
        use_batch_season: true,
        numbering_mode: NumberingMode::DetectedOrSequential,
        start_number: 1,
        case_mode: TextCaseMode::Original,
        find_text: String::new(),
        replace_text: String::new(),
        prefix: String::new(),
        suffix: String::new(),
        items: scan
            .files
            .iter()
            .map(|f| RenameItemInput {
                id: f.id.clone(),
                source_path: f.full_path.clone(),
                signature: f.signature.clone(),
                companion_suffix: None,
                season_override: None,
                episode_override: None,
                name_override: None,
                detected_season: f.detected.season,
                detected_episode: f.detected.episode,
                detected_name: f.detected.name.clone(),
                enabled: true,
            })
            .collect(),
    })
}

#[test]
fn rename_and_undo() -> Result<()> {
    let s = Sample::new()?;
    // 1. Both names fit in 260 characters, but the temporary one does not.
    // 2. The folder fits and the new name does not.
    for (name, length, title) in [
        ("corta", 225, "Mar"),
        ("larga", 240, "Una serie de título largo"),
    ] {
        let dir = s.deep(name, length)?;
        let from = dir.join("1x01.mkv");
        fs::write(&from, name)?;
        let req = request(&dir, title)?;
        let mut db = Store::for_command(&s.0.join("db"))?;
        let result = db.apply(&req)?;
        let to = dir.join(format!("{title} S01E01.mkv"));
        assert_eq!(fs::read_to_string(&to)?, name);
        assert!(!from.exists());
        assert_eq!(db.undo(&result.batch.batch_id)?, 1);
        assert_eq!(fs::read_to_string(&from)?, name);
        assert_eq!(fs::read_dir(&dir)?.count(), 1);
    }
    Ok(())
}

#[test]
fn quarantine_and_transfer() -> Result<()> {
    let s = Sample::new()?;
    let data = s.0.join("datos");
    let dir = s.deep("origen", 245)?;
    let note = dir.join("Mar 1x01 anotaciones.nfo");
    let video = dir.join("Mar 1x01 capítulo inicial.mkv");
    fs::write(&note, "ficha")?;
    fs::write(&video, "video")?;
    let row = cleanup::search(&dir, vec![".nfo".into()], &|| true, &|_, _, _| {})?
        .rows
        .remove(0);
    let errors = inventory::clean(&data, vec![(row.path, row.stamp)], "stage")?;
    assert!(errors.is_empty(), "{errors:?}");
    assert!(!note.exists());
    let id = inventory::bins(&data)?.remove(0).id;
    let errors = inventory::clean(&data, vec![(id, String::new())], "restore")?;
    assert!(errors.is_empty(), "{errors:?}");
    assert_eq!(fs::read_to_string(&note)?, "ficha");

    let to = s.deep("destino", 245)?.join(video.file_name().unwrap());
    let item = Item {
        from: video.clone(),
        to: to.clone(),
        stamp: signature(&video)?,
    };
    transfer::run(&data, vec![item], String::new(), "start".into(), &|| true)?;
    assert_eq!(fs::read_to_string(&to)?, "video");
    let job = transfer::jobs(&data)?.remove(0);
    transfer::run(&data, vec![], job.id, "undo".into(), &|| true)?;
    assert_eq!(fs::read_to_string(&video)?, "video");
    assert!(!to.exists());
    Ok(())
}
