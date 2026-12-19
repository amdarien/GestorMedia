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

pub fn available(current: &str) -> Result<Option<Release>> {
    let data: serde_json::Value = serde_json::from_slice(&get("versions.json", 512000)?)?;
    let r = &data["media"]["releases"][0];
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
        if format!("{:X}", Sha256::digest(std::fs::read(&self.path)?)) != self.hash {
            return Err("Integridad".into());
        }
        std::process::Command::new(&self.path)
            .current_dir(self.path.parent().ok_or("Destino")?)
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
