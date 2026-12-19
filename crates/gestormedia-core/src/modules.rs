use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ModuleStatus {
    Active,
    Planned,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppModuleInfo {
    pub id: String,
    pub name: String,
    pub description: String,
    pub status: ModuleStatus,
    pub version: String,
}

/// Returns the catalog of GestorMedia modules so the UI can render active
/// and upcoming modules dynamically.
pub fn registered_modules() -> Vec<AppModuleInfo> {
    vec![
        AppModuleInfo {
            id: "renamer".to_string(),
            name: "Renombrador Masivo".to_string(),
            description: "Renombra lotes de novelas, series y videos usando plantillas con parámetros, autodetección híbrida y deshacer seguro.".to_string(),
            status: ModuleStatus::Active,
            version: "1.6.0".to_string(),
        },
        AppModuleInfo {
            id: "duplicates".to_string(),
            name: "Buscador de Duplicados".to_string(),
            description: "Detecta capítulos o archivos repetidos por comparación de contenido para liberar espacio sin borrar por error.".to_string(),
            status: ModuleStatus::Active,
            version: "1.6.0".to_string(),
        },
        AppModuleInfo {
            id: "organizer".to_string(),
            name: "Organizador de Carpetas".to_string(),
            description: "Clasifica automáticamente archivos en estructuras tipo Serie/Temporada XX según sus parámetros.".to_string(),
            status: ModuleStatus::Planned,
            version: "Próximamente".to_string(),
        },
        AppModuleInfo {
            id: "metadata".to_string(),
            name: "Inspector Multimedia".to_string(),
            description: "Consulta resolución, duración, códecs de audio/video y subtítulos integrados.".to_string(),
            status: ModuleStatus::Planned,
            version: "Próximamente".to_string(),
        },
    ]
}
