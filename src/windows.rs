//! Windows backend: std-only Win32 FFI, no crates.
//!
//! Reads/writes UEFI variables with `Get/SetFirmwareEnvironmentVariableW`
//! (kernel32). Writing requires the `SE_SYSTEM_ENVIRONMENT` privilege, which
//! only an elevated process has, so the tray relaunches itself with
//! `runas` if needed. `BootNext` is a single little-endian UINT16 with no
//! attributes prefix through this API.
//!
//! NOTE: this module is `cfg(windows)` only; it is type-checked with
//! `cargo check --target x86_64-pc-windows-gnu` but cannot run on Linux.

use std::os::raw::{c_uchar, c_void};

type c_wchar = u16; // Windows wide char; std::os::raw has no c_wchar on Windows targets
use std::ptr;

use crate::backend::Backend;
use crate::efi::{self, BootEntry};

/// EFI_GLOBAL_VARIABLE_GUID, in the braced form `Get/SetFirmwareEnvironmentVariableW`
/// require: MS docs specify "{ xxxxxxxx-... }"; the bare form fails lookups, which
/// made every Windows `list_entries` come back empty. (Linux never uses this: it
/// uses the lowercase unbraced form as an efivars filename suffix.)
const EFI_GLOBAL_GUID: &str = "{8BE4DF61-93CA-11D2-AA0D-00E098032B8C}";

type BOOL = i32;
type DWORD = u32;
type HANDLE = *mut c_void;
type HMODULE = *mut c_void;

const TRUE: BOOL = 1;
const ERROR_MORE_DATA: DWORD = 234;

#[repr(C)]
struct LUID {
    low_part: u32,
    high_part: i32,
}

#[repr(C)]
struct TOKEN_PRIVILEGE {
    luid: LUID,
    attributes: DWORD,
}

#[repr(C)]
struct TOKEN_PRIVILEGES {
    privilege_count: u32,
    privileges: [TOKEN_PRIVILEGE; 1],
}

extern "system" {
    fn GetFirmwareEnvironmentVariableW(
        lp_name: *const c_wchar,
        lp_guid: *const c_wchar,
        p_buffer: *mut c_uchar,
        n_size: DWORD,
    ) -> DWORD;
    fn SetFirmwareEnvironmentVariableW(
        lp_name: *const c_wchar,
        lp_guid: *const c_wchar,
        p_value: *const c_uchar,
        n_size: DWORD,
        dw_attributes: DWORD,
    ) -> BOOL;
    fn GetLastError() -> DWORD;
    fn GetCurrentProcess() -> HANDLE;
    fn OpenProcessToken(h_process: HANDLE, dw_desired_access: DWORD, ph_token: *mut HANDLE) -> BOOL;
    fn LookupPrivilegeValueW(
        lp_system_name: *const c_wchar,
        lp_name: *const c_wchar,
        lp_luid: *mut LUID,
    ) -> BOOL;
    fn AdjustTokenPrivileges(
        h_token: HANDLE,
        disable_all: BOOL,
        tk_privileges: *const TOKEN_PRIVILEGES,
        cb_prev_privileges: DWORD,
        prev_privileges: *mut c_void,
        return_length: *mut DWORD,
    ) -> BOOL;
    fn CloseHandle(h_object: HANDLE) -> BOOL;
    fn InitiateSystemShutdownW(
        lp_machine_name: *const c_wchar,
        lp_message: *const c_wchar,
        dw_timeout: DWORD,
        b_force: BOOL,
        dw_reason: DWORD,
    ) -> BOOL;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Enable `SE_SYSTEM_ENVIRONMENT` in the current process token.
/// Returns false if the process is not elevated enough to hold it.
pub fn enable_system_environment_privilege() -> bool {
    let mut token: HANDLE = ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), 0x0008 | 0x0020, &mut token) } == 0 {
        return false;
    }
    let ok = (|| {
        for name in ["SeSystemEnvironmentPrivilege"] {
            let mut luid = LUID {
                low_part: 0,
                high_part: 0,
            };
            if unsafe { LookupPrivilegeValueW(ptr::null(), wide(name).as_ptr(), &mut luid) } == 0 {
                continue;
            }
            let tkp = TOKEN_PRIVILEGES {
                privilege_count: 1,
                privileges: [TOKEN_PRIVILEGE {
                    luid,
                    attributes: 2, // SE_PRIVILEGE_ENABLED
                }],
            };
            let _ = unsafe {
                AdjustTokenPrivileges(token, 0, &tkp, 0, ptr::null_mut(), ptr::null_mut())
            };
            // AdjustTokenPrivileges returns non-zero even on partial
            // failure; GetLastError() == ERROR_SUCCESS means it took.
            if unsafe { GetLastError() } == 0 {
                return true;
            }
        }
        false
    })();
    unsafe { CloseHandle(token) };
    ok
}

fn get_var(name: &str) -> Result<Vec<u8>, String> {
    // Reading firmware variables requires SE_SYSTEM_ENVIRONMENT too, not just
    // writing. Enabling is idempotent and harmless if the token lacks it.
    let _ = enable_system_environment_privilege();
    let name_w = wide(name);
    let guid_w = wide(EFI_GLOBAL_GUID);
    let mut buf = vec![0u8; 1024];
    let mut n = unsafe {
        GetFirmwareEnvironmentVariableW(name_w.as_ptr(), guid_w.as_ptr(), buf.as_mut_ptr(), buf.len() as DWORD)
    };
    if n == 0 && unsafe { GetLastError() } == ERROR_MORE_DATA {
        buf = vec![0u8; 32 * 1024];
        n = unsafe {
            GetFirmwareEnvironmentVariableW(name_w.as_ptr(), guid_w.as_ptr(), buf.as_mut_ptr(), buf.len() as DWORD)
        };
    }
    if n == 0 {
        return Err(format!(
            "GetFirmwareEnvironmentVariableW({name}) failed, Win32 error {}",
            unsafe { GetLastError() }
        ));
    }
    buf.truncate(n as usize);
    Ok(buf)
}

fn set_var(name: &str, value: &[u8]) -> Result<(), String> {
    if !enable_system_environment_privilege() {
        return Err(
            "cannot enable SE_SYSTEM_ENVIRONMENT privilege: run as administrator".into(),
        );
    }
    let name_w = wide(name);
    let guid_w = wide(EFI_GLOBAL_GUID);
    let ok = unsafe {
        SetFirmwareEnvironmentVariableW(
            name_w.as_ptr(),
            guid_w.as_ptr(),
            value.as_ptr(),
            value.len() as DWORD,
            // EFI_VARIABLE_NON_VOLATILE | EFI_VARIABLE_BOOTSERVICE_ACCESS
            // | EFI_VARIABLE_RUNTIME_ACCESS. Without NV the variable is
            // volatile and is lost at shutdown, so BootNext never takes
            // effect and the firmware falls back to BootOrder. (This
            // parameter was previously missing from the FFI declaration,
            // so the kernel read garbage attributes off the stack.)
            0x7,
        )
    };
    if ok != 0 {
        Ok(())
    } else {
        Err(format!(
            "SetFirmwareEnvironmentVariableW({name}) failed, Win32 error {}",
            unsafe { GetLastError() }
        ))
    }
}

pub struct WindowsBackend;

impl Backend for WindowsBackend {
    fn list_entries() -> Result<Vec<BootEntry>, String> {
        let order = efi::parse_boot_order(&get_var("BootOrder").map_err(|e| {
            format!("not a UEFI system (or not elevated): {e}")
        })?);
        let mut by_id = Vec::new();
        for id in &order {
            if let Ok(data) = get_var(&format!("Boot{}", efi::format_id(*id))) {
                if let Ok(mut e) = efi::parse_load_option(&data) {
                    e.id = *id;
                    by_id.push(e);
                }
            }
        }
        Ok(efi::filter_os_entries(&order, &by_id))
    }

    fn current_boot() -> Option<u16> {
        get_var("BootCurrent").ok().and_then(|d| efi::parse_single_id(&d))
    }

    fn set_boot_next(id: u16) -> Result<(), String> {
        // Validate first, same as the Linux helper: never arm a dead id.
        get_var(&format!("Boot{}", efi::format_id(id)))
            .map_err(|e| format!("refusing to arm BootNext: {e}"))?;
        set_var("BootNext", &efi::encode_boot_next_raw(id))
    }

    fn reboot() -> Result<(), String> {
        let ok = unsafe {
            InitiateSystemShutdownW(ptr::null(), ptr::null(), 5, TRUE, 0)
        };
        if ok != 0 {
            return Ok(());
        }
        // Fallback: shutdown.exe
        std::process::Command::new("shutdown")
            .args(["/r", "/t", "5", "/f"])
            .status()
            .map_err(|e| format!("InitiateSystemShutdownW and shutdown.exe both failed: {e}"))?;
        Ok(())
    }

    fn run_tray() -> Result<(), String> {
        crate::tray_windows::run()
    }
}
