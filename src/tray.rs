use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, GetSystemMetrics, LoadIconW,
    LoadImageW, PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, IDI_APPLICATION,
    IMAGE_ICON, LR_SHARED, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SM_CXSMICON,
    SM_CYSMICON, SW_SHOWNORMAL, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON,
    WM_APP, WM_NULL,
};

use crate::gdi::wide;

pub const WM_TRAY: u32 = WM_APP + 1;
pub const TRAY_ID: u32 = 1;

pub const IDM_CAPTURE: u32 = 1001;
pub const IDM_PIN: u32 = 1002;
pub const IDM_OPEN_DIR: u32 = 1003;
pub const IDM_CLOSE_PINS: u32 = 1004;
pub const IDM_EXIT: u32 = 1005;
pub const IDM_AUTOSTART: u32 = 1006;

fn make_nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_ID;
    nid
}

fn load_tray_icon() -> HICON {
    unsafe {
        let cx = GetSystemMetrics(SM_CXSMICON);
        let cy = GetSystemMetrics(SM_CYSMICON);
        let icon = LoadImageW(
            crate::hinstance(),
            1 as *const u16,
            IMAGE_ICON,
            cx,
            cy,
            LR_SHARED,
        ) as HICON;
        if !icon.is_null() {
            icon
        } else {
            LoadIconW(null_mut(), IDI_APPLICATION)
        }
    }
}

pub fn add(hwnd: HWND) {
    let mut nid = make_nid(hwnd);
    nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = load_tray_icon();
    let tip = wide("Printshot — F1 capturar, F3 pegar");
    let copy_len = tip.len().min(nid.szTip.len());
    nid.szTip[..copy_len].copy_from_slice(&tip[..copy_len]);
    if !nid.szTip.is_empty() {
        let last = nid.szTip.len() - 1;
        nid.szTip[last] = 0;
    }
    unsafe {
        Shell_NotifyIconW(NIM_ADD, &nid);
    }
}

pub fn remove(hwnd: HWND) {
    let nid = make_nid(hwnd);
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}

pub fn show_menu(hwnd: HWND) -> u32 {
    unsafe {
        let hmenu = CreatePopupMenu();
        if hmenu.is_null() {
            return 0;
        }
        let s_cap = wide("Capturar (F1)");
        let s_pin = wide("Pegar imagen (F3)");
        let s_dir = wide("Abrir carpeta de capturas");
        let s_autostart = wide("Iniciar con Windows");
        let s_close_pins = wide("Cerrar todas las imágenes pegadas");
        let s_exit = wide("Salir");

        let auto_flags = MF_STRING
            | if crate::autostart::is_enabled() {
                MF_CHECKED
            } else {
                MF_UNCHECKED
            };

        AppendMenuW(hmenu, MF_STRING, IDM_CAPTURE as usize, s_cap.as_ptr());
        AppendMenuW(hmenu, MF_STRING, IDM_PIN as usize, s_pin.as_ptr());
        AppendMenuW(hmenu, MF_STRING, IDM_OPEN_DIR as usize, s_dir.as_ptr());
        AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
        AppendMenuW(hmenu, auto_flags, IDM_AUTOSTART as usize, s_autostart.as_ptr());
        AppendMenuW(
            hmenu,
            MF_STRING,
            IDM_CLOSE_PINS as usize,
            s_close_pins.as_ptr(),
        );
        AppendMenuW(hmenu, MF_SEPARATOR, 0, null());
        AppendMenuW(hmenu, MF_STRING, IDM_EXIT as usize, s_exit.as_ptr());

        let mut pt: POINT = std::mem::zeroed();
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_RIGHTALIGN | TPM_BOTTOMALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(hmenu);
        PostMessageW(hwnd, WM_NULL, 0, 0);
        cmd as u32
    }
}

pub fn open_captures_folder() {
    match crate::save::captures_dir() {
        Ok(dir) => {
            let op = wide("open");
            let path_w = wide(&dir.to_string_lossy());
            unsafe {
                ShellExecuteW(
                    null_mut(),
                    op.as_ptr(),
                    path_w.as_ptr(),
                    null(),
                    null(),
                    SW_SHOWNORMAL,
                );
            }
        }
        Err(e) => {
            eprintln!("Error abriendo carpeta de capturas: {e}");
        }
    }
}
