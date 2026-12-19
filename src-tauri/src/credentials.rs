use windows::{
    core::{w, PWSTR},
    Win32::Security::Credentials::*,
};
// This command only accesses the application's own TMDB token.
#[tauri::command]
pub fn tmdb_token(action: String, token: Option<String>) -> Result<String, String> {
    if std::env::args().any(|a| a == "--isolated") {
        return Err("Perfil de prueba".into());
    }
    let target = w!("GestorMedia/TMDB/v1");
    unsafe {
        match action.as_str() {
            "store" => {
                let mut bytes = token.ok_or("Token vacío")?.into_bytes();
                if bytes.is_empty() || bytes.len() > 2500 || !bytes.iter().all(u8::is_ascii_graphic)
                {
                    return Err("Formato de token inválido".into());
                }
                let record = CREDENTIALW {
                    Type: CRED_TYPE_GENERIC,
                    TargetName: PWSTR(target.as_ptr() as *mut _),
                    UserName: PWSTR(w!("GestorMedia").as_ptr() as *mut _),
                    Persist: CRED_PERSIST_LOCAL_MACHINE,
                    CredentialBlobSize: bytes.len() as u32,
                    CredentialBlob: bytes.as_mut_ptr(),
                    ..Default::default()
                };
                let result = CredWriteW(&record, 0);
                bytes.fill(0);
                result.map_err(|e| e.to_string())?;
                Ok(String::new())
            }
            "load" => {
                let mut ptr = std::ptr::null_mut();
                CredReadW(target, CRED_TYPE_GENERIC, None, &mut ptr)
                    .map_err(|_| "No hay token guardado o Windows no permite leerlo")?;
                let record = &*ptr;
                let result = if record.CredentialBlobSize > 0 && !record.CredentialBlob.is_null() {
                    String::from_utf8(
                        std::slice::from_raw_parts(
                            record.CredentialBlob,
                            record.CredentialBlobSize as usize,
                        )
                        .to_vec(),
                    )
                    .map_err(|e| e.to_string())
                } else {
                    Err("Token vacío".into())
                };
                CredFree(ptr.cast());
                result
            }
            "forget" => {
                CredDeleteW(target, CRED_TYPE_GENERIC, None).map_err(|e| e.to_string())?;
                Ok(String::new())
            }
            _ => Err("Acción desconocida".into()),
        }
    }
}
