use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use taut::Waker;
use windows::core::{Owned, PCWSTR};
use windows::Win32::Graphics::Gdi::{
    GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
    HBITMAP,
};
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::UI::Shell::{
    ExtractIconExW, SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
};
use windows::Win32::UI::WindowsAndMessaging::{GetIconInfo, HICON, ICONINFO};

pub(crate) enum IconRequest {
    App,
    Dll,
    Process(PathBuf),
}

pub(crate) type IconData = Option<(usize, Vec<u32>)>;

pub(crate) struct Worker {
    pub requests: Sender<IconRequest>,
    pub results: Receiver<(IconRequest, IconData)>,
}

impl Worker {
    pub(crate) fn spawn() -> Self {
        let (requests, rx) = mpsc::channel();
        let (tx, results) = mpsc::channel();
        thread::spawn(move || load_loop(rx, tx));
        Self { requests, results }
    }
}

fn load_loop(rx: Receiver<IconRequest>, tx: Sender<(IconRequest, IconData)>) {
    while let Ok(first) = rx.recv() {
        // A startup batch needs one native wake, not one per picture.
        for icon in std::iter::once(first).chain(rx.try_iter()).take(8) {
            let data = match &icon {
                IconRequest::App => taut::png::decode(include_bytes!("../../assets/icon.png")),
                IconRequest::Dll => taut::png::decode(include_bytes!("../../assets/dll_icon.png")),
                IconRequest::Process(path) => load_exe_icon_data(path),
            };
            if tx.send((icon, data)).is_err() {
                return;
            }
        }
        Waker.wake();
    }
}

fn load_exe_icon_data(exe_path: &Path) -> Option<(usize, Vec<u32>)> {
    let wide_path: Vec<u16> = OsStr::new(exe_path).encode_wide().chain(Some(0)).collect();
    let hicon = extract_exe_hicon(&wide_path).or_else(|| shell_file_hicon(&wide_path))?;

    let mut icon_info = ICONINFO::default();
    unsafe { GetIconInfo(*hicon, &mut icon_info) }.ok()?;
    let color_bitmap = (!icon_info.hbmColor.is_invalid())
        .then(|| unsafe { Owned::new(icon_info.hbmColor) })?;
    let mask_bitmap =
        (!icon_info.hbmMask.is_invalid()).then(|| unsafe { Owned::new(icon_info.hbmMask) });

    let size = bitmap_size(*color_bitmap)?;
    let mut pixels = read_bitmap(*color_bitmap, size)?;

    // Legacy / non-alpha icons come back with alpha=0x00 across the whole DIB;
    // reconstruct per-pixel alpha from hbmMask so they never render invisible.
    if pixels.iter().all(|&px| (px >> 24) == 0) {
        if let Some(mask) = mask_bitmap.as_ref().and_then(|bmp| read_bitmap(**bmp, size)) {
            for (px, m) in pixels.iter_mut().zip(mask) {
                if (m & 0x00ff_ffff) == 0 {
                    *px |= 0xff00_0000;
                } else {
                    *px = 0;
                }
            }
        } else {
            for px in &mut pixels {
                if (*px & 0x00ff_ffff) != 0 {
                    *px |= 0xff00_0000;
                }
            }
        }
    }

    Some((size[0], pixels))
}

fn extract_exe_hicon(wide_path: &[u16]) -> Option<Owned<HICON>> {
    let mut large_icon = HICON::default();
    let mut small_icon = HICON::default();
    let count = unsafe {
        ExtractIconExW(
            PCWSTR(wide_path.as_ptr()),
            0,
            Some(&mut large_icon),
            Some(&mut small_icon),
            1,
        )
    };
    let large = (!large_icon.is_invalid()).then(|| unsafe { Owned::new(large_icon) });
    let small = (!small_icon.is_invalid()).then(|| unsafe { Owned::new(small_icon) });
    if count == 0 {
        return None;
    }
    large.or(small)
}

fn shell_file_hicon(wide_path: &[u16]) -> Option<Owned<HICON>> {
    let mut info = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide_path.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || info.hIcon.is_invalid() {
        return None;
    }
    Some(unsafe { Owned::new(info.hIcon) })
}

fn bitmap_size(color_bitmap: HBITMAP) -> Option<[usize; 2]> {
    let mut bmp: BITMAP = BITMAP::default();
    let ret = unsafe {
        GetObjectW(
            color_bitmap.into(),
            std::mem::size_of::<BITMAP>() as i32,
            Some((&mut bmp as *mut BITMAP).cast::<c_void>()),
        )
    };

    if ret == 0 {
        return None;
    }
    let width = usize::try_from(bmp.bmWidth).ok()?;
    let height = usize::try_from(bmp.bmHeight.unsigned_abs()).ok()?;
    Some([width, height])
}

fn read_bitmap(color_bitmap: HBITMAP, [width, height]: [usize; 2]) -> Option<Vec<u32>> {
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: i32::try_from(width).ok()?,
            biHeight: -i32::try_from(height).ok()?,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0,
            ..Default::default()
        },
        ..Default::default()
    };
    // On little-endian Windows, the DIB's BGRA bytes form 0xAARRGGBB words.
    let mut buffer = vec![0u32; width.checked_mul(height)?];
    let rows = u32::try_from(height).ok()?;
    let hdc = unsafe { GetDC(None) };
    if hdc.is_invalid() {
        return None;
    }
    let success = unsafe {
        GetDIBits(
            hdc,
            color_bitmap,
            0,
            rows,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            &mut info,
            DIB_RGB_COLORS,
        ) != 0
    };
    let released = unsafe { ReleaseDC(None, hdc) } != 0;
    (success && released).then_some(buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_real_windows_notepad_icon_with_visible_alpha() {
        let notepad = Path::new(r"C:\Windows\System32\notepad.exe");
        if !notepad.is_file() {
            return;
        }
        let (width, pixels) =
            load_exe_icon_data(notepad).expect("notepad.exe should resolve an icon");
        assert!(width >= 16, "expected icon width >= 16, got {width}");
        assert_eq!(pixels.len(), width * width);
        assert!(
            pixels.iter().any(|&px| (px >> 24) > 0),
            "icon pixels must have non-zero alpha so they render visibly"
        );
    }
}
