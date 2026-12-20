use super::{license_format::*, *};
use ed25519_dalek::{Signature, VerifyingKey};
use rusqlite::{Connection, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path, sync::OnceLock};
use windows::Win32::System::{Registry::*, SystemInformation::*};
const LIMIT: usize = 50;
const PUBLIC: &[u8; 32] = include_bytes!("licensing.pub");

fn uuid(mut records: &[u8]) -> Option<&[u8]> {
    while records.len() >= 4 {
        let size = records[1] as usize;
        if size < 4 || size > records.len() || records[0] == 127 {
            break;
        }
        if records[0] == 1 && size >= 24 {
            let id = &records[8..24];
            return (!id.iter().all(|&b| b == 0) && !id.iter().all(|&b| b == 255)).then_some(id);
        }
        let next = records[size..].windows(2).position(|v| v == [0, 0])?;
        records = &records[size + next + 2..];
    }
    None
}
fn encode(id: &[u8]) -> String {
    let hash = Sha256::new()
        .chain_update(b"GestorMedia/HWID/v1")
        .chain_update(id)
        .finalize();
    let mut out = String::new();
    for (i, b) in hash[..16].iter().enumerate() {
        if i != 0 && i % 4 == 0 {
            out.push('-')
        }
        out.push(ALPHABET[(b & 31) as usize] as char)
    }
    out
}
fn hardware() -> Option<String> {
    use windows::core::w;
    unsafe {
        let n = GetSystemFirmwareTable(RSMB, 0, None);
        if (8..=16777216).contains(&n) {
            let mut table = vec![0; n as usize];
            if GetSystemFirmwareTable(RSMB, 0, Some(&mut table)) == n {
                if let Some(id) = uuid(&table[8..]) {
                    return Some(encode(id));
                }
            }
        }
        let mut buffer = [0u8; 128];
        let mut size = buffer.len() as u32;
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Cryptography"),
            w!("MachineGuid"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
        (size >= 32).then(|| encode(&buffer[..size as usize]))
    }
}
fn code() -> &'static str {
    static CODE: OnceLock<Option<String>> = OnceLock::new();
    CODE.get_or_init(hardware).as_deref().unwrap_or("")
}
fn today() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay)
}
fn verify(raw: &[u8], hw: &str, date: &str, key: &[u8; 32]) -> Result<String, String> {
    let invalid = "Archivo de licencia no válido o modificado.";
    let (body, sig) = raw
        .split_at_checked(raw.len().checked_sub(64).ok_or(invalid)?)
        .ok_or(invalid)?;
    VerifyingKey::from_bytes(key)
        .map_err(|_| invalid)?
        .verify_strict(body, &Signature::from_slice(sig).map_err(|_| invalid)?)
        .map_err(|_| invalid)?;
    let text = std::str::from_utf8(body).map_err(|_| invalid)?;
    let parts: Vec<_> = text.split('|').collect();
    let ["GestorMedia/1", id, start, end] = parts[..] else {
        return Err(invalid.into());
    };
    if !valid_code(id)
        || !valid_date(start)
        || (end != "*" && (!valid_date(end) || end < start))
        || payload(id, start, end) != text
    {
        return Err(invalid.into());
    }
    if id != hw {
        return Err("Esta licencia pertenece a otro equipo.".into());
    }
    if start > date {
        return Err("La licencia aún no está vigente. Comprueba la fecha del equipo.".into());
    }
    if end == "*" {
        return Ok("*".into());
    }
    if date > end {
        return Err(format!("La licencia venció el {end}."));
    }
    Ok(end.into())
}
fn open() -> store::Result<Connection> {
    #[cfg(test)]
    return database(Path::new(":memory:"));
    #[cfg(not(test))]
    {
        profile()
    }
}
#[cfg(not(test))]
fn profile() -> store::Result<Connection> {
    let folder = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Falta LocalAppData")?).join(
        if cfg!(feature = "trial") {
            "GestorMedia-Prueba"
        } else {
            "GestorMedia-Licencia"
        },
    );
    std::fs::create_dir_all(&folder)?;
    database(&folder.join("plan.sqlite3"))
}
fn database(path: &Path) -> store::Result<Connection> {
    let db = Connection::open(path)?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS plan(id INTEGER PRIMARY KEY CHECK(id=1),license BLOB,day TEXT NOT NULL,used INTEGER NOT NULL CHECK(used BETWEEN 0 AND 50));
    INSERT OR IGNORE INTO plan VALUES(1,NULL,'',0);")?;
    Ok(db)
}
#[derive(Default)]
struct Plan {
    paid: bool,
    left: usize,
    detail: String,
}
fn check(
    db: &mut Connection,
    date: &str,
    count: usize,
    hw: &str,
    key: &[u8; 32],
    import: Option<&[u8]>,
) -> store::Result<Plan> {
    let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let (saved, last, used): (Option<Vec<u8>>, String, usize) =
        tx.query_row("SELECT license,day,used FROM plan WHERE id=1", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
    if last.as_str() > date {
        return Err("Comprueba la fecha del equipo para volver a realizar cambios.".into());
    }
    if let Some(raw) = import {
        let next = verify(raw, hw, date, key)?;
        if let Some(active) = saved.as_deref().and_then(|b| verify(b, hw, date, key).ok()) {
            if next != "*" && (active == "*" || next < active) {
                return Err("Ya tienes una licencia con mayor duración.".into());
            }
        }
        tx.execute("UPDATE plan SET license=? WHERE id=1", [raw])?;
    }
    let mut plan = Plan {
        left: LIMIT - if last == date { used } else { 0 },
        ..Default::default()
    };
    if let Some(raw) = import.or(saved.as_deref()) {
        match verify(raw, hw, date, key) {
            Ok(label) => {
                plan.paid = true;
                plan.detail = if label == "*" {
                    "Permanente".into()
                } else {
                    format!("Hasta el {label} inclusive")
                }
            }
            Err(e) => plan.detail = e,
        }
    }
    if !plan.paid && count > plan.left {
        return Err(format!("Quedan {} de 50 cambios hoy. El lote requiere {count}. Reduce la selección o activa tu licencia en Ajustes.",plan.left).into());
    }
    if !plan.paid {
        plan.left -= count
    }
    if last != date || (!plan.paid && count > 0) {
        tx.execute(
            "UPDATE plan SET day=?,used=? WHERE id=1",
            rusqlite::params![date, LIMIT - plan.left],
        )?;
    }
    tx.commit()?;
    Ok(plan)
}
// Reserve before disk changes so two windows cannot both use the last credit.
#[derive(Default)]
pub struct Permit {
    db: Option<Connection>,
    day: String,
    count: usize,
    done: usize,
}
impl Permit {
    pub fn completed(&mut self, count: usize) {
        self.done = count;
    }
    pub fn add(&mut self, count: usize) {
        self.done += count;
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        if let Some(db) = &self.db {
            let unused = self.count.saturating_sub(self.done);
            if unused > 0 && !std::thread::panicking() {
                let _ = db.execute(
                    "UPDATE plan SET used=used-? WHERE day=?",
                    rusqlite::params![unused, self.day],
                );
            }
        }
    }
}
pub fn reserve(count: usize) -> Result<Permit, String> {
    if count == 0 {
        return Ok(Permit::default());
    }
    let mut db = open().map_err(|e| e.to_string())?;
    let day = today();
    let plan = check(&mut db, &day, count, code(), PUBLIC, None).map_err(|e| e.to_string())?;
    Ok(Permit {
        db: (!plan.paid).then_some(db),
        day,
        count,
        done: 0,
    })
}
fn read_plan(path: Option<&Path>) -> store::Result<Plan> {
    let mut bytes = Vec::new();
    if let Some(p) = path {
        let file = std::fs::File::open(p)?;
        if !file.metadata()?.is_file() {
            return Err("Elige un archivo de licencia.".into());
        }
        file.take(257).read_to_end(&mut bytes)?;
        if bytes.len() > 256 {
            return Err("Archivo de licencia demasiado grande.".into());
        }
    }
    check(
        &mut open()?,
        &today(),
        0,
        code(),
        PUBLIC,
        path.map(|_| bytes.as_slice()),
    )
}
#[derive(Default)]
pub struct Panel {
    plan: Plan,
    last: Option<Instant>,
    notice: String,
}
impl Panel {
    pub fn invalidate(&mut self) {
        self.last = None
    }
    pub fn refresh(&mut self, smoke: bool) {
        if self
            .last
            .is_some_and(|v| v.elapsed() < Duration::from_secs(10))
        {
            return;
        }
        self.last = Some(Instant::now());
        if smoke {
            self.plan.left = LIMIT;
            return;
        }
        self.plan = read_plan(None).unwrap_or_else(|e| Plan {
            detail: e.to_string(),
            ..Default::default()
        });
    }
    pub fn label(&self) -> String {
        if self.plan.paid {
            "Ilimitado".into()
        } else {
            format!("Gratis · {}/50", self.plan.left)
        }
    }
    pub fn show(&mut self, ui: &mut Ui, smoke: bool) {
        let hw = if smoke { "E7RT-89T0-EGTY-PR00" } else { code() };
        card().show(ui,|ui|{
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y=8.;
            ui.horizontal_wrapped(|ui|{
                ui.heading("Licencia");
                ui.colored_label(palette().accent,self.label());
            });
            if !self.plan.detail.is_empty(){
                ui.colored_label(if self.plan.paid{palette().accent}else{palette().error},&self.plan.detail);
            }
            if !self.plan.paid{
                ui.add(ProgressBar::new(self.plan.left as f32/LIMIT as f32).fill(palette().accent).desired_height(5.));
                muted(ui,format!("Te quedan {} cambios hasta medianoche. Buscar, previsualizar y recuperar son gratis.",self.plan.left));
            }
            if hw.is_empty(){ui.label("No se pudo identificar el equipo.");return}
            muted(ui,"Envía este código al vendedor y abre aquí el archivo .gmlic que recibas.");
            ui.horizontal_wrapped(|ui|{
                ui.monospace(hw);
                if ui.button("Copiar código").clicked(){ui.ctx().copy_text(hw.into());self.notice="Código copiado.".into()}
                if primary(ui,if self.plan.paid{"Renovar licencia"}else{"Activar licencia"})&&!smoke{
                    if let Some(path)=rfd::FileDialog::new().add_filter("Licencia GestorMedia",&["gmlic"]).pick_file(){
                        match read_plan(Some(&path)){
                            Ok(plan)=>{self.plan=plan;self.notice="Licencia activada en este equipo.".into()},
                            Err(e)=>self.notice=e.to_string()
                        }
                    }
                }
            });
            if cfg!(feature="trial") && self.plan.paid && !smoke && ui.button("Volver al plan gratis de prueba").on_hover_text("Conserva tu archivo para volver a activarlo. El cupo diario no se reinicia.").clicked(){
                match open().and_then(|db|{db.execute("UPDATE plan SET license=NULL WHERE id=1",[])?;Ok(())}){
                    Ok(())=>{self.notice="Licencia retirada de la prueba. Puedes importar el archivo de nuevo.".into();self.invalidate();},
                    Err(e)=>self.notice=e.to_string()
                }
            }
            if !self.notice.is_empty(){ui.label(&self.notice);}
        });
    }
}
impl Desktop {
    pub fn permit(&mut self, count: usize) -> Option<Permit> {
        match reserve(count) {
            Ok(value) => Some(value),
            Err(e) => {
                self.limit_notice = e;
                self.license.invalidate();
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    const HW: &str = "E7RT-89T0-EGTY-PR00";
    const DAY: &str = "2026-12-20";
    #[test]
    fn machine_code() {
        let mut records = [1u8; 26];
        records[1] = 24;
        assert!(valid_code(&encode(uuid(&records).unwrap())));
        records[8..24].fill(255);
        assert!(uuid(&records).is_none());
        assert!(uuid(&[1, 44, 0, 0]).is_none());
        assert!(valid_code(code()));
        assert_eq!(hardware().as_deref(), Some(code()));
    }
    #[test]
    fn import_expiry_signature_and_wrong_device() -> store::Result<()> {
        let mut db = open()?;
        let private = SigningKey::from_bytes(&[7; 32]);
        let pk = private.verifying_key().to_bytes();
        let license = |end: &str| {
            let mut bytes = payload(HW, DAY, end).into_bytes();
            bytes.extend_from_slice(&private.sign(&bytes).to_bytes());
            bytes
        };
        let dated = license("2026-12-21");
        assert!(verify(&dated, "0000-0000-0000-0000", DAY, &pk).is_err());
        assert!(verify(&dated, HW, DAY, PUBLIC).is_err());
        assert!(verify(&dated[..12], HW, DAY, &pk).is_err());
        assert!(verify(&dated, HW, "2026-12-19", &pk).is_err());
        assert!(verify(&license("2027-02-29"), HW, DAY, &pk).is_err());
        assert!(check(&mut db, DAY, 5000, HW, &pk, Some(&dated))?.paid);
        let mut altered = dated.clone();
        altered[10] ^= 1;
        assert!(check(&mut db, DAY, 0, HW, &pk, Some(&altered)).is_err());
        assert!(check(&mut db, "2026-12-21", 1000, HW, &pk, None)?.paid);
        assert!(!check(&mut db, "2026-12-22", 50, HW, &pk, None)?.paid);
        assert!(check(&mut db, "2026-12-22", 1, HW, &pk, None).is_err());
        assert!(check(&mut db, "2026-12-22", 9999, HW, &pk, Some(&license("*")))?.paid);
        assert!(check(
            &mut db,
            "2026-12-22",
            0,
            HW,
            &pk,
            Some(&license("2027-01-01"))
        )
        .is_err());
        Ok(())
    }
    #[test]
    fn quota_survives_restart_and_partial_failure() -> store::Result<()> {
        let path = std::env::temp_dir().join(format!(
            "gm-plan-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let mut db = database(&path)?;
        let mut other = database(&path)?;
        assert!(check(&mut db, DAY, 51, HW, PUBLIC, None).is_err());
        assert_eq!(check(&mut db, DAY, 50, HW, PUBLIC, None)?.left, 0);
        assert!(check(&mut other, DAY, 1, HW, PUBLIC, None).is_err());
        let mut permit = Permit {
            db: Some(db),
            day: DAY.into(),
            count: 50,
            done: 0,
        };
        std::thread::spawn(move || permit.completed(49))
            .join()
            .unwrap();
        assert_eq!(check(&mut other, DAY, 1, HW, PUBLIC, None)?.left, 0);
        drop(other);
        let mut db = database(&path)?;
        assert!(check(&mut db, DAY, 1, HW, PUBLIC, None).is_err());
        assert_eq!(check(&mut db, DAY, 0, HW, PUBLIC, None)?.left, 0);
        assert!(check(&mut db, "2026-12-19", 1, HW, PUBLIC, None).is_err());
        assert_eq!(check(&mut db, "2026-12-21", 1, HW, PUBLIC, None)?.left, 49);
        drop(db);
        std::fs::remove_file(path)?;
        Ok(())
    }
    #[test]
    #[ignore = "Requiere los archivos de ejemplo del emisor privado"]
    fn verify_issuer_samples() -> store::Result<()> {
        let dir = PathBuf::from(std::env::var_os("GM_LICENSE_SAMPLES").unwrap());
        for file in ["sample.gmlic", "dated.gmlic"] {
            let bytes = std::fs::read(dir.join(file))?;
            verify(&bytes, HW, DAY, PUBLIC)?;
            assert_eq!(
                verify(&bytes, HW, "2027-01-01", PUBLIC).is_ok(),
                file == "sample.gmlic"
            );
        }
        Ok(())
    }
}
