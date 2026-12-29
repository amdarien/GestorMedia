use crate::{
    history::signature,
    inventory::{changes_lock, db, safe},
    renamer::move_new,
};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use uuid::Uuid;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Item {
    pub from: PathBuf,
    pub to: PathBuf,
    pub stamp: String,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Job {
    pub id: String,
    pub items: Vec<Item>,
    pub done: usize,
    pub reverse: bool,
    pub ready: Option<String>,
    pub cross: bool,
    pub bytes: u64,
    pub state: String,
    pub volumes: Vec<(String, String)>,
}
fn root(p: &Path) -> Result<&Path> {
    p.ancestors().last().ok_or("Ruta inválida".into())
}
fn validate(p: &Path) -> Result<()> {
    if !p.is_absolute()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err("Ruta inválida".into());
    }
    let ext = p
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_lowercase();
    if !crate::scanner::default_video_extensions().contains(&ext)
        && ![
            "nfo", "srt", "sub", "vtt", "ssa", "ass", "idx", "jpg", "png", "jpeg", "webp",
        ]
        .contains(&ext.as_str())
    {
        return Err("Tipo de archivo no admitido".into());
    }
    for c in p.components() {
        if let std::path::Component::Normal(n) = c {
            let n = n.to_str().ok_or("Nombre incompatible")?;
            if n.starts_with('.')
                || n.ends_with([' ', '.'])
                || n.contains([':', '<', '>', '|', '?', '*', '"', '\0'])
                || crate::inventory::protected(Path::new(n))
            {
                return Err("Ruta protegida o nombre no válido".into());
            }
        }
    }
    let existing = p.ancestors().find(|d| d.exists()).ok_or("Unidad ausente")?;
    safe(existing)
}
fn verify(p: &Path, stamp: &str) -> Result<()> {
    safe(p)?;
    if signature(p)? != stamp {
        return Err(format!("Archivo modificado · {}", p.display()).into());
    }
    Ok(())
}
pub fn preview(items: Vec<Item>) -> Result<Job> {
    if items.is_empty() {
        return Err("Selecciona al menos un archivo".into());
    }
    let mut seen = HashSet::new();
    let mut bytes = 0;
    let mut required = 0;
    let mut destination = None;
    for i in &items {
        validate(&i.from)?;
        validate(&i.to)?;
        verify(&i.from, &i.stamp)?;
        let drive = root(&i.to)?;
        if destination.is_some_and(|d| d != drive) {
            return Err("Selecciona una única unidad de destino".into());
        }
        destination = Some(drive);
        if i.to.try_exists()?
            || !seen.insert(i.to.to_string_lossy().to_lowercase())
            || !seen.insert(i.from.to_string_lossy().to_lowercase())
        {
            return Err(format!("Conflicto · {}", i.to.display()).into());
        }
        let len = i.from.metadata()?.len();
        bytes += len;
        if root(&i.from)? != drive {
            #[cfg(windows)]
            check_streams(&i.from)?;
            required += len;
        }
    }
    if required > 0 {
        let disk = crate::inventory::drives()
            .into_iter()
            .find(|d| Some(Path::new(&d.root)) == destination && !d.network)
            .ok_or("No se pudo comprobar la capacidad del destino local")?;
        if disk.free < required {
            return Err("Espacio insuficiente".into());
        }
    }
    let units = crate::inventory::drives();
    let mut volumes = HashSet::new();
    #[cfg(windows)]
    for item in &items {
        for path in [&item.from, &item.to] {
            let unit = units
                .iter()
                .find(|d| path.starts_with(&d.root) && !d.network && d.root != d.id)
                .ok_or("Se requiere una unidad local identificable")?;
            volumes.insert((unit.root.clone(), unit.id.clone()));
        }
    }
    Ok(Job {
        volumes: volumes.into_iter().collect(),
        id: Uuid::new_v4().to_string(),
        items,
        done: 0,
        reverse: false,
        ready: None,
        cross: required > 0,
        bytes,
        state: "Pendiente".into(),
    })
}
fn record(c: &Connection, j: &Job) -> Result<()> {
    c.execute(
        "INSERT OR REPLACE INTO transfers VALUES(?,?)",
        params![j.id, serde_json::to_string(j)?],
    )?;
    Ok(())
}
pub fn jobs(dir: &Path) -> Result<Vec<Job>> {
    let c = db(dir)?;
    let mut q=c.prepare("SELECT payload FROM transfers WHERE json_extract(payload,'$.state')!='Deshecho' ORDER BY rowid DESC")?;
    let mut rows = q.query([])?;
    let mut list = vec![];
    while let Some(row) = rows.next()? {
        list.push(serde_json::from_str(&row.get::<_, String>(0)?)?)
    }
    Ok(list)
}
fn compare(a: &Path, b: &Path, active: &dyn Fn() -> bool) -> Result<()> {
    let mut a = fs::File::open(a)?;
    let mut b = fs::File::open(b)?;
    if a.metadata()?.len() != b.metadata()?.len() {
        return Err("Longitudes distintas".into());
    }
    let mut x = vec![0; 1024 * 1024];
    let mut y = x.clone();
    loop {
        if !active() {
            return Err("Pausado".into());
        }
        let n = a.read(&mut x)?;
        if n == 0 {
            break;
        }
        b.read_exact(&mut y[..n])?;
        if x[..n] != y[..n] {
            return Err("La copia no coincide con el original".into());
        }
    }
    Ok(())
}
#[cfg(windows)]
fn check_streams(path: &Path) -> Result<()> {
    use std::os::windows::fs::MetadataExt;
    use windows_sys::Win32::{
        Foundation::{ERROR_HANDLE_EOF, ERROR_INVALID_PARAMETER, INVALID_HANDLE_VALUE},
        Storage::FileSystem::*,
    };
    if path.metadata()?.file_attributes() & FILE_ATTRIBUTE_ENCRYPTED != 0 {
        return Err("Archivo cifrado. Se omite el traslado entre discos.".into());
    }
    let wide = crate::renamer::wide(path)?;
    let mut data = WIN32_FIND_STREAM_DATA::default();
    let ptr = std::ptr::addr_of_mut!(data).cast();
    // Only transfer a single unnamed stream. Filesystems without streams reject this query.
    unsafe {
        let handle = FindFirstStreamW(wide.as_ptr(), FindStreamInfoStandard, ptr, 0);
        if handle == INVALID_HANDLE_VALUE {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(ERROR_INVALID_PARAMETER as i32)
                || err.raw_os_error() == Some(ERROR_HANDLE_EOF as i32)
            {
                return Ok(());
            }
            return Err(err.into());
        }
        let more = FindNextStreamW(handle, ptr);
        let err = std::io::Error::last_os_error();
        FindClose(handle);
        if more != 0 {
            return Err(format!(
                "Archivo con datos adicionales. Se conserva el original · {}",
                path.display()
            )
            .into());
        }
        if err.raw_os_error() != Some(ERROR_HANDLE_EOF as i32) {
            return Err(err.into());
        }
    }
    Ok(())
}
fn copy_temp(a: &Path, temp: &Path, active: &dyn Fn() -> bool) -> Result<()> {
    let mut src = fs::File::open(a)?;
    let mut out = fs::File::create_new(temp)?;
    let result = (|| -> Result<()> {
        let mut buf = vec![0; 1024 * 1024];
        loop {
            if !active() {
                return Err("Pausado".into());
            }
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])?
        }
        out.set_modified(src.metadata()?.modified()?)?;
        out.sync_all()?;
        drop(out);
        compare(a, temp, active)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
fn perform(
    c: &Connection,
    j: &mut Job,
    active: &dyn Fn() -> bool,
    force_copy: bool,
    completed: &mut dyn FnMut(&Path, &Path),
) -> Result<()> {
    while j.done < j.items.len() {
        if !active() {
            return Err("Pausado".into());
        }
        let units = crate::inventory::drives();
        if j.volumes
            .iter()
            .any(|(r, id)| !units.iter().any(|u| u.root == *r && u.id == *id))
        {
            return Err("Vuelve a conectar los discos originales con sus letras anteriores".into());
        }
        let i = j.items[j.done].clone();
        let (a, b) = if j.reverse {
            (&i.to, &i.from)
        } else {
            (&i.from, &i.to)
        };
        validate(a)?;
        validate(b)?;
        let parent = b.parent().ok_or("Sin carpeta")?;
        let cross = force_copy || root(a)? != root(b)?;
        let temp = parent.join(format!(".gm-{}-{}.part", j.id, j.done));
        if !b.try_exists()? {
            verify(a, &i.stamp)?;
            fs::create_dir_all(parent)?;
            safe(parent)?;
            if cross {
                if let Some(stamp) = &j.ready {
                    if signature(&temp)? != *stamp {
                        return Err("Temporal modificado".into());
                    }
                    compare(a, &temp, active)?;
                } else {
                    // An unfinished temporary is never trusted after interruption.
                    if temp.try_exists()? {
                        move_new(
                            &temp,
                            &parent.join(format!(".gm-incomplete-{}.part", Uuid::new_v4())),
                        )?;
                    }
                    copy_temp(a, &temp, active)?;
                    j.ready = Some(signature(&temp)?);
                    record(c, j)?;
                }
                verify(a, &i.stamp)?;
                move_new(&temp, b)?;
            } else {
                move_new(a, b)?;
            }
        }
        let expected = j.ready.clone().unwrap_or_else(|| i.stamp.clone());
        verify(b, &expected)?;
        if cross && a.try_exists()? {
            verify(a, &i.stamp)?;
            compare(a, b, active)?;
            verify(b, &expected)?;
            verify(a, &i.stamp)?;
            #[cfg(windows)]
            check_streams(a)?;
            fs::remove_file(a)?;
        } else if a.try_exists()? {
            return Err("El origen sigue ocupado".into());
        }
        let tx = c.unchecked_transaction()?;
        crate::inventory::relocated(&tx, a, b, &i.stamp, &expected)?;
        j.items[j.done].stamp = expected;
        j.ready = None;
        j.done += 1;
        record(&tx, j)?;
        tx.commit()?;
        completed(a, b);
    }
    j.state = if j.reverse { "Deshecho" } else { "Completado" }.into();
    record(c, j)
}
pub fn run(
    dir: &Path,
    items: Vec<Item>,
    id: String,
    action: String,
    active: &dyn Fn() -> bool,
) -> Result<()> {
    run_tracked(dir, items, id, action, active, &mut |_, _| {})
}
/// Calls `completed` with the origin and destination of each file once its move is recorded,
/// so the caller knows what changed even if the job stops halfway.
pub fn run_tracked(
    dir: &Path,
    items: Vec<Item>,
    id: String,
    action: String,
    active: &dyn Fn() -> bool,
    completed: &mut dyn FnMut(&Path, &Path),
) -> Result<()> {
    let _lock = changes_lock(dir)?;
    let c = db(dir)?;
    let mut job = if action == "start" {
        preview(items)?
    } else {
        let mut j: Job = serde_json::from_str(&c.query_row(
            "SELECT payload FROM transfers WHERE id=?",
            [id],
            |r| r.get::<_, String>(0),
        )?)?;
        match action.as_str() {
            "undo" if j.state == "Completado" => {
                for i in &j.items {
                    verify(&i.to, &i.stamp)?;
                    if i.from.try_exists()? {
                        return Err("Ruta de origen ocupada".into());
                    }
                }
                j.reverse = true;
                j.done = 0;
                j.state = "Pendiente".into();
                j.items.reverse()
            }
            "resume" if j.state == "Pendiente" => {}
            _ => return Err("Acción no disponible".into()),
        }
        j
    };
    record(&c, &job)?;
    perform(&c, &mut job, active, false, completed)
}

#[test]
fn transfer_cycle() -> Result<()> {
    let dir = std::env::current_dir()?.join(Uuid::new_v4().to_string());
    fs::create_dir_all(&dir)?;
    let from = dir.join("video.mp4");
    let to = dir.join("nuevo/video.mp4");
    fs::write(&from, vec![41; 3_000_000])?;
    let item = Item {
        from: from.clone(),
        to: to.clone(),
        stamp: signature(&from)?,
    };
    let c = db(&dir)?;
    let mut job = preview(vec![item.clone()])?;
    record(&c, &job)?;
    let n = std::cell::Cell::new(0);
    assert!(perform(
        &c,
        &mut job,
        &|| {
            n.set(n.get() + 1);
            n.get() < 3
        },
        true,
        &mut |_, _| {}
    )
    .is_err());
    assert!(from.exists() && !to.exists());
    let mut job = jobs(&dir)?.remove(0);
    perform(&c, &mut job, &|| true, true, &mut |_, _| {})?;
    assert!(!from.exists() && to.exists());
    fs::write(&from, "colisión")?;
    assert!(run(&dir, vec![], job.id.clone(), "undo".into(), &|| true).is_err());
    fs::remove_file(&from)?;
    run(&dir, vec![], job.id, "undo".into(), &|| true)?;
    assert_eq!(fs::read(&from)?, vec![41; 3_000_000]);
    let item = Item {
        stamp: signature(&from)?,
        ..item
    };
    run(&dir, vec![item], String::new(), "start".into(), &|| true)?;
    assert!(to.exists() && !from.exists());
    drop(c);
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
fn pause_reports_the_files_already_moved() -> Result<()> {
    let dir = std::env::current_dir()?.join(Uuid::new_v4().to_string());
    fs::create_dir_all(&dir)?;
    let mut items = vec![];
    for n in 1..=3 {
        let from = dir.join(format!("Mar 1x0{n}.mkv"));
        fs::write(&from, n.to_string())?;
        items.push(Item {
            stamp: signature(&from)?,
            to: dir.join("nuevo").join(from.file_name().unwrap()),
            from,
        });
    }
    let stop = std::cell::Cell::new(false);
    let mut moved = vec![];
    let result = run_tracked(
        &dir,
        items.clone(),
        String::new(),
        "start".into(),
        &|| !stop.get(),
        &mut |a, b| {
            moved.push((a.to_owned(), b.to_owned()));
            stop.set(moved.len() == 2);
        },
    );
    assert_eq!(result.unwrap_err().to_string(), "Pausado");
    let pairs =
        |r: &[Item]| -> Vec<_> { r.iter().map(|i| (i.from.clone(), i.to.clone())).collect() };
    assert_eq!(moved, pairs(&items[..2]));
    let job = jobs(&dir)?.remove(0);
    assert_eq!((job.done, job.state.as_str()), (2, "Pendiente"));
    moved.clear();
    run_tracked(
        &dir,
        vec![],
        job.id.clone(),
        "resume".into(),
        &|| true,
        &mut |a, b| moved.push((a.to_owned(), b.to_owned())),
    )?;
    assert_eq!(moved, pairs(&items[2..]));
    moved.clear();
    run_tracked(
        &dir,
        vec![],
        job.id,
        "undo".into(),
        &|| true,
        &mut |a, b| moved.push((b.to_owned(), a.to_owned())),
    )?;
    moved.reverse();
    assert_eq!(moved, pairs(&items));
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
#[cfg(windows)]
#[ignore]
fn two_volumes() -> Result<()> {
    let dir = std::env::current_dir()?.join(Uuid::new_v4().to_string());
    let dst = PathBuf::from(std::env::var("USERPROFILE")?).join(Uuid::new_v4().to_string());
    assert_ne!(root(&dir)?, root(&dst)?);
    fs::create_dir(&dir)?;
    fs::create_dir(&dst)?;
    let mut items = vec![];
    for n in ["demo S01E01.mp4", "demo S01E01.es.srt", "demo S02E02.mkv"] {
        let from = dir.join(n);
        fs::write(&from, vec![42; 2_000_000])?;
        items.push(Item {
            stamp: signature(&from)?,
            from,
            to: dst.join(n),
        });
    }
    crate::inventory::scan(
        &dir,
        dir.to_string_lossy().into(),
        vec!["mp4".into(), "mkv".into(), "srt".into()],
        true,
        &|| true,
    )?;
    let count = std::cell::Cell::new(0);
    assert!(
        run(&dir, items.clone(), String::new(), "start".into(), &|| {
            count.set(count.get() + 1);
            count.get() < 5
        })
        .is_err()
    );
    let id = jobs(&dir)?.remove(0).id;
    run(&dir, vec![], id.clone(), "resume".into(), &|| true)?;
    assert_eq!(
        crate::inventory::load(&dir)?
            .iter()
            .find(|s| Path::new(&s.root) == dst)
            .unwrap()
            .entries
            .len(),
        3
    );
    for i in &items {
        assert!(i.to.is_file() && !i.from.exists());
        assert_eq!(fs::read(&i.to)?, vec![42; 2_000_000]);
    }
    run(&dir, vec![], id, "undo".into(), &|| true)?;
    for i in items {
        assert!(!i.to.exists());
        assert_eq!(fs::read(i.from)?, vec![42; 2_000_000]);
    }
    fs::remove_dir(dst)?;
    fs::remove_dir_all(dir)?;
    Ok(())
}
