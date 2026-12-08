use std::fs::{self, File};
use std::io::{self, BufWriter};
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::WindowsAndMessaging::MB_OK;

use crate::image::Image;

pub fn captures_dir() -> io::Result<PathBuf> {
    let base = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "USERPROFILE not set"))?;
    let dir = base.join("Pictures").join("Printshot");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

pub fn save_png_to(img: &Image, path: &Path) -> io::Result<()> {
    let file = File::create(path)?;
    let w = BufWriter::new(file);
    let mut encoder = png::Encoder::new(w, img.width, img.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder
        .write_header()
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    let rgba = img.to_rgba();
    writer
        .write_image_data(&rgba)
        .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    Ok(())
}

pub fn save_png(img: &Image) -> io::Result<PathBuf> {
    let dir = captures_dir()?;
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe {
        GetLocalTime(&mut st);
    }
    let stem = format!(
        "printshot_{:04}{:02}{:02}_{:02}{:02}{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    );
    let mut path = dir.join(format!("{stem}.png"));
    if path.exists() {
        path = dir.join(format!("{stem}_{:03}.png", st.wMilliseconds));
        let mut idx = 1u32;
        while path.exists() {
            path = dir.join(format!("{stem}_{:03}_{idx}.png", st.wMilliseconds));
            idx += 1;
        }
    }
    save_png_to(img, &path)?;
    unsafe {
        MessageBeep(MB_OK);
    }
    Ok(path)
}
