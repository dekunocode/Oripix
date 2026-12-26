use std::num::NonZeroIsize;
use std::path::{Path, PathBuf};

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, Win32WindowHandle, WindowHandle, WindowsDisplayHandle,
};

#[derive(Clone, Copy)]
pub struct HwndHandle(pub usize);

impl HasWindowHandle for HwndHandle {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let Some(hwnd) = NonZeroIsize::new(self.0 as isize) else {
            return Err(HandleError::Unavailable);
        };
        let handle = Win32WindowHandle::new(hwnd);
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(handle)) })
    }
}

impl HasDisplayHandle for HwndHandle {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(unsafe {
            DisplayHandle::borrow_raw(RawDisplayHandle::Windows(WindowsDisplayHandle::new()))
        })
    }
}

pub fn extract_hwnd(window: &gpui::Window) -> Option<HwndHandle> {
    let handle = HasWindowHandle::window_handle(window).ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(win32) => Some(HwndHandle(win32.hwnd.get() as usize)),
        _ => None,
    }
}

#[cfg(target_os = "windows")]
fn to_wide_null(s: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.encode_wide().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn str_to_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Applies the embedded resource icon (ID 1 in `resources/app.rc`) to the Win32 window.
pub fn set_window_icon_from_resource(hwnd: HwndHandle) {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const IMAGE_ICON: u32 = 1;
        const LR_DEFAULTSIZE: u32 = 0x0040;
        const LR_SHARED: u32 = 0x8000;
        const WM_SETICON: u32 = 0x0080;
        const ICON_SMALL: usize = 0;
        const ICON_BIG: usize = 1;

        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetModuleHandleW(lp_module_name: *const u16) -> *mut c_void;
        }
        #[link(name = "user32")]
        unsafe extern "system" {
            fn LoadImageW(
                h_inst: *mut c_void,
                name: *const u16,
                img_type: u32,
                cx: i32,
                cy: i32,
                fu_load: u32,
            ) -> *mut c_void;
            fn SendMessageW(hwnd: isize, msg: u32, wparam: usize, lparam: isize) -> isize;
        }

        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let icon_res = std::ptr::without_provenance::<u16>(1);
            let icon_small = LoadImageW(hinst, icon_res, IMAGE_ICON, 16, 16, LR_SHARED);
            let icon_big = LoadImageW(
                hinst,
                icon_res,
                IMAGE_ICON,
                32,
                32,
                LR_DEFAULTSIZE | LR_SHARED,
            );
            if !icon_small.is_null() {
                SendMessageW(hwnd.0 as isize, WM_SETICON, ICON_SMALL, icon_small as isize);
            }
            if !icon_big.is_null() {
                SendMessageW(hwnd.0 as isize, WM_SETICON, ICON_BIG, icon_big as isize);
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = hwnd;
}

/// Returns the current Windows user locale name (e.g. `"ja-JP"`, `"en-US"`).
pub fn system_locale_name() -> String {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetUserDefaultLocaleName(lp_locale_name: *mut u16, cch_locale_name: i32) -> i32;
        }
        let mut buf = [0u16; 85];
        let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
        if len > 1 {
            return String::from_utf16_lossy(&buf[..(len as usize - 1)]);
        }
    }
    std::env::var("LANG").unwrap_or_else(|_| "en-US".to_string())
}

/// Moves a file to the Windows Recycle Bin using `SHFileOperationW`.
pub fn move_to_recycle_bin(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("File not found for recycle bin: {}", path.display()));
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;

        const FO_DELETE: u32 = 0x0003;
        const FOF_SILENT: u16 = 0x0004;
        const FOF_NOCONFIRMATION: u16 = 0x0010;
        const FOF_ALLOWUNDO: u16 = 0x0040;
        const FOF_NOERRORUI: u16 = 0x0400;

        #[repr(C)]
        struct ShFileOpStructW {
            hwnd: isize,
            w_func: u32,
            p_from: *const u16,
            p_to: *const u16,
            f_flags: u16,
            f_any_operations_aborted: i32,
            h_name_mappings: *mut c_void,
            lpsz_progress_title: *const u16,
        }

        #[link(name = "shell32")]
        unsafe extern "system" {
            fn SHFileOperationW(lp_file_op: *mut ShFileOpStructW) -> i32;
        }

        let full = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let raw_str = full.to_string_lossy();
        let cleaned = raw_str.strip_prefix(r"\\?\").unwrap_or(&raw_str);
        let mut from_wide: Vec<u16> = std::ffi::OsStr::new(cleaned).encode_wide().collect();
        from_wide.push(0);
        from_wide.push(0);

        let mut op = ShFileOpStructW {
            hwnd: 0,
            w_func: FO_DELETE,
            p_from: from_wide.as_ptr(),
            p_to: std::ptr::null(),
            f_flags: FOF_SILENT | FOF_NOCONFIRMATION | FOF_ALLOWUNDO | FOF_NOERRORUI,
            f_any_operations_aborted: 0,
            h_name_mappings: std::ptr::null_mut(),
            lpsz_progress_title: std::ptr::null(),
        };

        let rc = unsafe { SHFileOperationW(&mut op) };
        if rc != 0 || op.f_any_operations_aborted != 0 {
            return Err(format!(
                "Failed to move '{}' to Recycle Bin (SHFileOperationW code 0x{rc:X})",
                cleaned
            ));
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::fs::remove_file(path).map_err(|e| e.to_string())
    }
}

/// Opens a folder in Explorer or reveals a file selected in Explorer.
pub fn open_in_explorer(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Err(format!("Path does not exist: {}", path.display()));
    }
    #[cfg(target_os = "windows")]
    {
        if path.is_file() {
            let arg = format!("/select,{}", path.display());
            std::process::Command::new("explorer.exe")
                .arg(arg)
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Failed to open Explorer: {e}"))
        } else {
            #[link(name = "shell32")]
            unsafe extern "system" {
                fn ShellExecuteW(
                    hwnd: isize,
                    lp_operation: *const u16,
                    lp_file: *const u16,
                    lp_parameters: *const u16,
                    lp_directory: *const u16,
                    n_show_cmd: i32,
                ) -> isize;
            }
            const SW_SHOWNORMAL: i32 = 1;
            let op = str_to_wide_null("open");
            let target = to_wide_null(path.as_os_str());
            let rc = unsafe {
                ShellExecuteW(
                    0,
                    op.as_ptr(),
                    target.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                )
            };
            if rc <= 32 {
                return Err(format!("Failed to open folder (ShellExecuteW code {rc})"));
            }
            Ok(())
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let dir = if path.is_file() {
            path.parent().unwrap_or(path)
        } else {
            path
        };
        std::process::Command::new("xdg-open")
            .arg(dir)
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Async Win32 Yes/No confirmation dialog executed on a dedicated background thread
/// so the GPUI UI thread never enters a nested modal message loop (prevents 0xc0000409).
pub fn confirm_dialog_async(
    parent: Option<HwndHandle>,
    title: impl Into<String>,
    message: impl Into<String>,
) -> async_channel::Receiver<bool> {
    let title = title.into();
    let message = message.into();
    let (tx, rx) = async_channel::bounded(1);
    let _ = std::thread::Builder::new()
        .name("win32-message-box".into())
        .spawn(move || {
            let confirmed = run_confirm_message_box(parent, &title, &message);
            let _ = tx.send_blocking(confirmed);
        });
    rx
}

#[cfg(target_os = "windows")]
fn run_confirm_message_box(parent: Option<HwndHandle>, title: &str, message: &str) -> bool {
    const MB_YESNO: u32 = 0x0000_0004;
    const MB_ICONWARNING: u32 = 0x0000_0030;
    const MB_DEFBUTTON2: u32 = 0x0000_0100;
    const IDYES: i32 = 6;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            hwnd: isize,
            lp_text: *const u16,
            lp_caption: *const u16,
            u_type: u32,
        ) -> i32;
    }

    let hwnd = parent.map_or(0, |h| h.0 as isize);
    let msg_w = str_to_wide_null(message);
    let title_w = str_to_wide_null(title);
    let rc = unsafe {
        MessageBoxW(
            hwnd,
            msg_w.as_ptr(),
            title_w.as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        )
    };
    rc == IDYES
}

#[cfg(not(target_os = "windows"))]
fn run_confirm_message_box(_parent: Option<HwndHandle>, _title: &str, _message: &str) -> bool {
    true
}

pub enum ClipboardPaste {
    Files(Vec<PathBuf>),
    ImagePng(Vec<u8>),
    Empty,
    OpenFailed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardCopyError {
    InvalidImage,
    OpenFailed,
    WriteFailed,
}

/// Reads either copied file paths (`CF_HDROP`) or an image (`PNG` / `CF_DIBV5` / `CF_DIB`) from the Windows clipboard.
pub fn read_clipboard_image_or_files() -> ClipboardPaste {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::time::Duration;

        const CF_DIB: u32 = 8;
        const CF_HDROP: u32 = 15;
        const CF_DIBV5: u32 = 17;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn OpenClipboard(hwnd: isize) -> i32;
            fn CloseClipboard() -> i32;
            fn IsClipboardFormatAvailable(format: u32) -> i32;
            fn GetClipboardData(format: u32) -> *mut c_void;
            fn RegisterClipboardFormatW(lpsz_format: *const u16) -> u32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalLock(hmem: *mut c_void) -> *mut u8;
            fn GlobalUnlock(hmem: *mut c_void) -> i32;
            fn GlobalSize(hmem: *mut c_void) -> usize;
        }
        #[link(name = "shell32")]
        unsafe extern "system" {
            fn DragQueryFileW(
                hdrop: *mut c_void,
                i_file: u32,
                lpsz_file: *mut u16,
                cch: u32,
            ) -> u32;
        }

        struct ClipboardGuard;
        impl Drop for ClipboardGuard {
            fn drop(&mut self) {
                unsafe {
                    CloseClipboard();
                }
            }
        }

        let mut opened = false;
        for attempt in 0..4 {
            if unsafe { OpenClipboard(0) } != 0 {
                opened = true;
                break;
            }
            if attempt < 3 {
                std::thread::sleep(Duration::from_millis(15));
            }
        }
        if !opened {
            return ClipboardPaste::OpenFailed;
        }
        let _guard = ClipboardGuard;

        // 1) File list (CF_HDROP)
        if unsafe { IsClipboardFormatAvailable(CF_HDROP) } != 0 {
            let hdrop = unsafe { GetClipboardData(CF_HDROP) };
            if !hdrop.is_null() {
                let count = unsafe { DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0) };
                let mut paths = Vec::with_capacity(count as usize);
                for i in 0..count {
                    let len = unsafe { DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0) };
                    if len == 0 {
                        continue;
                    }
                    let mut buf = vec![0u16; (len as usize) + 1];
                    let written = unsafe { DragQueryFileW(hdrop, i, buf.as_mut_ptr(), len + 1) };
                    if written > 0 {
                        let s = String::from_utf16_lossy(&buf[..written as usize]);
                        paths.push(PathBuf::from(s));
                    }
                }
                if !paths.is_empty() {
                    return ClipboardPaste::Files(paths);
                }
            }
        }

        // 2) Registered "PNG" format
        let png_fmt_name = str_to_wide_null("PNG");
        let cf_png = unsafe { RegisterClipboardFormatW(png_fmt_name.as_ptr()) };
        if cf_png != 0 && unsafe { IsClipboardFormatAvailable(cf_png) } != 0 {
            let hmem = unsafe { GetClipboardData(cf_png) };
            if !hmem.is_null() {
                let size = unsafe { GlobalSize(hmem) };
                let ptr = unsafe { GlobalLock(hmem) };
                if !ptr.is_null() {
                    let bytes = (size > 8)
                        .then(|| unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec());
                    unsafe { GlobalUnlock(hmem) };
                    if let Some(png_bytes) = bytes {
                        return ClipboardPaste::ImagePng(png_bytes);
                    }
                }
            }
        }

        // 3) CF_DIBV5 (preferred over CF_DIB because it retains alpha & explicit masks)
        if unsafe { IsClipboardFormatAvailable(CF_DIBV5) } != 0 {
            let hmem = unsafe { GetClipboardData(CF_DIBV5) };
            if !hmem.is_null() {
                let size = unsafe { GlobalSize(hmem) };
                let ptr = unsafe { GlobalLock(hmem) };
                if !ptr.is_null() {
                    let dib = (size >= 40)
                        .then(|| unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec());
                    unsafe { GlobalUnlock(hmem) };
                    if let Some(dib_bytes) = dib
                        && let Some(png_bytes) = dib_to_png(&dib_bytes)
                    {
                        return ClipboardPaste::ImagePng(png_bytes);
                    }
                }
            }
        }

        // 4) CF_DIB
        if unsafe { IsClipboardFormatAvailable(CF_DIB) } != 0 {
            let hmem = unsafe { GetClipboardData(CF_DIB) };
            if !hmem.is_null() {
                let size = unsafe { GlobalSize(hmem) };
                let ptr = unsafe { GlobalLock(hmem) };
                if !ptr.is_null() {
                    let dib = (size >= 40)
                        .then(|| unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec());
                    unsafe { GlobalUnlock(hmem) };
                    if let Some(dib_bytes) = dib
                        && let Some(png_bytes) = dib_to_png(&dib_bytes)
                    {
                        return ClipboardPaste::ImagePng(png_bytes);
                    }
                }
            }
        }

        ClipboardPaste::Empty
    }
    #[cfg(not(target_os = "windows"))]
    {
        ClipboardPaste::Empty
    }
}

fn read_u16_le(buf: &[u8], off: usize) -> Option<u16> {
    let slice = buf.get(off..off + 2)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let slice = buf.get(off..off + 4)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_i32_le(buf: &[u8], off: usize) -> Option<i32> {
    let slice = buf.get(off..off + 4)?;
    Some(i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn extract_masked_channel(pixel: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max_val = mask >> shift;
    if max_val == 0 {
        return 0;
    }
    let raw = (pixel & mask) >> shift;
    if max_val == 255 {
        raw as u8
    } else {
        ((u64::from(raw) * 255 + u64::from(max_val) / 2) / u64::from(max_val)) as u8
    }
}

/// Decodes a Windows `CF_DIB` or `CF_DIBV5` payload into RGBA8 pixels without panicking on malformed input.
pub fn decode_dib_to_rgba(dib: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    const BI_RGB: u32 = 0;
    const BI_BITFIELDS: u32 = 3;
    const MAX_DIM: u32 = 16_384;

    if dib.len() < 40 {
        return Err("DIB payload shorter than BITMAPINFOHEADER".to_string());
    }
    let header_size = read_u32_le(dib, 0).ok_or("Missing biSize")? as usize;
    if header_size < 40 || header_size > dib.len() {
        return Err("Invalid DIB header size".to_string());
    }
    let raw_w = read_i32_le(dib, 4).ok_or("Missing biWidth")?;
    let raw_h = read_i32_le(dib, 8).ok_or("Missing biHeight")?;
    if raw_w <= 0 || raw_h == 0 || raw_h == i32::MIN {
        return Err("Invalid DIB dimensions".to_string());
    }
    let width = raw_w as u32;
    let top_down = raw_h < 0;
    let height = raw_h.unsigned_abs();
    if width > MAX_DIM || height > MAX_DIM {
        return Err("DIB dimensions exceed safety limit".to_string());
    }

    let bpp = read_u16_le(dib, 14).ok_or("Missing biBitCount")?;
    let compression = read_u32_le(dib, 16).ok_or("Missing biCompression")?;
    let colors_used = read_u32_le(dib, 32).ok_or("Missing biClrUsed")?;

    // Direct fast & exact decoding for 32-bit BI_RGB / BI_BITFIELDS (covers CF_DIB & CF_DIBV5)
    if bpp == 32 && (compression == BI_RGB || compression == BI_BITFIELDS) {
        let (r_mask, g_mask, b_mask, a_mask, extra_masks_bytes) = if compression == BI_RGB {
            (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000, 0usize)
        } else if header_size >= 52 {
            // BITMAPV2 (52), BITMAPV3 (56), BITMAPV4 (108), BITMAPV5 (124): masks inside header at 40..56
            let rm = read_u32_le(dib, 40).ok_or("Missing BI_BITFIELDS R mask")?;
            let gm = read_u32_le(dib, 44).ok_or("Missing BI_BITFIELDS G mask")?;
            let bm = read_u32_le(dib, 48).ok_or("Missing BI_BITFIELDS B mask")?;
            let am = if header_size >= 56 {
                read_u32_le(dib, 52).unwrap_or(0)
            } else {
                0
            };
            if rm == 0 && gm == 0 && bm == 0 {
                (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000, 0usize)
            } else {
                (rm, gm, bm, am, 0usize)
            }
        } else {
            // BITMAPINFOHEADER (40) + 12 bytes of RGB masks immediately after header
            let rm = read_u32_le(dib, header_size).ok_or("Missing BI_BITFIELDS R mask")?;
            let gm = read_u32_le(dib, header_size + 4).ok_or("Missing BI_BITFIELDS G mask")?;
            let bm = read_u32_le(dib, header_size + 8).ok_or("Missing BI_BITFIELDS B mask")?;
            (rm, gm, bm, 0u32, 12usize)
        };

        let pixel_offset = header_size
            .checked_add(extra_masks_bytes)
            .and_then(|o| o.checked_add((colors_used as usize).checked_mul(4)?))
            .ok_or("DIB pixel offset overflow")?;
        let row_bytes = (width as usize)
            .checked_mul(4)
            .ok_or("DIB row stride overflow")?;
        let total_pixel_bytes = row_bytes
            .checked_mul(height as usize)
            .ok_or("DIB pixel size overflow")?;
        let pixels = dib
            .get(pixel_offset..pixel_offset.checked_add(total_pixel_bytes).ok_or("DIB end overflow")?)
            .ok_or("Truncated 32-bit DIB pixel data")?;

        let mut rgba = vec![0u8; total_pixel_bytes];
        let mut any_nonzero_alpha = false;
        let has_alpha_mask = a_mask != 0;

        for dst_y in 0..height as usize {
            let src_y = if top_down {
                dst_y
            } else {
                (height as usize - 1) - dst_y
            };
            let src_row = &pixels[src_y * row_bytes..(src_y + 1) * row_bytes];
            let dst_row = &mut rgba[dst_y * row_bytes..(dst_y + 1) * row_bytes];

            if r_mask == 0x00FF_0000 && g_mask == 0x0000_FF00 && b_mask == 0x0000_00FF {
                for (src_px, dst_px) in src_row.as_chunks::<4>().0.iter().zip(dst_row.as_chunks_mut::<4>().0.iter_mut()) {
                    let a = if has_alpha_mask { src_px[3] } else { 255 };
                    if a != 0 {
                        any_nonzero_alpha = true;
                    }
                    dst_px[0] = src_px[2];
                    dst_px[1] = src_px[1];
                    dst_px[2] = src_px[0];
                    dst_px[3] = a;
                }
            } else {
                for (src_px, dst_px) in src_row.as_chunks::<4>().0.iter().zip(dst_row.as_chunks_mut::<4>().0.iter_mut()) {
                    let word = u32::from_le_bytes(*src_px);
                    let a = if has_alpha_mask {
                        extract_masked_channel(word, a_mask)
                    } else {
                        255
                    };
                    if a != 0 {
                        any_nonzero_alpha = true;
                    }
                    dst_px[0] = extract_masked_channel(word, r_mask);
                    dst_px[1] = extract_masked_channel(word, g_mask);
                    dst_px[2] = extract_masked_channel(word, b_mask);
                    dst_px[3] = a;
                }
            }
        }

        // GDI / legacy Windows apps often leave alpha = 0 on every pixel of 32-bit BI_RGB DIBs.
        if has_alpha_mask && !any_nonzero_alpha {
            for px in rgba.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }

        return Ok((width, height, rgba));
    }

    // Direct 24-bit BI_RGB decoding (4-byte padded rows)
    if bpp == 24 && compression == BI_RGB {
        let pixel_offset = header_size
            .checked_add((colors_used as usize).checked_mul(4).ok_or("Palette overflow")?)
            .ok_or("Offset overflow")?;
        let src_row_stride = ((width as usize)
            .checked_mul(3)
            .and_then(|n| n.checked_add(3))
            .ok_or("24-bit stride overflow")?)
            & !3;
        let total_src = src_row_stride
            .checked_mul(height as usize)
            .ok_or("24-bit size overflow")?;
        let pixels = dib
            .get(pixel_offset..pixel_offset.checked_add(total_src).ok_or("24-bit end overflow")?)
            .ok_or("Truncated 24-bit DIB pixel data")?;
        let dst_len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or("RGBA buffer overflow")?;
        let mut rgba = Vec::with_capacity(dst_len);
        for dst_y in 0..height as usize {
            let src_y = if top_down {
                dst_y
            } else {
                (height as usize - 1) - dst_y
            };
            let row = &pixels[src_y * src_row_stride..src_y * src_row_stride + (width as usize) * 3];
            for px in row.as_chunks::<3>().0 {
                rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
            }
        }
        return Ok((width, height, rgba));
    }

    // Fallback: wrap other DIB formats (1/4/8/16-bit palette or RLE) with BMP header
    let palette_bytes = if bpp <= 8 {
        let count = if colors_used > 0 {
            colors_used
        } else {
            1u32 << bpp
        };
        count.checked_mul(4).ok_or("Palette overflow")?
    } else if header_size == 40 && compression == BI_BITFIELDS {
        12
    } else {
        0
    };
    let pixel_offset = 14u32
        .checked_add(header_size as u32)
        .and_then(|v| v.checked_add(palette_bytes))
        .ok_or("BMP offset overflow")?;
    let file_size = 14u32
        .checked_add(u32::try_from(dib.len()).map_err(|_| "DIB too large")?)
        .ok_or("BMP size overflow")?;

    let mut bmp = Vec::with_capacity(file_size as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&pixel_offset.to_le_bytes());
    bmp.extend_from_slice(dib);

    let decoded = crate::engine::decode_rgba(&bmp)?;
    Ok((decoded.width, decoded.height, decoded.rgba))
}

/// Encodes RGBA8 pixels into a standard 32-bit bottom-up BGRA `CF_DIB` payload.
pub fn encode_rgba_to_dib(rgba: &[u8], width: u32, height: u32) -> Result<Vec<u8>, String> {
    if width == 0 || height == 0 {
        return Err("Empty image dimensions".to_string());
    }
    let pixel_bytes = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or("DIB byte size overflow")?;
    if rgba.len() < pixel_bytes {
        return Err("RGBA buffer shorter than width * height * 4".to_string());
    }
    let pixel_bytes_u32 = u32::try_from(pixel_bytes).map_err(|_| "DIB exceeds 4 GiB")?;

    let mut dib = Vec::with_capacity(40 + pixel_bytes);
    dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
    dib.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
    dib.extend_from_slice(&(height as i32).to_le_bytes()); // biHeight (positive = bottom-up)
    dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression (BI_RGB)
    dib.extend_from_slice(&pixel_bytes_u32.to_le_bytes()); // biSizeImage
    dib.extend_from_slice(&0i32.to_le_bytes()); // biXPelsPerMeter
    dib.extend_from_slice(&0i32.to_le_bytes()); // biYPelsPerMeter
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrUsed
    dib.extend_from_slice(&0u32.to_le_bytes()); // biClrImportant

    let row_stride = (width as usize) * 4;
    for y in (0..height as usize).rev() {
        let row = &rgba[y * row_stride..(y + 1) * row_stride];
        for px in row.as_chunks::<4>().0 {
            dib.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
        }
    }
    Ok(dib)
}

#[cfg(target_os = "windows")]
fn dib_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    let (width, height, rgba) = decode_dib_to_rgba(dib).ok()?;
    let has_alpha = oripix_core::decoded::has_meaningful_alpha(&rgba);
    let frame = oripix_core::decoded::DecodedFrame {
        width,
        height,
        rgba,
        has_alpha,
        original_color_type: if has_alpha {
            oripix_core::types::ColorTypeCode::Rgba
        } else {
            oripix_core::types::ColorTypeCode::Rgb
        },
        icc_profile: None,
        exif: None,
    };
    let req = crate::engine::CompressionConfig::lossless_png_request();
    oripix_core::png_codec::encode_frame_to_png(&frame, &req)
        .ok()
        .map(|(bytes, _, _)| bytes)
}

/// Copies an RGBA image (as `CF_DIB`) and optionally a staged compressed file path (`CF_HDROP`)
/// to the Windows clipboard.
pub fn copy_image_to_clipboard(
    rgba: &[u8],
    width: u32,
    height: u32,
    staged_file: Option<&Path>,
) -> Result<(), ClipboardCopyError> {
    let dib = encode_rgba_to_dib(rgba, width, height)
        .map_err(|_| ClipboardCopyError::InvalidImage)?;
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;
        use std::time::Duration;

        const CF_DIB: u32 = 8;
        const CF_HDROP: u32 = 15;
        const GMEM_MOVEABLE: u32 = 0x0002;

        #[link(name = "user32")]
        unsafe extern "system" {
            fn OpenClipboard(hwnd: isize) -> i32;
            fn EmptyClipboard() -> i32;
            fn SetClipboardData(format: u32, hmem: *mut c_void) -> *mut c_void;
            fn CloseClipboard() -> i32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
            fn GlobalLock(hmem: *mut c_void) -> *mut u8;
            fn GlobalUnlock(hmem: *mut c_void) -> i32;
            fn GlobalFree(hmem: *mut c_void) -> *mut c_void;
        }

        let mut opened = false;
        for attempt in 0..4 {
            if unsafe { OpenClipboard(0) } != 0 {
                opened = true;
                break;
            }
            if attempt < 3 {
                std::thread::sleep(Duration::from_millis(15));
            }
        }
        if !opened {
            return Err(ClipboardCopyError::OpenFailed);
        }

        struct ClipboardGuard;
        impl Drop for ClipboardGuard {
            fn drop(&mut self) {
                unsafe {
                    CloseClipboard();
                }
            }
        }
        let _guard = ClipboardGuard;

        unsafe { EmptyClipboard() };

        let set_global = |format: u32, payload: &[u8]| -> bool {
            let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, payload.len()) };
            if hmem.is_null() {
                return false;
            }
            let dst = unsafe { GlobalLock(hmem) };
            if dst.is_null() {
                unsafe { GlobalFree(hmem) };
                return false;
            }
            unsafe {
                std::ptr::copy_nonoverlapping(payload.as_ptr(), dst, payload.len());
                GlobalUnlock(hmem);
            }
            let res = unsafe { SetClipboardData(format, hmem) };
            if res.is_null() {
                unsafe { GlobalFree(hmem) };
                return false;
            }
            true
        };

        let ok_dib = set_global(CF_DIB, &dib);

        if let Some(file) = staged_file {
            // DROPFILES header (20 bytes) + UTF-16 double-null path
            let mut wide: Vec<u16> = file.as_os_str().encode_wide().collect();
            wide.push(0);
            wide.push(0);
            let mut drop_buf = Vec::with_capacity(20 + wide.len() * 2);
            drop_buf.extend_from_slice(&20u32.to_le_bytes()); // pFiles offset
            drop_buf.extend_from_slice(&0i32.to_le_bytes()); // pt.x
            drop_buf.extend_from_slice(&0i32.to_le_bytes()); // pt.y
            drop_buf.extend_from_slice(&0u32.to_le_bytes()); // fNC
            drop_buf.extend_from_slice(&1u32.to_le_bytes()); // fWide = TRUE
            for w in wide {
                drop_buf.extend_from_slice(&w.to_le_bytes());
            }
            let _ = set_global(CF_HDROP, &drop_buf);
        }

        if ok_dib {
            Ok(())
        } else {
            Err(ClipboardCopyError::WriteFailed)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (dib, staged_file);
        Err(ClipboardCopyError::OpenFailed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dib_encode_and_decode_roundtrip_preserves_rgba() {
        let w = 3u32;
        let h = 2u32;
        let rgba = vec![
            // Row 0
            10, 20, 30, 255, 40, 50, 60, 128, 70, 80, 90, 255,
            // Row 1
            100, 110, 120, 64, 130, 140, 150, 255, 200, 210, 220, 255,
        ];
        let dib = encode_rgba_to_dib(&rgba, w, h).unwrap();
        let (dw, dh, decoded) = decode_dib_to_rgba(&dib).unwrap();
        assert_eq!((dw, dh), (w, h));
        assert_eq!(decoded, rgba);
    }

    #[test]
    fn decode_dibv5_bitfields_with_alpha_and_top_down() {
        let w = 2u32;
        let h = 2u32;
        let mut dib = vec![0u8; 124 + (w * h * 4) as usize];
        dib[0..4].copy_from_slice(&124u32.to_le_bytes()); // BITMAPV5HEADER
        dib[4..8].copy_from_slice(&(w as i32).to_le_bytes());
        dib[8..12].copy_from_slice(&(-(h as i32)).to_le_bytes()); // top-down
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib[16..20].copy_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
        // Custom RGBA masks (R=low byte, G=byte1, B=byte2, A=byte3)
        dib[40..44].copy_from_slice(&0x0000_00FFu32.to_le_bytes());
        dib[44..48].copy_from_slice(&0x0000_FF00u32.to_le_bytes());
        dib[48..52].copy_from_slice(&0x00FF_0000u32.to_le_bytes());
        dib[52..56].copy_from_slice(&0xFF00_0000u32.to_le_bytes());

        let pixels = [
            [11u8, 22, 33, 44],
            [55, 66, 77, 88],
            [99, 111, 122, 200],
            [210, 220, 230, 255],
        ];
        for (idx, p) in pixels.iter().enumerate() {
            let off = 124 + idx * 4;
            dib[off..off + 4].copy_from_slice(p);
        }

        let (dw, dh, decoded) = decode_dib_to_rgba(&dib).unwrap();
        assert_eq!((dw, dh), (2, 2));
        assert_eq!(&decoded[0..4], &[11, 22, 33, 44]);
        assert_eq!(&decoded[12..16], &[210, 220, 230, 255]);
    }

    #[test]
    fn decode_24bit_and_zero_alpha_32bit_and_reject_truncated() {
        // 32-bit BI_RGB with all-zero alpha (GDI screenshot convention) -> promoted to opaque 255
        let mut dib32 = vec![0u8; 40 + 4];
        dib32[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib32[4..8].copy_from_slice(&1i32.to_le_bytes());
        dib32[8..12].copy_from_slice(&1i32.to_le_bytes());
        dib32[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib32[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib32[40..44].copy_from_slice(&[30, 20, 10, 0]); // BGR0
        let (_, _, px) = decode_dib_to_rgba(&dib32).unwrap();
        assert_eq!(px, vec![10, 20, 30, 255]);

        // 24-bit BI_RGB with 1-pixel width (4-byte row padding)
        let mut dib24 = vec![0u8; 40 + 4];
        dib24[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib24[4..8].copy_from_slice(&1i32.to_le_bytes());
        dib24[8..12].copy_from_slice(&1i32.to_le_bytes());
        dib24[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib24[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib24[40..43].copy_from_slice(&[90, 80, 70]); // BGR
        let (_, _, px24) = decode_dib_to_rgba(&dib24).unwrap();
        assert_eq!(px24, vec![70, 80, 90, 255]);

        // Truncated DIB rejected cleanly
        assert!(decode_dib_to_rgba(&[0u8; 10]).is_err());
        assert!(decode_dib_to_rgba(&dib32[..42]).is_err());
    }
}
