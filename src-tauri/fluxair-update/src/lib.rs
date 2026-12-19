use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::{error::Error, io::Write, time::Duration};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const SITE: &str = "https://fluxair.pages.dev";
fn prompt(title: &str, msg: &str, question: bool) -> bool {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    let flags = if question {
        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION
    } else {
        MB_OK | MB_ICONWARNING
    };
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            wide(msg).as_ptr(),
            wide(title).as_ptr(),
            flags,
        ) == IDYES
    }
}
fn get(path: &str, limit: u64) -> Result<Vec<u8>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(if limit < 1000000 {
            15
        } else {
            300
        })))
        .max_redirects(0)
        .build()
        .into();
    let mut response = agent.get(format!("{SITE}/{path}")).call()?;
    if response.status() != 200 {
        return Err("HTTP".into());
    }
    Ok(response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()?)
}
fn verify(id: &str, v: &str, file: &str, hash: &str, sig: &str) -> Result<()> {
    if !file.ends_with(".exe")
        || !file
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-_".contains(&c))
        || sig.len() != 128
        || !sig.is_ascii()
    {
        return Err("Formato".into());
    }
    let bytes = (0..128)
        .step_by(2)
        .map(|i| u8::from_str_radix(&sig[i..i + 2], 16))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    VerifyingKey::from_bytes(include_bytes!("public.bin"))?.verify_strict(
        format!("{id}|{v}|{file}|{hash}").as_bytes(),
        &Signature::from_slice(&bytes)?,
    )?;
    Ok(())
}
fn check(id: &str, current: &str, title: &str) -> Result<()> {
    let data: serde_json::Value = serde_json::from_slice(&get("versions.json", 512000)?)?;
    let r = &data[id]["releases"][0];
    let field = |k: &str| r[k].as_str().ok_or("Sin versión");
    let v = field("version")?;
    let next = semver::Version::parse(v)?;
    let old = semver::Version::parse(current)?;
    if next <= old
        || (old.pre.is_empty() && !next.pre.is_empty())
        || field("platform")? != "Windows x64"
    {
        return Ok(());
    }
    let file = field("url")?;
    let hash = field("sha256")?;
    verify(id, v, file, hash, field("signature")?)?;
    let note = if matches!(id, "cliente" | "admin" | "servidor") {
        "\nCoordina la actualización de las tres aplicaciones con tu comunidad."
    } else {
        ""
    };
    if !prompt(
        title,
        &format!("Tienes {current}. Hay una nueva versión {v}.{note}\n¿Quieres descargarla ahora?"),
        true,
    ) {
        return Ok(());
    }
    let install = || -> Result<()> {
        let bytes = get(file, 25 * 1024 * 1024)?;
        if format!("{:X}", Sha256::digest(&bytes)) != hash {
            return Err("Integridad".into());
        }
        let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Perfil")?)
            .join("FluxAir")
            .join("Updates")
            .join(id);
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!("{}-{}", std::process::id(), file));
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        out.write_all(&bytes)?;
        drop(out);
        if !prompt(title,&format!("Versión {v} verificada. Guarda tu trabajo y haz una copia de tus datos. El instalador puede cerrar la aplicación. ¿Quieres instalarla ahora?"),true){std::fs::remove_file(path)?;return Ok(())}
        if format!("{:X}", Sha256::digest(std::fs::read(&path)?)) != hash {
            return Err("Integridad".into());
        }
        std::process::Command::new(&path).current_dir(dir).spawn()?;
        Ok(())
    };
    if install().is_err() {
        prompt(
            title,
            "No se pudo completar la actualización. Vuelve a intentarlo al abrir la aplicación.",
            false,
        );
    }
    Ok(())
}
pub fn start(id: &'static str, current: &'static str, title: &'static str) {
    if cfg!(target_os = "windows")
        && cfg!(target_arch = "x86_64")
        && !std::env::args_os().any(|a| a == "--isolated" || a == "--headless")
    {
        std::thread::spawn(move || {
            let _ = check(id, current, title);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn release_signature() {
        let raw = std::fs::read(std::env::var("FLUXAIR_TEST_CATALOG").unwrap()).unwrap();
        let catalog: serde_json::Value = serde_json::from_slice(&raw).unwrap();
        let release = &catalog["media"]["releases"][0];
        let field = |key: &str| release[key].as_str().unwrap();
        let valid = |id: &str, version: &str| {
            verify(
                id,
                version,
                field("url"),
                field("sha256"),
                field("signature"),
            )
            .is_ok()
        };
        assert!(valid("media", field("version")));
        assert!(!valid("cliente", field("version")));
        assert!(!valid("media", "99.0.0"));
    }
}
