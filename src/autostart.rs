use std::path::Path;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};

use crate::gdi::wide;

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "Printshot";

/// Formats an executable path for the Windows Run registry key (quoted, without `\\?\` prefix).
pub fn format_run_value(exe_path: &Path) -> String {
    let raw = exe_path.to_string_lossy();
    let clean = raw.strip_prefix(r"\\?\").unwrap_or(&raw);
    format!("\"{clean}\"")
}

/// Returns whether Printshot is currently registered in HKCU Run.
pub fn is_enabled() -> bool {
    let subkey = wide(RUN_SUBKEY);
    let name = wide(VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            KEY_READ,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let mut val_type: u32 = 0;
        let mut size: u32 = 0;
        let status = RegQueryValueExW(
            hkey,
            name.as_ptr(),
            null(),
            &mut val_type,
            null_mut(),
            &mut size,
        );
        RegCloseKey(hkey);
        status == ERROR_SUCCESS && val_type == REG_SZ && size > 2
    }
}

/// Enables or disables starting the current executable with Windows (current user only).
pub fn set_enabled(enable: bool) -> Result<(), u32> {
    let subkey = wide(RUN_SUBKEY);
    let name = wide(VALUE_NAME);

    unsafe {
        let mut hkey: HKEY = null_mut();
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            0,
            null(),
            0,
            KEY_SET_VALUE,
            null(),
            &mut hkey,
            null_mut(),
        );
        if status != ERROR_SUCCESS {
            return Err(status);
        }

        let res = if enable {
            let exe = std::env::current_exe().map_err(|_| 1u32)?;
            let value = wide(&format_run_value(&exe));
            let byte_len = (value.len() * std::mem::size_of::<u16>()) as u32;
            let st = RegSetValueExW(
                hkey,
                name.as_ptr(),
                0,
                REG_SZ,
                value.as_ptr() as *const u8,
                byte_len,
            );
            if st == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(st)
            }
        } else {
            let st = RegDeleteValueW(hkey, name.as_ptr());
            if st == ERROR_SUCCESS || st == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                Err(st)
            }
        };

        RegCloseKey(hkey);
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn format_run_value_quotes_paths_and_strips_verbatim_prefix() {
        let p1 = PathBuf::from(r"C:\Users\Carles\AppData\Local\Printshot\printshot.exe");
        assert_eq!(
            format_run_value(&p1),
            r#""C:\Users\Carles\AppData\Local\Printshot\printshot.exe""#
        );

        let p2 = PathBuf::from(r"\\?\C:\Program Files\Printshot\printshot.exe");
        assert_eq!(
            format_run_value(&p2),
            r#""C:\Program Files\Printshot\printshot.exe""#
        );
    }
}
