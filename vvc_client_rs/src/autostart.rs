use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "VvcRemoteRust";

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

pub fn is_enabled() -> bool {
    let subkey = to_wide(RUN_KEY);
    let val_name = to_wide(VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != ERROR_SUCCESS
        {
            return false;
        }
        let mut data_len: u32 = 0;
        let status = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut data_len,
        );
        RegCloseKey(hkey);
        status == ERROR_SUCCESS && data_len > 0
    }
}

pub fn set_enabled(enable: bool) -> Result<(), String> {
    let subkey = to_wide(RUN_KEY);
    let val_name = to_wide(VALUE_NAME);
    unsafe {
        let mut hkey: HKEY = std::ptr::null_mut();
        let rc = RegOpenKeyExW(HKEY_CURRENT_USER, subkey.as_ptr(), 0, KEY_WRITE, &mut hkey);
        if rc != ERROR_SUCCESS {
            return Err(format!("Failed to open Run registry key (code {rc})"));
        }

        let res = if enable {
            let exe = std::env::current_exe()
                .map_err(|e| format!("Failed to get exe path: {e}"))?;
            let cmd = format!("\"{}\" --background", exe.display());
            let wide_cmd = to_wide(&cmd);
            let byte_len = (wide_cmd.len() * 2) as u32;
            let rc = RegSetValueExW(
                hkey,
                val_name.as_ptr(),
                0,
                REG_SZ,
                wide_cmd.as_ptr() as *const u8,
                byte_len,
            );
            if rc == ERROR_SUCCESS {
                Ok(())
            } else {
                Err(format!("Failed to set registry value (code {rc})"))
            }
        } else {
            let rc = RegDeleteValueW(hkey, val_name.as_ptr());
            if rc == ERROR_SUCCESS || rc == 2 {
                Ok(())
            } else {
                Err(format!("Failed to delete registry value (code {rc})"))
            }
        };

        RegCloseKey(hkey);
        res
    }
}
