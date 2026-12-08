#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod annotate;
mod autostart;
mod capture;
mod clip;
mod gdi;
mod gdip;
mod geom;
mod image;
mod overlay;
mod pin;
mod save;
mod snap;
mod toolbar;
mod tray;

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM,
};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_NOREPEAT, VK_F1, VK_F3,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer,
    MessageBoxW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetTimer,
    TranslateMessage, MB_ICONHAND, MB_ICONWARNING, MB_OK, MSG, WM_DESTROY, WM_HOTKEY,
    WM_LBUTTONDBLCLK, WM_RBUTTONUP, WM_TIMER, WNDCLASSEXW, WS_OVERLAPPED,
};

use crate::gdi::wide;
use crate::image::Image;

const MAIN_CLASS: &str = "PrintshotMain";
const HOTKEY_F1: i32 = 1;
const HOTKEY_F3: i32 = 2;
const TIMER_MENU_CAPTURE: usize = 1;

struct App {
    hinstance: *mut c_void,
    main_hwnd: HWND,
    overlay: Option<HWND>,
    pins: Vec<HWND>,
    last_capture: Option<Image>,
    msg_taskbar_created: u32,
}

impl Default for App {
    fn default() -> Self {
        Self {
            hinstance: null_mut(),
            main_hwnd: null_mut(),
            overlay: None,
            pins: Vec::new(),
            last_capture: None,
            msg_taskbar_created: 0,
        }
    }
}

thread_local! {
    static APP: RefCell<App> = RefCell::new(App::default());
}

pub fn hinstance() -> *mut c_void {
    APP.with(|a| a.borrow().hinstance)
}

pub fn has_overlay() -> bool {
    APP.with(|a| a.borrow().overlay.is_some())
}

pub fn get_overlay() -> Option<HWND> {
    APP.with(|a| a.borrow().overlay)
}

pub fn set_overlay(hwnd: Option<HWND>) {
    APP.with(|a| {
        if let Ok(mut app) = a.try_borrow_mut() {
            app.overlay = hwnd;
        } else {
            eprintln!("APP borrow conflict in set_overlay");
        }
    });
}

pub fn add_pin(hwnd: HWND) {
    APP.with(|a| {
        if let Ok(mut app) = a.try_borrow_mut() {
            app.pins.push(hwnd);
        } else {
            eprintln!("APP borrow conflict in add_pin");
        }
    });
}

pub fn remove_pin(hwnd: HWND) {
    APP.with(|a| {
        if let Ok(mut app) = a.try_borrow_mut() {
            app.pins.retain(|&h| h != hwnd);
        } else {
            eprintln!("APP borrow conflict in remove_pin");
        }
    });
}

pub fn set_last_capture(img: Image) {
    APP.with(|a| {
        if let Ok(mut app) = a.try_borrow_mut() {
            app.last_capture = Some(img);
        } else {
            eprintln!("APP borrow conflict in set_last_capture");
        }
    });
}

pub fn close_all_pins() {
    let hwnds: Vec<HWND> = APP.with(|a| a.borrow().pins.clone());
    for h in hwnds {
        unsafe {
            DestroyWindow(h);
        }
    }
}

fn pin_from_clipboard_or_last() {
    let img = clip::get_image().or_else(|| APP.with(|a| a.borrow().last_capture.clone()));
    if let Some(image) = img {
        pin::create_at_cursor(image);
    } else {
        eprintln!("F3: no hay imagen en el portapapeles ni captura previa");
        unsafe {
            MessageBeep(MB_ICONHAND);
        }
    }
}

fn handle_f3() {
    if has_overlay() {
        overlay::pin_current();
    } else {
        pin_from_clipboard_or_last();
    }
}

unsafe extern "system" fn main_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    let taskbar_msg = APP.with(|a| a.borrow().msg_taskbar_created);
    if taskbar_msg != 0 && msg == taskbar_msg {
        tray::add(hwnd);
        return 0;
    }

    match msg {
        WM_HOTKEY => {
            match wp as i32 {
                HOTKEY_F1 => {
                    if !has_overlay() {
                        overlay::open();
                    }
                }
                HOTKEY_F3 => {
                    handle_f3();
                }
                _ => {}
            }
            0
        }
        WM_TIMER => {
            if wp == TIMER_MENU_CAPTURE {
                KillTimer(hwnd, TIMER_MENU_CAPTURE);
                if !has_overlay() {
                    overlay::open();
                }
            }
            0
        }
        tray::WM_TRAY => {
            let event = (lp as u32) & 0xFFFF;
            if event == WM_LBUTTONDBLCLK {
                if !has_overlay() {
                    overlay::open();
                }
            } else if event == WM_RBUTTONUP {
                let cmd = tray::show_menu(hwnd);
                match cmd {
                    tray::IDM_CAPTURE => {
                        SetTimer(hwnd, TIMER_MENU_CAPTURE, 200, None);
                    }
                    tray::IDM_PIN => {
                        pin_from_clipboard_or_last();
                    }
                    tray::IDM_OPEN_DIR => {
                        tray::open_captures_folder();
                    }
                    tray::IDM_AUTOSTART => {
                        let enable = !autostart::is_enabled();
                        if let Err(err) = autostart::set_enabled(enable) {
                            eprintln!("Error configurando inicio automático (win32 err={err})");
                            MessageBeep(MB_ICONHAND);
                        }
                    }
                    tray::IDM_CLOSE_PINS => {
                        close_all_pins();
                    }
                    tray::IDM_EXIT => {
                        DestroyWindow(hwnd);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_DESTROY => {
            close_all_pins();
            if let Some(ov) = get_overlay() {
                DestroyWindow(ov);
            }
            tray::remove(hwnd);
            UnregisterHotKey(hwnd, HOTKEY_F1);
            UnregisterHotKey(hwnd, HOTKEY_F3);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn synthetic_gradient(w: u32, h: u32) -> Image {
    let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for y in 0..h {
        for x in 0..w {
            let r = ((x * 255) / w.max(1)) as u8;
            let g = ((y * 255) / h.max(1)) as u8;
            let b = 180u8;
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Image::from_rgba(w, h, &rgba).expect("valid synthetic image")
}

fn synthetic_ui_mockup(w: u32, h: u32) -> Image {
    let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for y in 0..h {
        for x in 0..w {
            // Light app window background with dark top header and sidebar + simulated UI cards
            let (r, g, b) = if y < 44 {
                (34, 38, 46) // dark header bar
            } else if x < 140 {
                (238, 241, 246) // sidebar
            } else if (x >= 170 && x < 420 && y >= 75 && y < 195)
                || (x >= 445 && x < 610 && y >= 75 && y < 195)
            {
                (255, 255, 255) // white cards
            } else if x >= 170 && x < 610 && y >= 225 && y < 375 {
                // Dark terminal/code block for testing contrast + mosaic
                if x >= 200 && x < 410 && y >= 275 && y < 315 {
                    if ((x / 6) + (y / 6)) % 2 == 0 {
                        (235, 195, 70)
                    } else {
                        (65, 175, 235)
                    }
                } else {
                    (28, 32, 40)
                }
            } else {
                (245, 247, 250)
            };
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Image::from_rgba(w, h, &rgba).expect("valid synthetic ui image")
}

fn run_selftest(out_dir: &str) -> i32 {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    gdip::ensure_started();

    let mut failed: Vec<&str> = Vec::new();
    let vr = capture::virtual_screen_rect();
    println!(
        "Virtual screen: ({}, {}) {}x{}",
        vr.l,
        vr.t,
        vr.width(),
        vr.height()
    );

    let captured = match capture::capture_virtual_screen_result() {
        Ok((img, origin)) => {
            println!(
                "CHECK capture: OK ({}x{} at origin {}, {})",
                img.width, img.height, origin.x, origin.y
            );
            Some(img)
        }
        Err(err) => {
            println!("CHECK capture: FAIL (win32 err={err})");
            failed.push("capture");
            None
        }
    };

    let sample = captured.clone().unwrap_or_else(|| synthetic_gradient(300, 200));

    let out_dir_path = PathBuf::from(out_dir);
    let full_path = out_dir_path.join("full.png");
    match std::fs::create_dir_all(&out_dir_path).and_then(|_| save::save_png_to(&sample, &full_path))
    {
        Ok(()) => {
            println!(
                "CHECK png_save: OK ({} {}x{})",
                full_path.display(),
                sample.width,
                sample.height
            );
        }
        Err(e) => {
            println!("CHECK png_save: FAIL ({e})");
            failed.push("png_save");
        }
    }

    let t0 = std::time::Instant::now();
    let tree = snap::SnapTree::build(vr);
    let elapsed = t0.elapsed();
    let total_nodes = tree.node_count();
    let center = if let Some(m) = tree.monitors.first() {
        geom::Point::new((m.l + m.r) / 2, (m.t + m.b) / 2)
    } else {
        geom::Point::new(vr.l + vr.width() / 2, vr.t + vr.height() / 2)
    };
    let chain = tree.hit_chain(center);
    if tree.monitors.is_empty() || total_nodes == 0 {
        println!(
            "CHECK snap_tree: FAIL (monitors={}, tops={}, total_nodes={}, elapsed={:?})",
            tree.monitors.len(),
            tree.tops.len(),
            total_nodes,
            elapsed
        );
        failed.push("snap_tree");
    } else {
        println!(
            "CHECK snap_tree: OK (monitors={}, tops={}, total_nodes={}, elapsed={:?}, center_chain_len={})",
            tree.monitors.len(),
            tree.tops.len(),
            total_nodes,
            elapsed,
            chain.len()
        );
    }

    let crop_w = 200.min(sample.width as i32);
    let crop_h = 200.min(sample.height as i32);
    match sample.crop(0, 0, crop_w, crop_h) {
        Some(cropped) => match clip::copy_image(&cropped) {
            Ok(()) => match clip::get_image() {
                Some(got) if got.width == cropped.width && got.height == cropped.height => {
                    println!("CHECK clipboard: OK ({}x{})", got.width, got.height);
                }
                Some(got) => {
                    println!(
                        "CHECK clipboard: FAIL (size mismatch {}x{} vs {}x{})",
                        got.width, got.height, cropped.width, cropped.height
                    );
                    failed.push("clipboard");
                }
                None => {
                    println!("CHECK clipboard: FAIL (get_image returned None)");
                    failed.push("clipboard");
                }
            },
            Err(e) => {
                println!("CHECK clipboard: FAIL (copy_image: {e})");
                failed.push("clipboard");
            }
        },
        None => {
            println!("CHECK clipboard: FAIL (crop returned None)");
            failed.push("clipboard");
        }
    }

    // Annotation baking check using all tools on a synthetic 640x420 UI mockup
    let ui_base = synthetic_ui_mockup(640, 420);
    let sel = geom::Rect::new(0, 0, 640, 420);
    let anns = vec![
        annotate::Annotation::Highlighter {
            points: vec![geom::Point::new(190, 125), geom::Point::new(390, 125)],
            color: annotate::PALETTE[2], // Yellow
            width: 4.0,
        },
        annotate::Annotation::Rect {
            rect: geom::Rect::new(170, 75, 420, 195),
            color: annotate::PALETTE[0], // Red
            width: 3.5,
        },
        annotate::Annotation::Ellipse {
            rect: geom::Rect::new(455, 85, 595, 180),
            color: annotate::PALETTE[4], // Blue
            width: 3.5,
        },
        annotate::Annotation::Arrow {
            start: geom::Point::new(100, 130),
            end: geom::Point::new(166, 130),
            color: annotate::PALETTE[0],
            width: 4.0,
        },
        annotate::Annotation::Line {
            start: geom::Point::new(170, 210),
            end: geom::Point::new(610, 210),
            color: annotate::PALETTE[3], // Green
            width: 3.0,
        },
        annotate::Annotation::Freehand {
            points: vec![
                geom::Point::new(460, 150),
                geom::Point::new(485, 135),
                geom::Point::new(515, 160),
                geom::Point::new(545, 125),
                geom::Point::new(580, 145),
            ],
            color: annotate::PALETTE[1], // Orange
            width: 3.5,
        },
        annotate::Annotation::Mosaic {
            rect: geom::Rect::new(200, 275, 410, 315),
            block: 12,
        },
        annotate::Annotation::Step {
            pos: geom::Point::new(70, 130),
            target: None,
            number: 1,
            color: annotate::PALETTE[0],
            radius: 16,
        },
        annotate::Annotation::Step {
            pos: geom::Point::new(520, 240),
            target: Some(geom::Point::new(425, 185)),
            number: 2,
            color: annotate::PALETTE[4],
            radius: 16,
        },
        annotate::Annotation::Step {
            pos: geom::Point::new(450, 295),
            target: None,
            number: 3,
            color: annotate::PALETTE[2], // Yellow -> dark text contrast
            radius: 16,
        },
        annotate::Annotation::Text {
            pos: geom::Point::new(195, 330),
            text: "Paso 1: configuración".to_string(),
            color: annotate::PALETTE[5], // White on dark card
            size: 20.0,
        },
    ];
    let annotated_path = out_dir_path.join("annotated.png");
    match annotate::bake_annotations(&ui_base, sel, &anns) {
        Some(baked) if baked != ui_base => {
            match std::fs::create_dir_all(&out_dir_path)
                .and_then(|_| save::save_png_to(&baked, &annotated_path))
            {
                Ok(()) => println!(
                    "CHECK annotations: OK ({} {}x{})",
                    annotated_path.display(),
                    baked.width,
                    baked.height
                ),
                Err(e) => {
                    println!("CHECK annotations: FAIL (save error: {e})");
                    failed.push("annotations");
                }
            }
        }
        _ => {
            println!("CHECK annotations: FAIL (bake_annotations did not modify image)");
            failed.push("annotations");
        }
    }

    gdip::shutdown();

    if failed.is_empty() {
        println!("SELFTEST OK");
        0
    } else {
        println!("SELFTEST PARTIAL: {}", failed.join(", "));
        1
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("--selftest") {
        let dir = args.get(2).map(|s| s.as_str()).unwrap_or(".");
        std::process::exit(run_selftest(dir));
    }

    unsafe {
        // 1. Per-Monitor v2 DPI awareness first so all coordinates are physical pixels.
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        gdip::ensure_started();

        // 2. Single instance guard.
        let mutex_name = wide("Local\\PrintshotSingleInstance");
        let mutex = CreateMutexW(null(), 0, mutex_name.as_ptr());
        if !mutex.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(mutex);
            eprintln!("Printshot ya está en ejecución.");
            return;
        }

        // 3. Register window classes.
        let hinst = GetModuleHandleW(null());
        let taskbar_msg = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        APP.with(|a| {
            let mut app = a.borrow_mut();
            app.hinstance = hinst;
            app.msg_taskbar_created = taskbar_msg;
        });

        let main_cls_w = wide(MAIN_CLASS);
        let main_wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(main_wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: main_cls_w.as_ptr(),
            hIconSm: null_mut(),
        };
        if RegisterClassExW(&main_wc) == 0 {
            eprintln!("No se pudo registrar PrintshotMain");
            return;
        }
        if !overlay::register_class(hinst) || !pin::register_class(hinst) {
            eprintln!("No se pudieron registrar las clases de ventana");
            return;
        }

        // 4. Hidden main window (never shown).
        let title_w = wide("Printshot");
        let main_hwnd = CreateWindowExW(
            0,
            main_cls_w.as_ptr(),
            title_w.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if main_hwnd.is_null() {
            eprintln!("No se pudo crear la ventana principal");
            return;
        }
        APP.with(|a| {
            a.borrow_mut().main_hwnd = main_hwnd;
        });

        // 5. Register global hotkeys F1 and F3.
        let ok_f1 = RegisterHotKey(main_hwnd, HOTKEY_F1, MOD_NOREPEAT, VK_F1 as u32) != 0;
        let ok_f3 = RegisterHotKey(main_hwnd, HOTKEY_F3, MOD_NOREPEAT, VK_F3 as u32) != 0;
        if !ok_f1 || !ok_f3 {
            eprintln!("No se pudo registrar F1={ok_f1} / F3={ok_f3}");
            let msg = wide("No se pudo registrar F1/F3 (¿otra aplicación lo usa?)");
            let cap = wide("Printshot");
            MessageBoxW(main_hwnd, msg.as_ptr(), cap.as_ptr(), MB_OK | MB_ICONWARNING);
        }

        // 6. Add tray icon.
        tray::add(main_hwnd);

        // 7. Message loop.
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !mutex.is_null() {
            CloseHandle(mutex);
        }
        gdip::shutdown();
    }
}
