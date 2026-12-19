use gestormedia_core::inventory::*;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
use tauri::AppHandle;
static PAUSED: AtomicU64 = AtomicU64::new(0);
#[tauri::command]
pub fn pause_inventory(paused: bool) {
    PAUSED.store(
        if paused {
            TASK.load(Ordering::SeqCst)
        } else {
            0
        },
        Ordering::SeqCst,
    );
}
static TASK: AtomicU64 = AtomicU64::new(0);

#[tauri::command]
pub async fn list_drives() -> Result<Vec<Drive>, String> {
    tauri::async_runtime::spawn_blocking(drives)
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn cancel_inventory() {
    TASK.fetch_add(1, Ordering::SeqCst);
}
async fn worker<T: Send + 'static>(
    app: AppHandle,
    run: impl FnOnce(PathBuf) -> Result<T, Box<dyn std::error::Error + Send + Sync>> + Send + 'static,
) -> Result<T, String> {
    let dir = crate::data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || run(dir).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn inventory_scan(
    app: AppHandle,
    root: String,
    extensions: Vec<String>,
    catalog: bool,
) -> Result<Snapshot, String> {
    let task = TASK.fetch_add(1, Ordering::SeqCst) + 1;
    use tauri::Emitter;
    let emitter = app.clone();
    worker(app, move |d| {
        let last = std::cell::Cell::new(std::time::Instant::now());
        let mut snap = monitored(
            &d,
            root,
            extensions,
            catalog,
            &|| {
                while PAUSED.load(Ordering::SeqCst) == task && TASK.load(Ordering::SeqCst) == task {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                TASK.load(Ordering::SeqCst) == task
            },
            &|p, n, total| {
                if last.get().elapsed().as_millis() > 200 {
                    last.set(std::time::Instant::now());
                    let msg = if p.is_dir() {
                        format!("{n} entradas revisadas · {total} coincidencias")
                    } else {
                        format!("Verificando {n} de {total}")
                    };
                    let _ = emitter.emit("inventory-progress", format!("{msg} · {}", p.display()));
                }
            },
        )?;
        if catalog {
            if let Err(e) = gestormedia_core::shelf::archive(&library(&d), &snap) {
                snap.warnings.push(format!(
                    "No se guardaron todos los originales NFO. No limpies antes de revisar. {e}"
                ))
            }
        }
        Ok(snap)
    })
    .await
}
#[tauri::command]
pub async fn inventory_load(app: AppHandle) -> Result<Vec<Snapshot>, String> {
    worker(app, |d| load(&d)).await
}
#[tauri::command]
pub async fn library_data(
    app: AppHandle,
    id: Option<String>,
    data: Option<String>,
) -> Result<Vec<(String, String)>, String> {
    worker(app, move |d| metadata(&d, id, data)).await
}
#[tauri::command]
pub async fn cleanup(
    app: AppHandle,
    items: Vec<(String, String)>,
    action: String,
) -> Result<Vec<String>, String> {
    worker(app, move |d| {
        clean_with(&d, items, &action, &crate::recycle::recycle)
    })
    .await
}
#[tauri::command]
pub async fn cleanup_list(app: AppHandle) -> Result<Vec<Bin>, String> {
    worker(app, |d| bins(&d)).await
}
#[tauri::command]
pub async fn play_media(
    app: AppHandle,
    path: String,
    stamp: String,
    folder: bool,
) -> Result<(), String> {
    let p = std::path::Path::new(&path);
    if !p.is_absolute()
        || !gestormedia_core::scanner::default_video_extensions().contains(
            &p.extension()
                .and_then(|v| v.to_str())
                .unwrap_or("")
                .to_lowercase(),
        )
        || gestormedia_core::history::signature(p).ok() != Some(stamp)
    {
        return Err(
            "Ubicación no disponible o archivo modificado. Actualiza el inventario.".into(),
        );
    }
    let program = if folder {
        let base =
            PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Carpeta local no disponible")?)
                .join("rustyfiles");
        [
            base.join("current/rustyfiles.exe"),
            base.join("rustyfiles.exe"),
        ]
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| {
            format!(
                "RustyFiles no está instalado. Ubicación · {}",
                p.parent().unwrap().display()
            )
        })?
    } else {
        use tauri_plugin_dialog::DialogExt;
        static PLAYER: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
        if let Some(exe) = PLAYER.get() {
            exe.clone()
        } else {
            let selected = tauri::async_runtime::spawn_blocking(move || {
                app.dialog()
                    .file()
                    .set_title("Elige tu reproductor de vídeo para esta sesión")
                    .add_filter("Reproductor", &["exe"])
                    .blocking_pick_file()
            })
            .await
            .map_err(|e| e.to_string())?
            .ok_or("No se eligió reproductor")?
            .into_path()
            .map_err(|e| e.to_string())?;
            if !selected.is_file()
                || selected
                    .extension()
                    .is_none_or(|e| !e.eq_ignore_ascii_case("exe"))
            {
                return Err("Selecciona el ejecutable del reproductor".into());
            }
            PLAYER.get_or_init(|| selected).clone()
        }
    };
    std::process::Command::new(program)
        .arg(if folder {
            p.parent().ok_or("Ruta inválida")?
        } else {
            p
        })
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub async fn imdb_ratings(path: String, ids: Vec<String>) -> Result<serde_json::Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        gestormedia_core::inventory::ratings(&path, ids).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn save_metadata(app: AppHandle, updates: Vec<(String, String)>) -> Result<(), String> {
    worker(app, move |d| save(&d, updates)).await
}
use gestormedia_core::transfer::{self, Item, Job};
#[tauri::command]
pub async fn inventory_page(
    app: AppHandle,
    source: Option<String>,
    offset: usize,
) -> Result<Vec<Snapshot>, String> {
    worker(app, move |d| {
        pages(
            &d,
            source.as_deref(),
            offset,
            if source.is_none() { 0 } else { 2500 },
        )
    })
    .await
}
#[tauri::command]
pub async fn cleanup_events(app: AppHandle) -> Result<Vec<(String, String, String, u64)>, String> {
    worker(app, |d| events(&d)).await
}
#[tauri::command]
pub async fn transfer_list(app: AppHandle) -> Result<Vec<Job>, String> {
    worker(app, |d| transfer::jobs(&d)).await
}
#[tauri::command]
pub async fn transfer_check(app: AppHandle, items: Vec<Item>) -> Result<Job, String> {
    worker(app, move |_| transfer::preview(items)).await
}
static MOVE: AtomicU64 = AtomicU64::new(0);
#[tauri::command]
pub fn stop_transfer() {
    MOVE.fetch_add(1, Ordering::SeqCst);
}
#[tauri::command]
pub async fn transfer_run(
    app: AppHandle,
    items: Vec<Item>,
    id: String,
    action: String,
) -> Result<(), String> {
    let task = MOVE.load(Ordering::SeqCst);
    worker(app, move |d| {
        transfer::run(&d, items, id, action, &|| {
            MOVE.load(Ordering::SeqCst) == task
        })
    })
    .await
}
#[tauri::command]
pub async fn forget_source(app: AppHandle, id: String) -> Result<(), String> {
    worker(app, move |d| forget(&d, &id)).await
}
#[tauri::command]
pub async fn nfo_status(app: AppHandle) -> Result<Vec<(String, String)>, String> {
    worker(app, |d| indexed_nfo(&d)).await
}
use gestormedia_core::shelf::{self, Plan, Request};
fn library(data: &std::path::Path) -> PathBuf {
    if std::env::args_os().any(|v| v == "--isolated") {
        data.join("Biblioteca")
    } else {
        data.parent().unwrap().join("Biblioteca")
    }
}
#[tauri::command]
pub async fn shelf_plan(app: AppHandle, request: Request) -> Result<Plan, String> {
    worker(app, move |d| shelf::plan(&library(&d), &request)).await
}
#[tauri::command]
pub async fn shelf_save(
    app: AppHandle,
    request: Request,
    fingerprint: String,
    image: Option<String>,
) -> Result<Plan, String> {
    worker(app, move |d| {
        shelf::apply(&d, &library(&d), &request, &fingerprint, image)
    })
    .await
}
#[tauri::command]
pub async fn shelf_sync(app: AppHandle, requests: Vec<Request>) -> Result<Vec<String>, String> {
    worker(app, move |d| {
        let mut errors = vec![];
        for r in requests {
            if !r.series {
                return Err("Solo se admiten series".into());
            }
            let lib = library(&d);
            if let Err(e) =
                shelf::plan(&lib, &r).and_then(|p| shelf::apply(&d, &lib, &r, &p.fingerprint, None))
            {
                errors.push(format!("{} · {e}", r.title))
            }
        }
        Ok(errors)
    })
    .await
}
#[tauri::command]
pub async fn local_poster(
    app: AppHandle,
    id: String,
    video: Option<String>,
    stamp: String,
    single: bool,
) -> Result<Option<String>, String> {
    worker(app, move |d| {
        shelf::local_poster(
            &library(&d),
            &id,
            video.as_deref().map(std::path::Path::new),
            &stamp,
            single,
        )
    })
    .await
}
#[tauri::command]
pub async fn cleanup_search(
    app: AppHandle,
    root: String,
    patterns: Vec<String>,
) -> Result<gestormedia_core::cleanup::Report, String> {
    let task = TASK.fetch_add(1, Ordering::SeqCst) + 1;
    use tauri::Emitter;
    let emitter = app.clone();
    worker(app, move |_| {
        let last = std::cell::Cell::new(std::time::Instant::now());
        gestormedia_core::cleanup::search(
            std::path::Path::new(&root),
            patterns,
            &|| {
                while PAUSED.load(Ordering::SeqCst) == task && TASK.load(Ordering::SeqCst) == task {
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
                TASK.load(Ordering::SeqCst) == task
            },
            &|p, n, total| {
                if last.get().elapsed().as_millis() > 200 {
                    last.set(std::time::Instant::now());
                    let msg = if p.is_dir() {
                        format!("{n} entradas revisadas · {total} coincidencias")
                    } else {
                        format!("Verificando {n} de {total}")
                    };
                    let _ = emitter.emit("inventory-progress", format!("{msg} · {}", p.display()));
                }
            },
        )
    })
    .await
}
#[tauri::command]
pub async fn renamed_entries(
    app: AppHandle,
    changes: Vec<shelf::RouteChange>,
) -> Result<Vec<Entry>, String> {
    worker(app, move |data| shelf::renamed_entries(&data, changes)).await
}
#[tauri::command]
pub async fn patch_routes(
    app: AppHandle,
    groups: Vec<(String, Vec<shelf::RouteChange>)>,
) -> Result<Vec<String>, String> {
    worker(app, move |data| {
        shelf::patch_routes(&data, &library(&data), groups)
    })
    .await
}
