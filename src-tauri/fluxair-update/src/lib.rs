use ed25519_dalek::{Signature, VerifyingKey};
use sha2::{Digest, Sha256};
use std::{error::Error, io::Write, time::Duration};
use std::{io::Read, path::PathBuf};
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const SITE: &str = "https://fluxair.pages.dev";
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
const MAX: u64 = 25 * 1024 * 1024;
#[derive(Clone)]
pub struct Release {
    pub version: String,
    file: String,
    hash: String,
}

pub fn official(v: &str) -> bool {
    semver::Version::parse(v)
        .is_ok_and(|v| v.pre.is_empty() && v.build.is_empty() && matches!(v.patch, 0 | 5))
}
pub fn available(current: &str) -> Result<Option<Release>> {
    available_in(current, false)
}
pub fn available_in(current: &str, include_beta: bool) -> Result<Option<Release>> {
    let data: serde_json::Value = serde_json::from_slice(&get("versions.json", 512000)?)?;
    let r = select(&data["media"], include_beta)?;
    parse_release(r, current)
}
fn select(media: &serde_json::Value, include_beta: bool) -> Result<&serde_json::Value> {
    let stable = &media["releases"][0];
    let version = stable["version"]
        .as_str()
        .ok_or("Falta la versión oficial")?;
    if !official(version) {
        return Err("Canal oficial incorrecto".into());
    }
    if include_beta {
        if let Some(beta) = media.get("beta").filter(|b| !b.is_null()) {
            let v = beta["version"].as_str().ok_or("Falta la versión beta")?;
            let b = semver::Version::parse(v)?;
            if !official(v)
                && b.pre.is_empty()
                && b.build.is_empty()
                && b > semver::Version::parse(version)?
            {
                return Ok(beta);
            }
        }
    }
    Ok(stable)
}
fn parse_release(r: &serde_json::Value, current: &str) -> Result<Option<Release>> {
    let field = |k: &str| r[k].as_str().ok_or("Catálogo incompleto");
    let version = field("version")?;
    let next = semver::Version::parse(version)?;
    let old = semver::Version::parse(current)?;
    if next <= old
        || (old.pre.is_empty() && !next.pre.is_empty())
        || field("platform")? != "Windows x64"
    {
        return Ok(None);
    }
    let file = field("url")?;
    let hash = field("sha256")?;
    verify("media", version, file, hash, field("signature")?)?;
    Ok(Some(Release {
        version: version.into(),
        file: file.into(),
        hash: hash.into(),
    }))
}

pub struct Installer {
    path: PathBuf,
    hash: String,
}
impl Installer {
    pub fn launch(&self) -> Result<()> {
        self.start(false)
    }
    pub fn install_on_exit(&self) -> Result<()> {
        self.start(true)
    }
    fn start(&self, automatic: bool) -> Result<()> {
        if format!("{:X}", Sha256::digest(std::fs::read(&self.path)?)) != self.hash {
            return Err("Integridad".into());
        }
        let mut cmd = std::process::Command::new(&self.path);
        if automatic {
            cmd.arg("/S")
                .arg(format!("/UPDATEPID={}", std::process::id()));
        }
        cmd.current_dir(self.path.parent().ok_or("Destino")?)
            .spawn()?;
        Ok(())
    }
    pub fn discard(self) {
        let _ = std::fs::remove_file(self.path);
    }
}
fn read_installer(
    mut reader: impl Read,
    total: Option<u64>,
    hash: &str,
    mut progress: impl FnMut(u64, Option<u64>) -> bool,
) -> Result<Vec<u8>> {
    if total.is_some_and(|n| n > MAX) {
        return Err("Tamaño".into());
    }
    let mut bytes = Vec::new();
    let mut buf = [0u8; 65536];
    let mut last = std::time::Instant::now();
    if !progress(0, total) {
        return Err("Cancelado".into());
    }
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        if bytes.len() + n > MAX as usize {
            return Err("Tamaño".into());
        }
        bytes.extend_from_slice(&buf[..n]);
        if last.elapsed().as_millis() >= 75 {
            if !progress(bytes.len() as u64, total) {
                return Err("Cancelado".into());
            }
            last = std::time::Instant::now()
        }
    }
    if !progress(bytes.len() as u64, total) {
        return Err("Cancelado".into());
    }
    if total.is_some_and(|n| n != bytes.len() as u64)
        || format!("{:X}", Sha256::digest(&bytes)) != hash
    {
        return Err("Integridad".into());
    }
    Ok(bytes)
}
impl Release {
    pub fn download(&self, progress: impl FnMut(u64, Option<u64>) -> bool) -> Result<Installer> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(300)))
            .max_redirects(0)
            .build()
            .into();
        let mut response = agent.get(format!("{SITE}/{}", self.file)).call()?;
        if response.status() != 200 {
            return Err("HTTP".into());
        }
        let total = response
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok()?.parse().ok());
        let bytes = read_installer(response.body_mut().as_reader(), total, &self.hash, progress)?;
        let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Perfil")?)
            .join("FluxAir/Updates/media");
        std::fs::create_dir_all(&dir)?;
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let path = dir.join(format!("{}-{nonce}-{}", std::process::id(), self.file));
        let mut out = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        if let Err(e) = out.write_all(&bytes).and_then(|_| out.sync_all()) {
            drop(out);
            let _ = std::fs::remove_file(path);
            return Err(e.into());
        }
        Ok(Installer {
            path,
            hash: self.hash.clone(),
        })
    }
}

#[test]
fn progress_and_integrity() {
    let data = b"MZ-test";
    let hash = format!("{:X}", Sha256::digest(data));
    let mut events = Vec::new();
    read_installer(&data[..], Some(7), &hash, |n, _| {
        events.push(n);
        true
    })
    .unwrap();
    assert_eq!(events, vec![0, 7]);
    assert!(read_installer(&data[..], None, &hash, |_, _| false).is_err());
    assert!(read_installer(&data[..], None, "wrong", |_, _| true).is_err());
    assert!(read_installer(&data[..], Some(MAX + 1), &hash, |_, _| true).is_err());
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requires live website"]
    fn published_installer() {
        let release = available("1.0.0").unwrap().unwrap();
        let mut received = 0;
        let installer = release
            .download(|n, _| {
                assert!(n >= received);
                received = n;
                true
            })
            .unwrap();
        installer.discard();
        assert!(received > 0);
    }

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
#[test]
fn channel_selection() {
    use serde_json::json;
    for (stable, beta, want) in [
        ("2.2.5", "2.2.6", "2.2.6"),
        ("2.2.5", "2.2.7", "2.2.7"),
        ("2.3.0", "2.2.9", "2.3.0"),
        ("2.3.0", "2.3.1", "2.3.1"),
        ("2.3.5", "2.3.4", "2.3.5"),
    ] {
        let m = json!({"releases":[{"version":stable}],"beta":{"version":beta}});
        assert_eq!(select(&m, false).unwrap()["version"], stable);
        assert_eq!(select(&m, true).unwrap()["version"], want);
    }
    let m = json!({"releases":[{"version":"2.3.0"}]});
    assert_eq!(select(&m, true).unwrap()["version"], "2.3.0");
    assert!(select(&json!({"releases":[{"version":"2.2.7"}]}), false).is_err());
}
#[test]
#[ignore = "Consulta los dos canales publicados y ejecuta el instalador solo en el entorno de prueba"]
fn live_channels() {
    let root = std::path::PathBuf::from(std::env::var_os("GM_UPDATE_SANDBOX").unwrap())
        .canonicalize()
        .unwrap();
    assert!(root.starts_with(std::env::temp_dir().canonicalize().unwrap()));
    for (channel, current, expected) in [(false, "2.2.0", "2.2.5"), (true, "2.2.6", "2.2.7")] {
        let r = available_in(current, channel).unwrap().unwrap();
        assert_eq!(r.version, expected);
        let dir = root.join(expected);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join(".gm-test-sandbox"), "test").unwrap();
        let i = r.download(|_, _| true).unwrap();
        let status = std::process::Command::new(&i.path)
            .args(["/S", "/TEST"])
            .arg(format!(
                "/D={}",
                dir.display().to_string().trim_start_matches(r"\\?\")
            ))
            .status()
            .unwrap();
        i.discard();
        assert!(status.success() && dir.join("GestorMedia.exe").is_file());
    }
    assert!(available_in("2.2.6", false).unwrap().is_none());
}
