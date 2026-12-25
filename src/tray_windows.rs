//! Windows tray: std-only Win32 `Shell_NotifyIcon` + `TrackPopupMenu`.
//!
//! No crates, no resources file: the icon is `IDI_APPLICATION` and the
//! hidden message-only window is created with `RegisterClassW`.
//! `cfg(windows)` only — type-checked via
//! `cargo check --target x86_64-pc-windows-gnu`, cannot run on Linux.

use std::os::raw::c_void;

type c_wchar = u16; // Windows wide char; std::os::raw has no c_wchar on Windows targets
use std::ptr;

use crate::backend::Backend;
use crate::efi::disambiguate;

type BOOL = i32;
type DWORD = u32;
type WPARAM = usize;
type LPARAM = isize;
type LRESULT = isize;
type HWND = *mut c_void;
type HICON = *mut c_void;
type HINSTANCE = *mut c_void;
type HMENU = *mut c_void;
type HCURSOR = *mut c_void;
type HBRUSH = *mut c_void;
type HMODULE = *mut c_void;

type WNDPROC = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;

const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
const MF_DISABLED: u32 = 0x1;
const MF_GRAYED: u32 = 0x2;
const WM_DESTROY: u32 = 0x0002;
const WM_TRAYICON: u32 = 0x8001;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONUP: u32 = 0x0205;
const WM_USER: u32 = 0x8000;

const NIM_ADD: u32 = 0;
const NIM_DELETE: u32 = 2;
const NIF_MESSAGE: u32 = 0x1;
const NIF_ICON: u32 = 0x2;
const NIF_TIP: u32 = 0x4;

const MF_STRING: u32 = 0x0;
const MF_SEPARATOR: u32 = 0x800;
const TPM_BOTTOMALIGN: u32 = 0x20;
const TPM_RETURNCMD: u32 = 0x0100;

const IDI_APPLICATION: i32 = 32512;
const IMAGE_ICON: u32 = 1;
const LR_DEFAULTCOLOR: u32 = 0;
const LR_SHARED: u32 = 0x8000;
const SW_SHOWNORMAL: i32 = 1;
const MB_OK: u32 = 0x0;
const MB_ICONERROR: u32 = 0x10;
const WS_POPUP: u32 = 0x8000_0000;
const QUIT_ID: i32 = 0x1000;

#[repr(C)]
struct POINT {
    x: i32,
    y: i32,
}

#[repr(C)]
struct MSG {
    hwnd: HWND,
    message: u32,
    w_param: WPARAM,
    l_param: LPARAM,
    time: u32,
    pt: POINT,
}

#[repr(C)]
struct WNDCLASSW {
    style: u32,
    lpfn_wnd_proc: WNDPROC,
    cb_cls_extra: i32,
    cb_wnd_extra: i32,
    h_instance: HINSTANCE,
    h_icon: HICON,
    h_cursor: HCURSOR,
    h_br_background: HBRUSH,
    lpsz_menu_name: *const c_wchar,
    lpsz_class_name: *const c_wchar,
}

#[repr(C)]
struct NOTIFYICONDATAW {
    cb_size: u32,
    h_wnd: HWND,
    u_id: u32,
    u_flags: u32,
    u_callback_message: u32,
    h_icon: HICON,
    sz_tip: [c_wchar; 128],
    dw_state: u32,
    dw_state_mask: u32,
    sz_info: [c_wchar; 256],
    u_version: u32,
    sz_info_title: [c_wchar; 64],
    dw_info_flags: u32,
}

#[repr(C)]
struct RECT {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

extern "system" {
    fn RegisterClassW(lp_wnd_class: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(
        dw_ex_style: u32,
        lp_class_name: *const c_wchar,
        lp_window_name: *const c_wchar,
        dw_style: u32,
        x: i32,
        y: i32,
        n_width: i32,
        n_height: i32,
        h_wnd_parent: HWND,
        h_menu: HMENU,
        h_instance: HINSTANCE,
        lp_param: *const c_void,
    ) -> HWND;
    fn DestroyWindow(h_wnd: HWND) -> BOOL;
    fn PostQuitMessage(n_exit_code: i32);
    fn GetMessageW(lp_msg: *mut MSG, h_wnd: HWND, w_msg_filter_min: u32, w_msg_filter_max: u32) -> i32;
    fn TranslateMessage(lp_msg: *const MSG) -> BOOL;
    fn DispatchMessageW(lp_msg: *const MSG) -> LRESULT;
    fn LoadIconW(h_instance: HINSTANCE, lp_icon_name: *const c_void) -> HICON;
    fn LoadImageW(
        h_instance: HINSTANCE,
        lp_image_name: *const c_void,
        u_type: u32,
        cx_desired: i32,
        cy_desired: i32,
        fu_load: u32,
    ) -> HICON;
    fn Shell_NotifyIconW(dw_message: u32, lp_data: *mut NOTIFYICONDATAW) -> BOOL;
    fn ShellExecuteW(
        h_wnd: HWND,
        lp_operation: *const c_wchar,
        lp_file: *const c_wchar,
        lp_parameters: *const c_wchar,
        lp_directory: *const c_wchar,
        n_show_cmd: i32,
    ) -> HINSTANCE;
    fn CreatePopupMenu() -> HMENU;
    fn AppendMenuW(h_menu: HMENU, u_flags: u32, u_id_new_item: usize, lp_new_item: *const c_wchar) -> BOOL;
    fn TrackPopupMenu(
        h_menu: HMENU,
        u_flags: u32,
        x: i32,
        y: i32,
        n_id_last: i32,
        h_wnd: HWND,
        lprc: *const RECT,
    ) -> i32;
    fn SetForegroundWindow(h_wnd: HWND) -> BOOL;
    fn GetCursorPos(lp_point: *mut POINT) -> BOOL;
    fn MessageBoxW(
        h_parent: HWND,
        lp_text: *const c_wchar,
        lp_caption: *const c_wchar,
        u_type: u32,
    ) -> i32;
    fn DefWindowProcW(hwnd: HWND, msg: u32, w_param: WPARAM, l_param: LPARAM) -> LRESULT;
    fn GetModuleHandleW(lp_module_name: *const c_wchar) -> HMODULE;
    fn GetLastError() -> u32;
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

const TRAY_ID: u32 = 1;

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, _w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    match msg {
        WM_TRAYICON => {
            let event = (l_param & 0xFFFF) as u32;
            if event == WM_LBUTTONUP || event == WM_RBUTTONUP {
                show_menu(hwnd);
            }
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, _w_param, l_param) },
    }
}

fn show_menu(hwnd: HWND) {
    let entries = match crate::windows::WindowsBackend::list_entries() {
        Ok(e) => e,
        Err(err) => {
            diag_log(&format!("list_entries failed: {err}"));
            let menu = unsafe { CreatePopupMenu() };
            if !menu.is_null() {
                let label = wide(&format!("Error: {}", err.lines().next().unwrap_or(&err)));
                unsafe { AppendMenuW(menu, MF_STRING | MF_DISABLED | MF_GRAYED, 0, label.as_ptr()) };
                unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null()) };
                let quit = wide("Quit");
                unsafe { AppendMenuW(menu, MF_STRING, QUIT_ID as usize, quit.as_ptr()) };
                unsafe {
                    SetForegroundWindow(hwnd);
                    let mut pt = POINT { x: 0, y: 0 };
                    GetCursorPos(&mut pt);
                    let rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                    let cmd = TrackPopupMenu(menu, TPM_BOTTOMALIGN | TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, &rect);
                    if cmd == QUIT_ID {
                        let mut nid = nid_for(hwnd);
                        Shell_NotifyIconW(NIM_DELETE, &mut nid);
                        DestroyWindow(hwnd);
                    }
                }
            }
            return;
        }
    };
    diag_log(&format!("menu opened: {} entries", entries.len()));
    let current = crate::windows::WindowsBackend::current_boot();
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return;
    }
    let labels = disambiguate(&entries);
    if entries.is_empty() {
        let label = wide("No OS entries found");
        unsafe { AppendMenuW(menu, MF_STRING | MF_DISABLED | MF_GRAYED, 0, label.as_ptr()) };
    }
    for (i, entry) in entries.iter().enumerate() {
        let mark = if current == Some(entry.id) { "✓ " } else { "" };
        let label = wide(&format!("{}{}", mark, labels[i]));
        unsafe { AppendMenuW(menu, MF_STRING, (i + 1) as usize, label.as_ptr()) };
    }
    unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, ptr::null()) };
    let quit = wide("Quit");
    unsafe { AppendMenuW(menu, MF_STRING, QUIT_ID as usize, quit.as_ptr()) };
    unsafe {
        SetForegroundWindow(hwnd);
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        let cmd = TrackPopupMenu(menu, TPM_BOTTOMALIGN | TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, &rect);
        match cmd {
            QUIT_ID => {
                let mut nid = nid_for(hwnd);
                Shell_NotifyIconW(NIM_DELETE, &mut nid);
                DestroyWindow(hwnd);
            }
            1..=i32::MAX if (cmd as usize) <= entries.len() => {
                reboot_to(entries[cmd as usize - 1].id);
            }
            _ => {}
        }
    }
}

fn nid_for(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cb_size: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        h_wnd: hwnd,
        u_id: TRAY_ID,
        u_flags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        u_callback_message: WM_TRAYICON,
        h_icon: load_app_icon().unwrap_or(ptr::null_mut()),
        sz_tip: [0; 128],
        dw_state: 0,
        dw_state_mask: 0,
        sz_info: [0; 256],
        u_version: 0,
        sz_info_title: [0; 64],
        dw_info_flags: 0,
    }
}

fn reboot_to(id: u16) {
    if let Err(e) = crate::windows::WindowsBackend::reboot_to(id, false, false) {
        let text = wide(&format!("boot-switcher: {e}"));
        let caption = wide("Boot switcher");
        unsafe { MessageBoxW(ptr::null_mut(), text.as_ptr(), caption.as_ptr(), MB_OK | MB_ICONERROR) };
    }
}

fn error_box(text: &str) {
    let t = wide(text);
    let c = wide("Boot switcher");
    unsafe { MessageBoxW(ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_OK | MB_ICONERROR) };
}

/// Best-effort diagnostic log next to the exe's data dir, so a Windows tray
/// failure reports *why* instead of just "no icon". Ignores all I/O errors.
fn diag_log(msg: &str) {
    let dir = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("TEMP"))
        .map(|d| std::path::PathBuf::from(d).join("boot-switcher"))
        .unwrap_or_else(|| std::env::temp_dir().join("boot-switcher"));
    let _ = std::fs::create_dir_all(&dir);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true).append(true).open(dir.join("debug.log"))
    {
        use std::io::Write;
        let _ = writeln!(f, "[{secs}] {msg}");
    }
}

/// Load the system application icon. `LoadImageW` on a system icon *requires*
/// LR_SHARED (MS docs) or it returns NULL, which left the tray icon-less.
/// Fall back to LoadIconW before giving up.
fn load_app_icon() -> Option<HICON> {
    unsafe {
        let h = LoadImageW(ptr::null_mut(), IDI_APPLICATION as *const c_void, IMAGE_ICON, 0, 0, LR_SHARED | LR_DEFAULTCOLOR);
        if !h.is_null() { return Some(h); }
        let h2 = LoadIconW(ptr::null_mut(), IDI_APPLICATION as *const c_void);
        if !h2.is_null() { Some(h2) } else { None }
    }
}

fn ensure_elevated() -> Result<(), String> {
    if crate::windows::enable_system_environment_privilege() {
        return Ok(());
    }
    if std::env::args().any(|a| a == "--elevated") {
        // UAC was accepted; show the tray even if the privilege probe
        // failed — reboot_to() re-checks and reports on pick.
        return Ok(());
    }
    // Relaunch elevated, then exit; the child owns the tray.
    let exe = std::env::current_exe().map_err(|e| format!("locating own executable: {e}"))?;
    let exe_w = wide(&exe.to_string_lossy());
    let op = wide("runas");
    let param = wide("--elevated");
    let rc = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            op.as_ptr(),
            exe_w.as_ptr(),
            param.as_ptr(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if (rc as isize) > 32 {
        std::process::exit(0);
    }
    Err(format!("relaunching as administrator failed (ShellExecuteW returned {})", rc as isize))
}

pub fn run() -> Result<(), String> {
    // A double-clicked exe has no console: stderr is invisible, so surface
    // every startup failure as a message box before returning it.
    if let Err(e) = run_impl() {
        error_box(&e);
        return Err(e);
    }
    Ok(())
}

fn run_impl() -> Result<(), String> {
    if let Err(e) = ensure_elevated() {
        return Err(format!("{e}\n\nBootNext writes require an administrator token."));
    }
    unsafe {
        let h_instance = GetModuleHandleW(ptr::null());
        let class_name = wide("BootSwitcherTrayWindow");
        let wc = WNDCLASSW {
            style: 0,
            lpfn_wnd_proc: wnd_proc,
            cb_cls_extra: 0,
            cb_wnd_extra: 0,
            h_instance,
            h_icon: ptr::null_mut(),
            h_cursor: ptr::null_mut(),
            h_br_background: ptr::null_mut(),
            lpsz_menu_name: ptr::null(),
            lpsz_class_name: class_name.as_ptr(),
        };
        if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err(format!("RegisterClassW failed, Win32 error {}", GetLastError()));
        }
        let title = wide("Boot switcher");
        let hwnd = CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            h_instance,
            ptr::null(),
        );
        if hwnd.is_null() {
            return Err(format!("CreateWindowExW failed, Win32 error {}", GetLastError()));
        }
        let mut nid = nid_for(hwnd);
        nid.sz_tip = {
            let mut tip = [0u16; 128];
            for (i, u) in "Reboot into…".encode_utf16().enumerate() {
                if i < tip.len() - 1 {
                    tip[i] = u;
                }
            }
            tip
        };
        if nid.h_icon.is_null() {
            return Err("could not load the tray icon (LoadImageW/LoadIconW both returned NULL)".into());
        }
        if unsafe { Shell_NotifyIconW(NIM_ADD, &mut nid) } == 0 {
            let err = unsafe { GetLastError() };
            return Err(format!("Shell_NotifyIcon(NIM_ADD) failed, Win32 error {err}"));
        }
        diag_log("tray started (NIM_ADD ok)");
        let mut msg = MSG {
            hwnd: ptr::null_mut(),
            message: 0,
            w_param: 0,
            l_param: 0,
            time: 0,
            pt: POINT { x: 0, y: 0 },
        };
        loop {
            let r = GetMessageW(&mut msg, ptr::null_mut(), 0, 0);
            if r <= 0 {
                break;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
