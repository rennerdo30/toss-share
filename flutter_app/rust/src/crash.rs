//! Records crashes of native code on Windows, where they leave no other trace
//! for the user. Only the place is written, never memory contents.

use std::ffi::c_void;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::HMODULE;
use windows_sys::Win32::System::Diagnostics::Debug::{
    EXCEPTION_POINTERS, SetUnhandledExceptionFilter,
};
use windows_sys::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows_sys::Win32::System::SystemInformation::GetSystemTime;

const FILE_NAME: &str = "crash.log";
const MAX_PATH_LENGTH: usize = 1024;
/// Lets Windows write its own report as well.
const EXCEPTION_CONTINUE_SEARCH: i32 = 0;

static FILE: OnceLock<PathBuf> = OnceLock::new();

pub fn install(directory: &Path) {
    if FILE.set(directory.join(FILE_NAME)).is_ok() {
        // SAFETY: the handler is a plain function that lives forever.
        unsafe { SetUnhandledExceptionFilter(Some(record)) };
    }
}

unsafe extern "system" fn record(info: *const EXCEPTION_POINTERS) -> i32 {
    // SAFETY: Windows passes pointers that are valid during this call.
    let exception = unsafe { info.as_ref().and_then(|info| info.ExceptionRecord.as_ref()) };
    if let (Some(path), Some(exception)) = (FILE.get(), exception)
        && let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path)
    {
        // Nothing can be done about a failure while crashing.
        let _ = writeln!(
            file,
            "{} crash {:#010x} at {}",
            now(),
            exception.ExceptionCode,
            location(exception.ExceptionAddress)
        );
    }
    EXCEPTION_CONTINUE_SEARCH
}

/// UTC, in the format of the other log files.
fn now() -> String {
    // SAFETY: only writes the given value, for which zeros are valid.
    let time = unsafe {
        let mut time = std::mem::zeroed();
        GetSystemTime(&mut time);
        time
    };
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        time.wYear, time.wMonth, time.wDay, time.wHour, time.wMinute, time.wSecond
    )
}

/// File name of the module and the offset in it, which is what debug symbols
/// are looked up with. The folder could contain the name of the user.
fn location(address: *const c_void) -> String {
    let mut module: HMODULE = null_mut();
    let mut path = [0u16; MAX_PATH_LENGTH];
    // SAFETY: the address is only compared, and the buffer is as long as stated.
    let length = unsafe {
        let flags =
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        if GetModuleHandleExW(flags, address.cast(), &mut module) == 0 {
            return "unknown module".into();
        }
        GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) as usize
    };
    let path = String::from_utf16_lossy(&path[..length]);
    let name = path.rsplit('\\').next().unwrap_or_default();
    format!("{name}+{:#x}", address as usize - module as usize)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_name_the_module_without_its_folder() {
        let text = location(location as *const c_void);
        let (name, offset) = text.split_once("+0x").expect("module and offset");
        assert!(name.ends_with(".exe"), "{text}");
        assert!(!name.contains('\\'), "{text}");
        assert!(usize::from_str_radix(offset, 16).is_ok(), "{text}");
    }

    #[test]
    fn addresses_outside_of_modules_are_accepted() {
        assert_eq!(location(null_mut()), "unknown module");
    }
}
