use std::path::PathBuf;
use windows::{
    core::{implement, HSTRING},
    Win32::{System::Com::*, UI::Shell::*},
};
#[implement(IFileOperationProgressSink)]
struct Guard {
    path: PathBuf,
    stamp: String,
}
#[allow(unused_variables)]
impl IFileOperationProgressSink_Impl for Guard_Impl {
    fn StartOperations(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn FinishOperations(&self, hrresult: windows_core::HRESULT) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreRenameItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<IShellItem>,
        psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostRenameItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<IShellItem>,
        psznewname: &windows_core::PCWSTR,
        hrrename: windows_core::HRESULT,
        psinewlycreated: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreMoveItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<IShellItem>,
        psidestinationfolder: windows_core::Ref<IShellItem>,
        psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostMoveItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<IShellItem>,
        psidestinationfolder: windows_core::Ref<IShellItem>,
        psznewname: &windows_core::PCWSTR,
        hrmove: windows_core::HRESULT,
        psinewlycreated: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreCopyItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<IShellItem>,
        psidestinationfolder: windows_core::Ref<IShellItem>,
        psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostCopyItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<IShellItem>,
        psidestinationfolder: windows_core::Ref<IShellItem>,
        psznewname: &windows_core::PCWSTR,
        hrcopy: windows_core::HRESULT,
        psinewlycreated: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreDeleteItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        if dwflags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0 as u32 == 0
            || gestormedia_core::history::signature(&self.path)
                .ok()
                .as_ref()
                != Some(&self.stamp)
        {
            return Err(windows::Win32::Foundation::E_ABORT.into());
        }
        Ok(())
    }
    fn PostDeleteItem(
        &self,
        dwflags: u32,
        psiitem: windows_core::Ref<IShellItem>,
        hrdelete: windows_core::HRESULT,
        psinewlycreated: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PreNewItem(
        &self,
        dwflags: u32,
        psidestinationfolder: windows_core::Ref<IShellItem>,
        psznewname: &windows_core::PCWSTR,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn PostNewItem(
        &self,
        dwflags: u32,
        psidestinationfolder: windows_core::Ref<IShellItem>,
        psznewname: &windows_core::PCWSTR,
        psztemplatename: &windows_core::PCWSTR,
        dwfileattributes: u32,
        hrnew: windows_core::HRESULT,
        psinewitem: windows_core::Ref<IShellItem>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
    fn UpdateProgress(&self, iworktotal: u32, iworksofar: u32) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResetTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn PauseTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
    fn ResumeTimer(&self) -> windows_core::Result<()> {
        Ok(())
    }
}
pub fn recycle(
    path: &std::path::Path,
    stamp: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let path = path.to_path_buf();
    let stamp = stamp.to_owned();
    std::thread::spawn(
        move || -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
            struct Apartment;
            impl Drop for Apartment {
                fn drop(&mut self) {
                    unsafe { CoUninitialize() }
                }
            }
            // Shell operations need their own STA. Keep the callback alive until the operation returns.
            unsafe {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
                let _apt = Apartment;
                let op: IFileOperation =
                    CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
                let item: IShellItem =
                    SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
                let guard: IFileOperationProgressSink = Guard {
                    path: path.clone(),
                    stamp,
                }
                .into();
                op.SetOperationFlags(
                    FOFX_RECYCLEONDELETE
                        | FOF_ALLOWUNDO
                        | FOFX_EARLYFAILURE
                        | FOF_NOERRORUI
                        | FOF_SILENT,
                )?;
                op.DeleteItem(&item, &guard)?;
                op.PerformOperations()?;
                if op.GetAnyOperationsAborted()?.as_bool() || path.try_exists()? {
                    return Err("Windows no pudo reciclar el archivo. Usa cuarentena.".into());
                }
            }
            Ok(())
        },
    )
    .join()
    .map_err(|_| "Error de Papelera")?
}
