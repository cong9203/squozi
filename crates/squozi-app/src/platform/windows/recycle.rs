//! Safe Windows Recycle Bin deletion via COM `IFileOperation` (`windows = "0.62.2"`).
//!
//! Safety guarantees:
//! - Runs on a dedicated short-lived STA (`COINIT_APARTMENTTHREADED`) thread so `rayon`
//!   worker threads never collide with COM apartment state.
//! - Drops all COM interfaces (`IFileOperation`, `IShellItem`) inside an inner scope BEFORE
//!   calling `CoUninitialize()`, and only calls `CoUninitialize()` when `CoInitializeEx`
//!   succeeded (`S_OK` / `S_FALSE`).
//! - Uses `FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT`
//!   so Windows NEVER shows popups and NEVER permanently deletes files if Recycle Bin is
//!   unavailable.
//! - Verifies `GetAnyOperationsAborted() == false` and `!clean_path.exists()` before returning `Ok(())`.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use squozi_core::CoreError;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOFX_RECYCLEONDELETE,
    FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName,
};
use windows::core::PCWSTR;

use crate::workers::batch::strip_verbatim_prefix;

/// Moves `path` to the Windows Recycle Bin silently using COM `IFileOperation`.
///
/// If the Recycle Bin is unavailable (e.g., network share) or the OS aborts the operation,
/// returns `Err(CoreError::Io(...))` so the batch engine aborts the overwrite and preserves
/// the original file untouched.
pub fn recycle_file_to_bin(path: &Path) -> Result<(), CoreError> {
    let clean_path = strip_verbatim_prefix(path);
    if !clean_path.exists() {
        return Err(CoreError::Io(format!(
            "cannot recycle missing file: {}",
            clean_path.display()
        )));
    }

    let handle = std::thread::Builder::new()
        .name("squozi-com-recycle".to_string())
        .spawn(move || recycle_on_sta_thread(&clean_path))
        .map_err(|err| CoreError::Io(format!("failed to spawn COM recycle thread: {err}")))?;

    handle
        .join()
        .map_err(|_| CoreError::Io("COM recycle thread panicked".to_string()))?
}

fn to_wide_null(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(std::iter::once(0)).collect()
}

fn recycle_on_sta_thread(clean_path: &Path) -> Result<(), CoreError> {
    let wide_path = to_wide_null(clean_path.as_os_str());

    // Initialize STA apartment; only call CoUninitialize if CoInitializeEx returned S_OK / S_FALSE.
    let init_hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let co_init_ok = init_hr.is_ok();
    if !co_init_ok {
        return Err(CoreError::Io(format!(
            "COM STA initialization failed (HRESULT 0x{:08X})",
            init_hr.0 as u32
        )));
    }

    // Inner scope guarantees every COM interface (`IShellItem`, `IFileOperation`) is dropped
    // BEFORE `CoUninitialize()` executes.
    let op_result: Result<(), CoreError> = (|| {
        let shell_item: IShellItem =
            unsafe { SHCreateItemFromParsingName(PCWSTR(wide_path.as_ptr()), None) }.map_err(
                |err| {
                    CoreError::Io(format!(
                        "SHCreateItemFromParsingName failed for {}: {err}",
                        clean_path.display()
                    ))
                },
            )?;

        let file_op: IFileOperation = unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL) }
            .map_err(|err| {
                CoreError::Io(format!("CoCreateInstance(IFileOperation) failed: {err}"))
            })?;

        let flags =
            FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT;
        unsafe { file_op.SetOperationFlags(flags) }.map_err(|err| {
            CoreError::Io(format!("IFileOperation::SetOperationFlags failed: {err}"))
        })?;

        unsafe { file_op.DeleteItem(&shell_item, None) }
            .map_err(|err| CoreError::Io(format!("IFileOperation::DeleteItem failed: {err}")))?;

        unsafe { file_op.PerformOperations() }.map_err(|err| {
            CoreError::Io(format!("IFileOperation::PerformOperations failed: {err}"))
        })?;

        let aborted = unsafe { file_op.GetAnyOperationsAborted() }.map_err(|err| {
            CoreError::Io(format!(
                "IFileOperation::GetAnyOperationsAborted failed: {err}"
            ))
        })?;
        if aborted.as_bool() {
            return Err(CoreError::Io(
                "Windows Recycle Bin operation was aborted by the OS".to_string(),
            ));
        }

        Ok(())
    })();

    unsafe { CoUninitialize() };

    op_result?;

    if clean_path.exists() {
        return Err(CoreError::Io(format!(
            "file still exists after Recycle Bin operation: {}",
            clean_path.display()
        )));
    }

    Ok(())
}
