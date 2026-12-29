// The free budget belongs to Windows, not to the current profile or install.
// Use monotonic time within a boot and UTC elapsed time between boots.
use crate::store::Result;
use serde::{Deserialize, Serialize};
use std::{
    io,
    ptr::{null, null_mut},
};
use windows_sys::{
    core::w,
    Win32::{
        Foundation::*,
        Security::{Authorization::*, Cryptography::*, SECURITY_ATTRIBUTES},
        System::{Registry::*, Threading::*, WindowsProgramming::QueryInterruptTime},
    },
};

pub const LIMIT: usize = 50;
const PERIOD: u64 = 86_400_000;
const KEY: *const u16 = w!("SOFTWARE\\GestorMedia.Quota.v1");
const START:&str="Configura el contador del equipo en Apariencia y ajustes → Licencia. Windows puede pedir permisos de administrador.";
const INVALID: &str =
    "No se pudo comprobar el contador del equipo. Se conservó el registro sin reiniciarlo.";
#[derive(Serialize, Deserialize, Default, Debug, Clone, PartialEq)]
struct State {
    generation: u64,
    used: usize,
    elapsed: u64,
    tick: u64,
    #[serde(default)]
    utc: u64,
    #[serde(default)]
    boot: [u8; 16],
}
/// The remaining changes do not cover the batch. Any other error means the counter failed.
#[derive(Debug)]
pub struct Exceeded(String);
impl std::fmt::Display for Exceeded {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Exceeded {}
#[derive(Default)]
pub struct Balance {
    pub generation: u64,
    pub left: usize,
    pub minutes: u64,
}
enum Action {
    Spend(usize),
    Return(u64, usize),
}
impl State {
    #[cfg(test)]
    fn apply(&mut self, now: u64, action: Action) -> Result<Balance> {
        self.advance(now, 0, [0; 16], action)
    }
    fn advance(&mut self, now: u64, utc: u64, boot: [u8; 16], action: Action) -> Result<Balance> {
        if self.used > LIMIT || self.elapsed >= PERIOD {
            return Err(INVALID.into());
        }
        if self.used > 0 {
            let uptime = now.checked_sub(self.tick).unwrap_or(now);
            let reboot = if self.boot == [0; 16] || boot == [0; 16] {
                now < self.tick
            } else {
                self.boot != boot
            };
            let delta = if reboot && self.utc != 0 {
                utc.saturating_sub(self.utc).max(uptime)
            } else {
                uptime
            };
            self.elapsed = self.elapsed.saturating_add(delta);
            if self.elapsed >= PERIOD {
                self.generation = self.generation.checked_add(1).ok_or(INVALID)?;
                self.used = 0;
                self.elapsed = 0;
            }
        }
        let starting = self.used == 0;
        match action {
            Action::Spend(n) => {
                if n > LIMIT - self.used {
                    return Err(Exceeded(format!("Quedan {} de {LIMIT} cambios en este equipo. El lote requiere {n}. Reduce la selección o activa una licencia.",LIMIT-self.used)).into());
                }
                self.used += n;
            }
            Action::Return(g, n) if g == self.generation => {
                self.used = self.used.checked_sub(n).ok_or(INVALID)?;
            }
            _ => {}
        }
        if starting || self.used == 0 || self.utc == 0 || self.boot != boot || now < self.tick {
            self.utc = utc;
        } else {
            // A calendar correction while running must not move the anchor.
            self.utc = self.utc.saturating_add(now - self.tick);
        }
        self.boot = boot;
        if self.used == 0 {
            self.elapsed = 0;
            self.tick = 0
        } else {
            self.tick = now
        }
        Ok(Balance {
            generation: self.generation,
            left: LIMIT - self.used,
            minutes: (PERIOD - self.elapsed).div_ceil(60000),
        })
    }
}
// SystemBootEnvironmentInformation returns the boot GUID as its first field.
// If unavailable, detect restarts by the interrupt clock moving backwards.
fn boot_id() -> [u8; 16] {
    #[link(name = "ntdll")]
    extern "system" {
        fn NtQuerySystemInformation(kind: u32, buffer: *mut u8, len: u32, written: *mut u32)
            -> i32;
    }
    let mut buffer = [0u64; 8];
    let mut len = 0;
    let result = unsafe { NtQuerySystemInformation(90, buffer.as_mut_ptr().cast(), 64, &mut len) };
    let mut id = [0; 16];
    if result >= 0 && len >= 16 {
        id[..8].copy_from_slice(&buffer[0].to_ne_bytes());
        id[8..].copy_from_slice(&buffer[1].to_ne_bytes());
    }
    id
}
fn tick() -> u64 {
    let mut t = 0;
    unsafe { QueryInterruptTime(&mut t) }
    t / 10000
}
fn ok(status: u32) -> Result<()> {
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32).into());
    }
    Ok(())
}
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
struct Lock(HANDLE);
impl Drop for Lock {
    fn drop(&mut self) {
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}
struct Security(SECURITY_ATTRIBUTES);
impl Security {
    fn new(sddl: *const u16) -> Result<Self> {
        let mut attrs = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: null_mut(),
            bInheritHandle: 0,
        };
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl,
                SDDL_REVISION_1,
                &mut attrs.lpSecurityDescriptor,
                null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error().into());
        }
        Ok(Self(attrs))
    }
}
impl Drop for Security {
    fn drop(&mut self) {
        unsafe {
            LocalFree(self.0.lpSecurityDescriptor);
        }
    }
}
fn lock() -> Result<Lock> {
    // Authenticated users can synchronize across sessions, without owning the object.
    let security = Security::new(w!("D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;0x100001;;;AU)"))?;
    unsafe {
        let handle = CreateMutexExW(
            &security.0,
            w!("Global\\GestorMedia.Quota.v1"),
            0,
            SYNCHRONIZATION_SYNCHRONIZE | MUTEX_MODIFY_STATE,
        );
        if handle.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        match WaitForSingleObject(handle, 750) {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Lock(handle)),
            _ => {
                CloseHandle(handle);
                Err("El contador está ocupado. Vuelve a intentarlo.".into())
            }
        }
    }
}
fn seal(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into()?,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let result = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_LOCAL_MACHINE | CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if result == 0 {
            return Err(INVALID.into());
        }
        let data = if output.cbData == 0 {
            vec![]
        } else {
            std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec()
        };
        LocalFree(output.pbData.cast());
        Ok(data)
    }
}
impl Key {
    fn open(root: HKEY, path: *const u16, initialize: bool, legacy: usize) -> Result<Self> {
        let mut k = null_mut();
        let access = KEY_QUERY_VALUE | KEY_SET_VALUE | KEY_WOW64_64KEY;
        let status = unsafe { RegOpenKeyExW(root, path, 0, access, &mut k) };
        if status == ERROR_SUCCESS {
            return Ok(Key(k));
        }
        if status != ERROR_FILE_NOT_FOUND {
            return Err(INVALID.into());
        }
        if !initialize {
            return Err(START.into());
        }
        // The ACL grants only query/set-value rights to authenticated users.
        let security = Security::new(w!("D:P(A;;KA;;;SY)(A;;KA;;;BA)(A;;0x3;;;AU)"))?;
        let mut disposition = 0;
        let status = unsafe {
            RegCreateKeyExW(
                root,
                path,
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                access,
                &security.0,
                &mut k,
                &mut disposition,
            )
        };
        if status == ERROR_ACCESS_DENIED {
            return Err(START.into());
        }
        ok(status)?;
        let key = Key(k);
        if disposition == REG_CREATED_NEW_KEY {
            key.write(&State {
                used: legacy.min(LIMIT),
                tick: if legacy == 0 { 0 } else { tick() },
                ..Default::default()
            })?;
        }
        Ok(key)
    }
    fn read(&self) -> Result<State> {
        let mut bytes = [0u8; 2048];
        let mut len = bytes.len() as u32;
        let status = unsafe {
            RegGetValueW(
                self.0,
                null(),
                w!("Budget"),
                RRF_RT_REG_BINARY,
                null_mut(),
                bytes.as_mut_ptr().cast(),
                &mut len,
            )
        };
        if status != ERROR_SUCCESS {
            return Err(INVALID.into());
        }
        serde_json::from_slice(&seal(&bytes[..len as usize], false)?).map_err(|_| INVALID.into())
    }
    fn write(&self, state: &State) -> Result<()> {
        let value = seal(&serde_json::to_vec(state)?, true)?;
        ok(unsafe {
            RegSetValueExW(
                self.0,
                w!("Budget"),
                0,
                REG_BINARY,
                value.as_ptr(),
                value.len().try_into()?,
            )
        })
    }
    fn update(&self, action: Action) -> Result<Balance> {
        let mut state = self.read()?;
        let before = state.clone();
        let utc = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_millis()
            .try_into()?;
        let result = state.advance(tick(), utc, boot_id(), action)?;
        if state.used != before.used
            || state.generation != before.generation
            || state.boot != before.boot
            || before.utc == 0
            || state.tick < before.tick
            || state.elapsed.saturating_sub(before.elapsed) >= 60000
        {
            self.write(&state)?;
        }
        Ok(result)
    }
}
pub fn setup(legacy: usize) -> Result<()> {
    let _guard = lock()?;
    Key::open(HKEY_LOCAL_MACHINE, KEY, true, legacy)?.update(Action::Spend(0))?;
    Ok(())
}
pub fn request_setup() -> Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let exe: Vec<u16> = std::env::current_exe()?
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            w!("runas"),
            exe.as_ptr(),
            w!("--setup-quota"),
            null(),
            1,
        )
    };
    if result as usize <= 32 {
        return Err("No se completó la autorización de Windows.".into());
    }
    Ok(())
}
#[cfg(not(test))]
fn transact(action: Action, legacy: usize) -> Result<Balance> {
    let _guard = lock()?;
    Key::open(HKEY_LOCAL_MACHINE, KEY, true, legacy)?.update(action)
}
#[cfg(test)]
fn transact(action: Action, _: usize) -> Result<Balance> {
    // The desktop tests never spend the real machine budget.
    thread_local! {static MOCK:std::cell::RefCell<State>=Default::default();}
    MOCK.with(|s| s.borrow_mut().apply(tick(), action))
}
pub fn spend(count: usize, legacy: usize) -> Result<Balance> {
    transact(Action::Spend(count), legacy)
}
pub fn refund(generation: u64, unused: usize) -> Result<()> {
    transact(Action::Return(generation, unused), 0)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_window_and_late_refund() -> Result<()> {
        let mut s = State::default();
        let start = PERIOD * 4;
        assert_eq!(s.apply(start, Action::Spend(0))?.left, 50);
        let first = s.apply(start + 10, Action::Spend(50))?;
        assert!(s.apply(start + 10 + PERIOD - 1, Action::Spend(1)).is_err());
        let next = s.apply(start + 10 + PERIOD, Action::Spend(2))?;
        assert_eq!(next.left, 48);
        assert_eq!(
            s.apply(start + 11 + PERIOD, Action::Return(first.generation, 40))?
                .left,
            48
        );
        Ok(())
    }
    #[test]
    fn reboot_is_not_a_fresh_day() -> Result<()> {
        let mut s = State::default();
        s.apply(5 * PERIOD, Action::Spend(50))?;
        s.apply(5 * PERIOD + 60000, Action::Spend(0))?;
        assert_eq!(s.apply(120000, Action::Spend(0))?.minutes, 1437);
        assert!(s.apply(120001, Action::Spend(1)).is_err());
        assert_eq!(s.apply(PERIOD - 60000, Action::Spend(1))?.left, 49);
        Ok(())
    }
    #[test]
    fn powered_off_time_and_calendar_jumps() -> Result<()> {
        let boot = boot_id();
        assert_ne!(boot, [0; 16]);
        assert_eq!(boot, boot_id());
        let mut s = State::default();
        let t = 1_800_000_000_000;
        s.advance(500, t - 500, [1; 16], Action::Spend(0))?;
        s.advance(1000, t, [1; 16], Action::Spend(50))?;
        assert_eq!(s.utc, t);
        assert_eq!(
            s.advance(2000, t + PERIOD * 10, [1; 16], Action::Spend(0))?
                .left,
            0
        );
        assert_eq!(
            s.advance(3000, t - 10000, [1; 16], Action::Spend(0))?.left,
            0
        );
        assert_eq!(
            s.advance(4000, t + PERIOD - 1, [2; 16], Action::Spend(0))?
                .left,
            0
        );
        assert_eq!(
            s.advance(4001, t + PERIOD, [2; 16], Action::Spend(0))?.left,
            50
        );
        s.advance(5000, t + PERIOD + 1000, [2; 16], Action::Spend(50))?;
        assert_eq!(
            s.advance(500, t + PERIOD * 3, [3; 16], Action::Spend(0))?
                .left,
            50
        );
        Ok(())
    }
    #[test]
    fn damaged_state_is_not_accepted() -> Result<()> {
        let mut blob = seal(b"test", true)?;
        assert_eq!(seal(&blob, false)?, b"test");
        let middle = blob.len() / 2;
        blob[middle] ^= 1;
        assert!(seal(&blob, false).is_err());
        Ok(())
    }
    #[test]
    #[ignore = "Usa una clave temporal del equipo y requiere administrador"]
    fn concurrent_machine_registry() -> Result<()> {
        let path: Vec<u16> = format!(
            "SOFTWARE\\GestorMediaQuotaTest-{}-{}\0",
            std::process::id(),
            tick()
        )
        .encode_utf16()
        .collect();
        assert!(Key::open(HKEY_LOCAL_MACHINE, path.as_ptr(), false, 0).is_err());
        let first = Key::open(HKEY_LOCAL_MACHINE, path.as_ptr(), true, 0)?;
        struct Cleanup(Vec<u16>);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                assert_eq!(
                    unsafe {
                        RegDeleteKeyExW(HKEY_LOCAL_MACHINE, self.0.as_ptr(), KEY_WOW64_64KEY, 0)
                    },
                    ERROR_SUCCESS
                );
            }
        }
        let _cleanup = Cleanup(path.clone());
        assert_eq!(first.update(Action::Spend(49))?.left, 1);
        drop(first);
        let mut tasks = vec![];
        for _ in 0..4 {
            let name = path.clone();
            tasks.push(std::thread::spawn(move || {
                let _lock = lock().unwrap();
                let k = Key::open(HKEY_LOCAL_MACHINE, name.as_ptr(), true, 0).unwrap();
                k.update(Action::Spend(1)).is_ok()
            }));
        }
        assert_eq!(
            tasks
                .into_iter()
                .map(|t| t.join().unwrap() as usize)
                .sum::<usize>(),
            1
        );
        let again = Key::open(HKEY_LOCAL_MACHINE, path.as_ptr(), true, 0)?;
        assert_eq!(again.update(Action::Spend(0))?.left, 0);
        again.activation(|a| {
            a.file = vec![1, 2, 3];
            Ok(())
        })?;
        Key::open(HKEY_LOCAL_MACHINE, path.as_ptr(), false, 0)?.activation(|a| {
            assert_eq!(a.file, [1, 2, 3]);
            Ok(())
        })?;
        assert_eq!(again.update(Action::Return(0, 3))?.left, 3);
        ok(unsafe { RegDeleteValueW(again.0, w!("Budget")) })?;
        drop(again);
        assert!(Key::open(HKEY_LOCAL_MACHINE, path.as_ptr(), true, 0)?
            .read()
            .is_err());
        Ok(())
    }
}

#[derive(Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Activation {
    pub file: Vec<u8>,
    pub last_date: String,
}
impl Key {
    fn activation<T>(&self, change: impl FnOnce(&mut Activation) -> Result<T>) -> Result<T> {
        let mut bytes = [0u8; 4096];
        let mut len = bytes.len() as u32;
        let status = unsafe {
            RegGetValueW(
                self.0,
                null(),
                w!("Activation"),
                RRF_RT_REG_BINARY,
                null_mut(),
                bytes.as_mut_ptr().cast(),
                &mut len,
            )
        };
        let mut current: Activation = match status {
            ERROR_FILE_NOT_FOUND => Activation::default(),
            ERROR_SUCCESS => seal(&bytes[..len as usize], false)
                .ok()
                .and_then(|data| serde_json::from_slice(&data).ok())
                .unwrap_or_default(),
            _ => return Err("No se pudo consultar la licencia compartida.".into()),
        };
        let original = current.clone();
        let result = change(&mut current)?;
        if current != original {
            let blob = seal(&serde_json::to_vec(&current)?, true)?;
            ok(unsafe {
                RegSetValueExW(
                    self.0,
                    w!("Activation"),
                    0,
                    REG_BINARY,
                    blob.as_ptr(),
                    blob.len().try_into()?,
                )
            })?;
        }
        Ok(result)
    }
}
pub fn activation<T>(
    legacy: usize,
    change: impl FnOnce(&mut Activation) -> Result<T>,
) -> Result<T> {
    #[cfg(test)]
    {
        let _ = legacy;
        thread_local! {static SHARED:std::cell::RefCell<Activation>=Default::default();}
        SHARED.with(|s| change(&mut s.borrow_mut()))
    }
    #[cfg(not(test))]
    {
        let _guard = lock()?;
        Key::open(HKEY_LOCAL_MACHINE, KEY, true, legacy)?.activation(change)
    }
}
