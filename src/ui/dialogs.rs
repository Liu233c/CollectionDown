use std::path::Path;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName, ShellExecuteW,
    FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub fn pick_qr_image_file(owner: HWND) -> Option<String> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        dlg.SetOptions(FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST).ok()?;
        let title = HSTRING::from("选择包含二维码的图片");
        let _ = dlg.SetTitle(&title);
        let n1 = HSTRING::from("二维码图片 (*.png;*.jpg;*.jpeg;*.webp;*.bmp)");
        let p1 = HSTRING::from("*.png;*.jpg;*.jpeg;*.webp;*.bmp");
        let spec = [COMDLG_FILTERSPEC {
            pszName: PCWSTR(n1.as_ptr()),
            pszSpec: PCWSTR(p1.as_ptr()),
        }];
        let _ = dlg.SetFileTypes(&spec);
        if dlg.Show(Some(owner)).is_err() {
            return None;
        }
        let item = dlg.GetResult().ok()?;
        let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = pw.to_string().ok();
        CoTaskMemFree(Some(pw.0 as _));
        s
    }
}

pub fn pick_folder(owner: HWND, initial_dir: &str) -> Option<String> {
    unsafe {
        let dlg: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
        dlg.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
            .ok()?;
        let title = HSTRING::from("选择文件保存目录");
        let _ = dlg.SetTitle(&title);
        if !initial_dir.trim().is_empty() && Path::new(initial_dir).is_dir() {
            let init_w = HSTRING::from(initial_dir);
            if let Ok(folder_item) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(&init_w, None)
            {
                let _ = dlg.SetFolder(&folder_item);
            }
        }
        if dlg.Show(Some(owner)).is_err() {
            return None;
        }
        let item = dlg.GetResult().ok()?;
        let pw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = pw.to_string().ok();
        CoTaskMemFree(Some(pw.0 as _));
        s
    }
}

pub fn open_shell_target(owner: HWND, target: &str) {
    let verb = HSTRING::from("open");
    let file = HSTRING::from(target);
    unsafe {
        let _ = ShellExecuteW(
            Some(owner),
            &verb,
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub enum ClipboardPayload {
    Text(String),
    ImageBgra { w: u32, h: u32, bgra: Vec<u8> },
}

pub fn read_clipboard_payload(owner: HWND) -> Option<ClipboardPayload> {
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, GetDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, HBITMAP,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    use windows::Win32::System::Ole::{CF_BITMAP, CF_UNICODETEXT};

    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return None;
        }
        let result = if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
            if let Ok(handle) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
                let ptr = GlobalLock(windows::Win32::Foundation::HGLOBAL(handle.0 as _)) as *const u16;
                if !ptr.is_null() {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 && len < 8192 {
                        len += 1;
                    }
                    let text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                    let _ = GlobalUnlock(windows::Win32::Foundation::HGLOBAL(handle.0 as _));
                    if !text.trim().is_empty() {
                        Some(ClipboardPayload::Text(text.trim().to_string()))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            }
        } else if IsClipboardFormatAvailable(CF_BITMAP.0 as u32).is_ok() {
            if let Ok(handle) = GetClipboardData(CF_BITMAP.0 as u32) {
                let hbmp = HBITMAP(handle.0 as _);
                let hdc = CreateCompatibleDC(None);
                if !hdc.is_invalid() {
                    let mut bi = BITMAPINFO::default();
                    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                    let ok_hdr = GetDIBits(hdc, hbmp, 0, 0, None, &mut bi, DIB_RGB_COLORS);
                    let w = bi.bmiHeader.biWidth.unsigned_abs();
                    let h = bi.bmiHeader.biHeight.unsigned_abs();
                    let out = if ok_hdr != 0 && w > 0 && h > 0 && w <= 8192 && h <= 8192 {
                        bi.bmiHeader.biWidth = w as i32;
                        bi.bmiHeader.biHeight = -(h as i32); // top-down BGRA
                        bi.bmiHeader.biPlanes = 1;
                        bi.bmiHeader.biBitCount = 32;
                        bi.bmiHeader.biCompression = BI_RGB.0;
                        let mut bgra = vec![0u8; (w * h * 4) as usize];
                        let lines = GetDIBits(
                            hdc,
                            hbmp,
                            0,
                            h,
                            Some(bgra.as_mut_ptr() as _),
                            &mut bi,
                            DIB_RGB_COLORS,
                        );
                        if lines > 0 {
                            Some(ClipboardPayload::ImageBgra { w, h, bgra })
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let _ = DeleteDC(hdc);
                    out
                } else {
                    None
                }
            } else {
                None
            }
        } else {
            None
        };
        let _ = CloseClipboard();
        result
    }
}
