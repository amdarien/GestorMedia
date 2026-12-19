mod catalog;
mod credentials;
mod recycle;
mod updates;
use gestormedia_core::history::Store;
use gestormedia_core::modules::{registered_modules, AppModuleInfo};
use gestormedia_core::renamer::{
    build_preview, ApplyRenameResult, RenameBatchRecord, RenamePreviewRequest, RenamePreviewResult,
};
use gestormedia_core::scanner::{
    default_video_extensions, scan_directory, ScanOptions, ScanResult,
};
use gestormedia_core::template::{template_presets, TemplatePreset};
use tauri::{AppHandle, Manager};

fn data_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    if std::env::args_os().any(|v| v == "--isolated") {
        static DIR: std::sync::OnceLock<Result<std::path::PathBuf, String>> =
            std::sync::OnceLock::new();
        return DIR
            .get_or_init(|| {
                let dir =
                    std::env::temp_dir().join(format!("GestorMedia-test-{}", std::process::id()));
                std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
                Ok(dir)
            })
            .clone();
    }
    static DATA: std::sync::OnceLock<Result<std::path::PathBuf, String>> =
        std::sync::OnceLock::new();
    DATA.get_or_init(||{
        let exe=std::env::current_exe().map_err(|e|e.to_string())?;
        let old=app.path().app_data_dir().map_err(|e|e.to_string())?;
        gestormedia_core::shelf::initialize(exe.parent().ok_or("Sin carpeta de instalación")?,&old)
            .map_err(|e|format!("No se pudo preparar Datos y Biblioteca junto al programa. Usa una instalación por usuario con permiso de escritura. {e}"))
    }).clone()
}

async fn with_store<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&mut Store) -> std::io::Result<T> + Send + 'static,
) -> Result<T, String> {
    let dir = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || {
        let mut store = Store::for_command(&dir)?;
        f(&mut store)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_modules() -> Vec<AppModuleInfo> {
    registered_modules()
}

#[tauri::command]
fn get_template_presets() -> Vec<TemplatePreset> {
    template_presets()
}

#[tauri::command]
fn get_default_extensions() -> Vec<String> {
    default_video_extensions()
}

#[tauri::command]
async fn scan_media_folder(options: ScanOptions) -> Result<ScanResult, String> {
    tauri::async_runtime::spawn_blocking(move || {
        scan_directory(&options).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn preview_rename(request: RenamePreviewRequest) -> Result<RenamePreviewResult, String> {
    tauri::async_runtime::spawn_blocking(move || build_preview(&request))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn apply_rename(
    request: RenamePreviewRequest,
    app: AppHandle,
) -> Result<ApplyRenameResult, String> {
    with_store(app, move |store| store.apply(&request)).await
}

#[tauri::command]
async fn get_undo_history(
    app: AppHandle,
    offset: usize,
    limit: usize,
) -> Result<(usize, Vec<RenameBatchRecord>), String> {
    with_store(app, move |store| store.page(offset, limit)).await
}

#[tauri::command]
async fn undo_last_rename(app: AppHandle, batch_id: String) -> Result<usize, String> {
    with_store(app, move |store| store.undo(&batch_id)).await
}

use std::sync::atomic::{AtomicU64, Ordering};
static ANALYSIS: AtomicU64 = AtomicU64::new(0);
#[tauri::command]
fn cancel_duplicates() {
    ANALYSIS.fetch_add(1, Ordering::SeqCst);
}
#[tauri::command]
async fn find_duplicates(
    directories: Vec<String>,
    recursive: bool,
) -> Result<gestormedia_core::duplicates::Report, String> {
    let id = ANALYSIS.fetch_add(1, Ordering::SeqCst) + 1;
    tauri::async_runtime::spawn_blocking(move || {
        gestormedia_core::duplicates::compare_many(directories, recursive, || {
            ANALYSIS.load(Ordering::SeqCst) == id
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn inspect_video(path: String, stamp: Option<String>) -> Result<serde_json::Value, String> {
    if let Some(stamp) = stamp {
        if gestormedia_core::history::signature(std::path::Path::new(&path)).ok() != Some(stamp) {
            return Err("Archivo modificado".into());
        }
    }
    #[cfg(windows)]
    return tauri::async_runtime::spawn_blocking(move||->windows::core::Result<serde_json::Value>{
        use windows::{Storage::StorageFile,Win32::System::WinRT::{RoInitialize,RoUninitialize,RO_INIT_MULTITHREADED}};
        struct Apartment;
        impl Drop for Apartment{fn drop(&mut self){unsafe{RoUninitialize()}}}
        // Balance WinRT initialization on this worker after releasing the file.
        unsafe{RoInitialize(RO_INIT_MULTITHREADED)?;}
        let _apartment=Apartment;
        let file=StorageFile::GetFileFromPathAsync(&path.into())?.join()?;
        let props=file.Properties()?.GetVideoPropertiesAsync()?.join()?;
        let clip=windows::Media::Editing::MediaClip::CreateFromFileAsync(&file).and_then(|op|op.join()).ok();
        let video=clip.as_ref().and_then(|c|c.GetVideoEncodingProperties().ok());
        let codec=video.as_ref().and_then(|v|v.Subtype().ok()).map(|s|s.to_string());
        let fps=video.and_then(|v|v.FrameRate().ok()).and_then(|r|{
            let d=r.Denominator().ok()?;
            if d==0 {None}else{Some(r.Numerator().ok()? as f64/d as f64)}
        });
        let mut audio=Vec::new();
        if let Some(tracks)=clip.and_then(|c|c.EmbeddedAudioTracks().ok()){
            for i in 0..tracks.Size().unwrap_or(0){
                if let Ok(a)=tracks.GetAt(i).and_then(|t|t.GetAudioEncodingProperties()){
                    audio.push(format!("{} · {} canales · {} Hz",a.Subtype().unwrap_or_default(),a.ChannelCount().unwrap_or(0),a.SampleRate().unwrap_or(0)));
                }
            }
        }
        Ok(serde_json::json!({"codec":codec,"fps":fps,"audio":audio,"width":props.Width()?,"height":props.Height()?,"seconds":props.Duration()?.Duration/10_000_000,"bps":props.Bitrate()?}))
    }).await.map_err(|e|e.to_string())?.map_err(|e|e.to_string());
    #[cfg(not(windows))]
    Err("Inspector disponible en Windows".into())
}

#[tauri::command]
fn export_profiles(app: AppHandle, data: String) -> Result<String, String> {
    use std::io::Write;
    let folder = app.path().download_dir().map_err(|e| e.to_string())?;
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let path = folder.join(format!("GestorMedia-perfiles-{time}.json"));
    let mut file = std::fs::File::create_new(&path).map_err(|e| e.to_string())?;
    file.write_all(data.as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())?;
    Ok(path.display().to_string())
}

#[tauri::command]
async fn quarantine_copy(app: AppHandle, path: String, keep: String) -> Result<String, String> {
    with_store(app, move |store| store.quarantine(&path, &keep)).await
}

#[tauri::command]
fn isolated_report(app: AppHandle, result: String) -> Result<(), String> {
    if !std::env::args_os().any(|v| v == "--isolated") {
        return Err("Modo de pruebas desactivado".into());
    }
    let dir = data_dir(&app)?;
    std::fs::write(dir.join("report.tmp"), result)
        .and_then(|_| std::fs::rename(dir.join("report.tmp"), dir.join("report.txt")))
        .map_err(|e| e.to_string())
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let exe = std::env::current_exe().expect("Ruta del programa");
    gestormedia_core::shelf::protect(exe.parent().expect("Carpeta del programa"))
        .expect("Protección de instalación");
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .on_page_load(|webview, payload| {
            if !std::env::args_os().any(|v| v == "--isolated")
                || payload.event() != tauri::webview::PageLoadEvent::Finished
            {
                return;
            }
            let Ok(dir) = data_dir(webview.app_handle()) else {
                return;
            };
            let demo = dir.join("Demo");
            if std::fs::create_dir(&demo).is_err() {
                return;
            }
            for name in [
                "Costa Norte S01E01.mp4",
                "Costa Norte S01E03.mp4",
                "Costa Norte S01E01.es.srt",
                "tvshow.nfo.bak",
            ] {
                if std::fs::write(demo.join(name), b"test").is_err() {
                    return;
                }
            }
            if std::fs::write(
                demo.join("tvshow.NFO"),
                b"<tvshow><title>Costa Norte</title><genre>Drama</genre></tvshow>",
            )
            .is_err()
            {
                return;
            }
            let season = demo.join("Puerto Sur T1");
            if std::fs::create_dir(&season).is_err() {
                return;
            }
            for n in 1..=6 {
                if std::fs::write(season.join(format!("1x{n} - Historia {n}.mp4")), b"episode")
                    .is_err()
                {
                    return;
                }
            }
            let script = include_str!("../../tests/probe.js")
                .replace("__ROOT__", &serde_json::json!(demo).to_string())
                .replace(
                    "__INSTALL__",
                    &serde_json::json!(std::env::current_exe().unwrap().parent().unwrap())
                        .to_string(),
                );
            let _ = webview.eval(script);
        })
        .invoke_handler(tauri::generate_handler![
            updates::update_check,
            updates::update_download,
            updates::update_cancel,
            updates::update_install,
            isolated_report,
            catalog::shelf_sync,
            catalog::renamed_entries,
            catalog::patch_routes,
            catalog::local_poster,
            catalog::shelf_plan,
            catalog::shelf_save,
            credentials::tmdb_token,
            catalog::list_drives,
            catalog::inventory_page,
            catalog::forget_source,
            catalog::nfo_status,
            catalog::cleanup_events,
            catalog::transfer_list,
            catalog::transfer_check,
            catalog::transfer_run,
            catalog::stop_transfer,
            catalog::inventory_scan,
            catalog::cleanup_search,
            catalog::inventory_load,
            catalog::cancel_inventory,
            catalog::pause_inventory,
            catalog::library_data,
            catalog::save_metadata,
            catalog::cleanup,
            catalog::cleanup_list,
            catalog::play_media,
            catalog::imdb_ratings,
            quarantine_copy,
            export_profiles,
            inspect_video,
            find_duplicates,
            cancel_duplicates,
            get_modules,
            get_template_presets,
            get_default_extensions,
            scan_media_folder,
            preview_rename,
            apply_rename,
            get_undo_history,
            undo_last_rename,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
#[test]
#[cfg(windows)]
#[ignore = "Requires GESTORMEDIA_SAMPLE pointing to a real video"]
fn real_video_inspector() {
    let path = std::env::var("GESTORMEDIA_SAMPLE").unwrap();
    let result = tauri::async_runtime::block_on(inspect_video(path, None)).unwrap();
    println!("{result}");
    assert!(result["width"].as_u64().unwrap() > 0 && result["height"].as_u64().unwrap() > 0);
}
