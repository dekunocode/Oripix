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
}

/// Reads either copied file paths (`CF_HDROP`) or an image (`PNG` / `CF_DIB`) from the Windows clipboard.
pub fn read_clipboard_image_or_files() -> ClipboardPaste {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;

        const CF_DIB: u32 = 8;
        const CF_HDROP: u32 = 15;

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

        if unsafe { OpenClipboard(0) } == 0 {
            return ClipboardPaste::Empty;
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
                if !ptr.is_null() && size > 8 {
                    let bytes = unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec();
                    unsafe { GlobalUnlock(hmem) };
                    return ClipboardPaste::ImagePng(bytes);
                }
            }
        }

        // 3) CF_DIB (wrap into BMP file header, then convert via image/oripix-core)
        if unsafe { IsClipboardFormatAvailable(CF_DIB) } != 0 {
            let hmem = unsafe { GetClipboardData(CF_DIB) };
            if !hmem.is_null() {
                let size = unsafe { GlobalSize(hmem) };
                let ptr = unsafe { GlobalLock(hmem) };
                if !ptr.is_null() && size >= 40 {
                    let dib = unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec();
                    unsafe { GlobalUnlock(hmem) };
                    if let Some(png_bytes) = dib_to_png(&dib) {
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

#[cfg(target_os = "windows")]
fn dib_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes(dib[0..4].try_into().ok()?);
    let bpp = u16::from_le_bytes(dib[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(dib[16..20].try_into().ok()?);
    let colors_used = u32::from_le_bytes(dib[32..36].try_into().ok()?);

    let palette_bytes = if bpp <= 8 {
        let count = if colors_used > 0 {
            colors_used
        } else {
            1u32 << bpp
        };
        count * 4
    } else if header_size == 40 && compression == 3 {
        12 // BI_BITFIELDS masks
    } else {
        0
    };

    let pixel_offset = 14u32.checked_add(header_size)?.checked_add(palette_bytes)?;
    let file_size = 14u32.checked_add(dib.len() as u32)?;

    let mut bmp = Vec::with_capacity(file_size as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&file_size.to_le_bytes());
    bmp.extend_from_slice(&0u32.to_le_bytes());
    bmp.extend_from_slice(&pixel_offset.to_le_bytes());
    bmp.extend_from_slice(dib);

    let decoded = crate::engine::decode_rgba(&bmp).ok()?;
    let frame = oripix_core::decoded::DecodedFrame {
        width: decoded.width,
        height: decoded.height,
        rgba: decoded.rgba,
        has_alpha: true,
        original_color_type: oripix_core::types::ColorTypeCode::Rgba,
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
) -> bool {
    if width == 0 || height == 0 || rgba.len() < (width as usize * height as usize * 4) {
        return false;
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        use std::os::windows::ffi::OsStrExt;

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

        // Build 32-bit BGRA bottom-up BITMAPINFOHEADER + pixels.
        let pixel_bytes = (width as usize) * (height as usize) * 4;
        let dib_size = 40 + pixel_bytes;
        let mut dib = Vec::with_capacity(dib_size);
        dib.extend_from_slice(&40u32.to_le_bytes()); // biSize
        dib.extend_from_slice(&(width as i32).to_le_bytes()); // biWidth
        dib.extend_from_slice(&(height as i32).to_le_bytes()); // biHeight (positive = bottom-up)
        dib.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
        dib.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
        dib.extend_from_slice(&0u32.to_le_bytes()); // biCompression (BI_RGB)
        dib.extend_from_slice(&(pixel_bytes as u32).to_le_bytes()); // biSizeImage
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

        if unsafe { OpenClipboard(0) } == 0 {
            return false;
        }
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

        unsafe { CloseClipboard() };
        ok_dib
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = staged_file;
        false
    }
}
