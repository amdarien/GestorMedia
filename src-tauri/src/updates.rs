use fluxair_update::{Installer, Release};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex,
};
static RELEASE: Mutex<Option<Release>> = Mutex::new(None);
static READY: Mutex<Option<Installer>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);
static BUSY: Mutex<()> = Mutex::new(());

#[tauri::command]
pub async fn update_check() -> Result<Option<String>, String> {
    if std::env::args_os().any(|a| a == "--isolated" || a == "--headless") {
        return Ok(None);
    }
    tauri::async_runtime::spawn_blocking(|| {
        let _lock = BUSY.try_lock().map_err(|_| "Actualización en curso")?;
        let release = fluxair_update::available(env!("CARGO_PKG_VERSION"))
            .map_err(|_| "No se pudo verificar el catálogo. Comprueba la conexión.")?;
        let version = release.as_ref().map(|v| v.version.clone());
        *RELEASE.lock().map_err(|_| "Catálogo ocupado")? = release;
        Ok(version)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub async fn update_download(
    progress: tauri::ipc::Channel<(u64, Option<u64>)>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _lock = BUSY.try_lock().map_err(|_| "Actualización en curso")?;
        CANCEL.store(false, Ordering::SeqCst);
        let release = RELEASE
            .lock()
            .map_err(|_| "Catálogo ocupado")?
            .clone()
            .ok_or("Comprueba la versión primero")?;
        let result = release.download(|n, total| {
            !CANCEL.load(Ordering::SeqCst) && progress.send((n, total)).is_ok()
        });
        if CANCEL.load(Ordering::SeqCst) {
            if let Ok(file) = result {
                file.discard()
            }
            return Err("Descarga cancelada".into());
        }
        let file =
            result.map_err(|_| "La descarga o su verificación falló. Vuelve a intentarlo.")?;
        if let Some(old) = READY
            .lock()
            .map_err(|_| "Instalador ocupado")?
            .replace(file)
        {
            old.discard()
        }
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
pub fn update_cancel() {
    CANCEL.store(true, Ordering::SeqCst)
}
#[tauri::command]
pub async fn update_install() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut ready = READY.lock().map_err(|_| "Instalador ocupado")?;
        ready
            .as_ref()
            .ok_or("Descarga el instalador primero")?
            .launch()
            .map_err(|_| "No se pudo verificar o iniciar el instalador.")?;
        ready.take();
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
