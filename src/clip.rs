use std::borrow::Cow;
use std::thread;
use std::time::Duration;

use arboard::{Clipboard, ImageData};

use crate::image::Image;

fn with_clipboard<T, F>(mut f: F) -> Result<T, String>
where
    F: FnMut(&mut Clipboard) -> Result<T, arboard::Error>,
{
    let mut last_err = String::new();
    for attempt in 0..3 {
        match Clipboard::new().and_then(|mut cb| f(&mut cb)) {
            Ok(val) => return Ok(val),
            Err(e) => {
                last_err = e.to_string();
                if attempt < 2 {
                    thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
    Err(last_err)
}

pub fn copy_image(img: &Image) -> Result<(), String> {
    let rgba = img.to_rgba();
    let width = img.width as usize;
    let height = img.height as usize;
    with_clipboard(|cb| {
        cb.set_image(ImageData {
            width,
            height,
            bytes: Cow::Borrowed(&rgba),
        })
    })
}

pub fn get_image() -> Option<Image> {
    let data = with_clipboard(|cb| cb.get_image()).ok()?;
    Image::from_rgba(data.width as u32, data.height as u32, &data.bytes)
}

pub fn copy_text(text: &str) -> Result<(), String> {
    with_clipboard(|cb| cb.set_text(text.to_owned()))
}
