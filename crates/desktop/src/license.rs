use super::{license_format::*, *};
use crate::quota::LIMIT;
use ed25519_dalek::{Signature, VerifyingKey};
use rusqlite::{Connection, TransactionBehavior};
use sha2::{Digest, Sha256};
use std::{io::Read, path::Path, sync::OnceLock};
use windows::Win32::System::{Registry::*, SystemInformation::*};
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
    generation: u64,
    minutes: u64,
    unavailable: bool,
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
    let legacy = if last == date { used } else { 0 };
    let mut plan = quota::activation(legacy, |shared| {
        let effective = if valid_date(&shared.last_date) {
            date.max(shared.last_date.as_str())
        } else {
            date
        };
        let mut active = verify(&shared.file, hw, effective, key).ok();
        let mut candidate = None;
        if let Some(raw) = import {
            let next = verify(raw, hw, effective, key)?;
            if active
                .as_ref()
                .is_some_and(|current| next != "*" && (current == "*" || next < *current))
            {
                return Err("Ya tienes una licencia con mayor duración en este equipo.".into());
            }
            candidate = Some((raw, next));
        } else if let Some(raw) = saved.as_deref() {
            if let Ok(old) = verify(raw, hw, effective.max(&last), key) {
                if active
                    .as_ref()
                    .is_none_or(|current| current != "*" && (old == "*" || old > *current))
                {
                    candidate = Some((raw, old));
                }
            }
        }
        let effective = effective.to_owned();
        if let Some((raw, end)) = candidate {
            shared.file = raw.to_vec();
            active = Some(end);
        }
        let mut plan = Plan {
            left: LIMIT,
            ..Default::default()
        };
        if !shared.file.is_empty() {
            if active.as_deref() != Some("*") {
                shared.last_date = effective.clone();
            }
            match active {
                Some(end) => {
                    plan.paid = true;
                    plan.detail = if end == "*" {
                        "Permanente · Todos los usuarios de este equipo".into()
                    } else {
                        format!("Todos los usuarios · Hasta el {end} inclusive")
                    };
                }
                None => plan.detail = verify(&shared.file, hw, &effective, key).unwrap_err(),
            }
        }
        Ok(plan)
    })?;
    if saved.is_some() && plan.paid {
        tx.execute("UPDATE plan SET license=NULL WHERE id=1", [])?;
    }
    tx.commit()?;
    if !plan.paid {
        let balance = quota::spend(count, if last == date { used } else { 0 })?;
        plan.left = balance.left;
        plan.generation = balance.generation;
        plan.minutes = balance.minutes;
    }
    Ok(plan)
}
// Reserve before disk changes so two windows cannot both use the last credit.
#[derive(Default)]
pub struct Permit {
    generation: Option<u64>,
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
        if let Some(generation) = self.generation {
            let unused = self.count.saturating_sub(self.done);
            if unused > 0 && !std::thread::panicking() {
                let _ = quota::refund(generation, unused);
            }
        }
    }
}
pub fn reserve(count: usize) -> store::Result<Permit> {
    if count == 0 {
        return Ok(Permit::default());
    }
    let mut db = open()?;
    let day = today();
    let plan = check(&mut db, &day, count, code(), PUBLIC, None)?;
    Ok(Permit {
        generation: (!plan.paid).then_some(plan.generation),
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
    known: bool,
    pending: Option<mpsc::Receiver<Plan>>,
    last: Option<Instant>,
    notice: String,
}
impl Panel {
    pub fn invalidate(&mut self) {
        self.last = None;
        // A reading that started before the change could show the old balance.
        self.pending = None;
    }
    // The counter can take almost a second if another account is using it, so it is read
    // on another thread.
    pub fn refresh(&mut self, ctx: &Context, smoke: bool) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(plan) => {
                    self.plan = plan;
                    self.known = true;
                    if !self.plan.unavailable
                        && self.notice == "Esperando la autorización de Windows…"
                    {
                        self.notice = "Contador compartido configurado.".into();
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => {}
            }
            self.pending = None;
        }
        if self.last.is_some_and(|v| {
            v.elapsed() < Duration::from_secs(if self.plan.unavailable { 2 } else { 10 })
        }) {
            return;
        }
        self.last = Some(Instant::now());
        if smoke {
            self.known = true;
            self.plan.left = LIMIT;
            self.plan.minutes = 1440;
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(read_plan(None).unwrap_or_else(|e| Plan {
                unavailable: true,
                detail: e.to_string(),
                ..Default::default()
            }));
            ctx.request_repaint();
        });
    }
    pub fn label(&self) -> String {
        if !self.known {
            "Comprobando…".into()
        } else if self.plan.unavailable {
            "Sin saldo verificado".into()
        } else if self.plan.paid {
            "Ilimitado".into()
        } else {
            format!("Gratis · {}/{LIMIT}", self.plan.left)
        }
    }
    pub fn show(&mut self, ui: &mut Ui, smoke: bool) {
        ui.ctx()
            .request_repaint_after(Duration::from_secs(if self.plan.unavailable {
                2
            } else {
                30
            }));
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
            if self.plan.unavailable{
                if self.plan.detail.contains("Configura el contador") && ui.button("Configurar para todos los usuarios").clicked(){
                    self.notice=match quota::request_setup(){
                        Ok(())=>"Esperando la autorización de Windows…".into(),
                        Err(e)=>e.to_string(),
                    };
                    self.invalidate();
                }
                if ui.button("Volver a comprobar").clicked(){self.invalidate();}
            }else if self.known && !self.plan.paid{
                ui.add(ProgressBar::new(self.plan.left as f32/LIMIT as f32).fill(palette().accent).desired_height(5.));
                let label=if self.plan.left==LIMIT{"Las 24 horas empiezan con el primer cambio.".into()}else{format!("Renovación en {} h {:02} min.",self.plan.minutes/60,self.plan.minutes%60)};
                muted(ui,format!("{} cambios disponibles para todo el equipo. {label}",self.plan.left));
                muted(ui,"Buscar, previsualizar y deshacer cambios es gratis.");
            }
            if hw.is_empty(){ui.label("No se pudo identificar el equipo.");return}
            muted(ui,"Envía el código al vendedor. Abre el archivo .gmlic una sola vez para activar todas las cuentas de este equipo.");
            ui.horizontal_wrapped(|ui|{
                ui.monospace(hw);
                if ui.button("Copiar código").clicked(){ui.ctx().copy_text(hw.into());self.notice="Código copiado.".into()}
                if primary(ui,if self.plan.paid{"Renovar licencia"}else{"Activar licencia"})&&!smoke{
                    if let Some(path)=rfd::FileDialog::new().add_filter("Licencia GestorMedia",&["gmlic"]).pick_file(){
                        match read_plan(Some(&path)){
                            Ok(plan)=>{self.invalidate();self.plan=plan;self.known=true;self.notice="Licencia activada para todos los usuarios de Windows.".into()},
                            Err(e)=>self.notice=e.to_string()
                        }
                    }
                }
            });
            if !self.notice.is_empty(){ui.label(&self.notice);}
        });
    }
}
impl Desktop {
    pub fn permit(&mut self, count: usize) -> Option<Permit> {
        match reserve(count) {
            Ok(value) => Some(value),
            Err(e) => {
                self.limit_reached = e.is::<quota::Exceeded>();
                self.limit_notice = e.to_string();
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
        assert!(check(&mut open()?, DAY, 9000, HW, &pk, None)?.paid);
        assert!(!check(&mut open()?, DAY, 0, "0000-0000-0000-0000", &pk, None)?.paid);
        let mut altered = dated.clone();
        altered[10] ^= 1;
        assert!(check(&mut db, DAY, 0, HW, &pk, Some(&altered)).is_err());
        assert!(check(&mut db, "2026-12-21", 1000, HW, &pk, None)?.paid);
        assert!(!check(&mut db, "2026-12-22", 50, HW, &pk, None)?.paid);
        assert!(check(&mut db, "2026-12-22", 1, HW, &pk, None).is_err());
        assert!(!check(&mut db, DAY, 0, HW, &pk, None)?.paid);
        assert!(check(&mut db, DAY, 0, HW, &pk, Some(&dated)).is_err());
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
    fn migrate_previous_profile_and_renew_across_accounts() -> store::Result<()> {
        let private = SigningKey::from_bytes(&[8; 32]);
        let pk = private.verifying_key().to_bytes();
        let signed = |end: &str| {
            let mut data = payload(HW, DAY, end).into_bytes();
            data.extend_from_slice(&private.sign(&data).to_bytes());
            data
        };
        let mut a = open()?;
        a.execute("UPDATE plan SET license=?", [signed("2027-01-01")])?;
        assert!(check(&mut a, DAY, 500, HW, &pk, None)?.paid);
        let mut b = open()?;
        assert!(check(&mut b, DAY, 1000, HW, &pk, None)?.paid);
        assert!(check(&mut b, DAY, 0, HW, &pk, Some(&signed("*")))?.paid);
        assert!(check(&mut a, "2035-01-01", 500, HW, &pk, None)?.paid);
        Ok(())
    }
    #[test]
    fn shared_across_profiles_and_reinstall() -> store::Result<()> {
        let mut user_a = open()?;
        let mut user_b = open()?;
        let first = check(&mut user_a, DAY, 49, HW, PUBLIC, None)?;
        assert_eq!(first.left, 1);
        assert_eq!(
            check(&mut user_b, "2036-05-22", 1, HW, PUBLIC, None)?.left,
            0
        );
        drop(user_a);
        drop(user_b);
        assert!(check(&mut open()?, "2020-03-10", 1, HW, PUBLIC, None).is_err());
        assert!(check(&mut open()?, "2040-01-01", 1, HW, PUBLIC, None).is_err());
        drop(Permit {
            generation: Some(first.generation),
            count: 49,
            done: 48,
        });
        assert_eq!(check(&mut open()?, DAY, 1, HW, PUBLIC, None)?.left, 0);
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
