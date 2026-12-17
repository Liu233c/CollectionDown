use crate::ui::gfx::Rect;
use crate::ui::theme::ThemePalette;
use std::time::Instant;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateFontW, CreateSolidBrush, DeleteObject, SetBkColor, SetTextColor, HBRUSH, HFONT,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, FF_DONTCARE,
    OUT_DEFAULT_PRECIS,
};
use windows::Win32::UI::Controls::{EM_GETSEL, EM_SETSEL};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_RETURN,
    VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DestroyWindow, GetWindowTextLengthW, GetWindowTextW,
    MoveWindow, PostMessageW, SendMessageW, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowTextW, ShowWindow, ES_AUTOHSCROLL, GWLP_WNDPROC, LWA_ALPHA, SW_HIDE, SW_SHOWNA,
    WM_APP, WM_CHAR, WM_CUT, WM_FONTCHANGE, WM_IME_COMPOSITION, WM_IME_ENDCOMPOSITION, WM_KEYDOWN,
    WM_KEYUP, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PASTE,
    WM_SETFONT, WM_UNDO, WS_CHILD, WS_EX_LAYERED, WS_TABSTOP,
};

pub const WM_EDIT_SPECIAL_KEY: u32 = WM_APP + 2;
pub const WM_EDIT_BLUR: u32 = WM_APP + 3;
pub const WM_EDIT_REDRAW: u32 = WM_APP + 12;
pub const WM_EDIT_LBUTTONDOWN: u32 = WM_APP + 13;
pub const WM_EDIT_LBUTTONDRAG: u32 = WM_APP + 14;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum InputId {
    ParseUrl,
    SavePath,
    SearchKeyword,
}

pub struct NativeEditHost {
    parent: HWND,
    pub edit_hwnd: HWND,
    pub active: Option<InputId>,
    font: HFONT,
    bg_brush: HBRUSH,
    bg_rgb: u32,
    fg_rgb: u32,
    dpi: f32,
    suppress_change: bool,
    pub last_rect: Rect,
    pub last_scroll_x: f32,
    pub caret_visible: bool,
    pub last_caret_reset: Instant,
}

static mut ORIG_EDIT_PROC: isize = 0;
static mut PARENT_FOR_SUBCLASS: HWND = HWND(std::ptr::null_mut());

unsafe extern "system" fn edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let mut notify_redraw = false;
    match msg {
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            // Support Ctrl+A select all in single-line Win32 EDIT
            if vk == b'A' as u16 && (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0 {
                SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
                if !PARENT_FOR_SUBCLASS.0.is_null() {
                    let _ = PostMessageW(Some(PARENT_FOR_SUBCLASS), WM_EDIT_REDRAW, WPARAM(0), LPARAM(0));
                }
                return LRESULT(0);
            }
            if vk == VK_RETURN.0
                || vk == VK_ESCAPE.0
                || vk == VK_TAB.0
                || vk == VK_UP.0
                || vk == VK_DOWN.0
            {
                let _ = PostMessageW(
                    Some(PARENT_FOR_SUBCLASS),
                    WM_EDIT_SPECIAL_KEY,
                    wparam,
                    lparam,
                );
                if vk == VK_RETURN.0 || vk == VK_TAB.0 || vk == VK_ESCAPE.0 {
                    return LRESULT(0);
                }
            }
            notify_redraw = true;
        }
        WM_CHAR => {
            // Suppress Ctrl+A beep (0x01) and Enter/Tab
            if wparam.0 == 0x01
                || wparam.0 == '\r' as usize
                || wparam.0 == '\n' as usize
                || wparam.0 == '\t' as usize
            {
                return LRESULT(0);
            }
            notify_redraw = true;
        }
        WM_LBUTTONDOWN => {
            let _ = SetFocus(Some(hwnd));
            SetCapture(hwnd);
            if !PARENT_FOR_SUBCLASS.0.is_null() {
                let _ = PostMessageW(
                    Some(PARENT_FOR_SUBCLASS),
                    WM_EDIT_LBUTTONDOWN,
                    wparam,
                    lparam,
                );
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let _ = ReleaseCapture();
            if !PARENT_FOR_SUBCLASS.0.is_null() {
                let _ = PostMessageW(Some(PARENT_FOR_SUBCLASS), WM_EDIT_REDRAW, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        WM_LBUTTONDBLCLK => {
            SendMessageW(hwnd, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            if !PARENT_FOR_SUBCLASS.0.is_null() {
                let _ = PostMessageW(Some(PARENT_FOR_SUBCLASS), WM_EDIT_REDRAW, WPARAM(0), LPARAM(0));
            }
            return LRESULT(0);
        }
        WM_MOUSEMOVE if (wparam.0 & 1) != 0 => {
            if !PARENT_FOR_SUBCLASS.0.is_null() {
                let _ = PostMessageW(
                    Some(PARENT_FOR_SUBCLASS),
                    WM_EDIT_LBUTTONDRAG,
                    wparam,
                    lparam,
                );
            }
            return LRESULT(0);
        }
        WM_KEYUP | WM_IME_COMPOSITION | WM_IME_ENDCOMPOSITION | WM_PASTE | WM_CUT | WM_UNDO => {
            notify_redraw = true;
        }
        m if m == EM_SETSEL => {
            notify_redraw = true;
        }
        WM_KILLFOCUS => {
            let _ = PostMessageW(Some(PARENT_FOR_SUBCLASS), WM_EDIT_BLUR, wparam, lparam);
        }
        _ => {}
    }
    let orig: windows::Win32::UI::WindowsAndMessaging::WNDPROC =
        std::mem::transmute(ORIG_EDIT_PROC);
    let res = CallWindowProcW(orig, hwnd, msg, wparam, lparam);
    if notify_redraw && !PARENT_FOR_SUBCLASS.0.is_null() {
        let _ = PostMessageW(
            Some(PARENT_FOR_SUBCLASS),
            WM_EDIT_REDRAW,
            WPARAM(0),
            LPARAM(0),
        );
    }
    res
}

impl NativeEditHost {
    pub fn new(parent: HWND, dpi: f32, pal: &ThemePalette) -> Self {
        let cls = HSTRING::from("EDIT");
        let empty = HSTRING::from("");
        let edit_hwnd = unsafe {
            let h = CreateWindowExW(
                WS_EX_LAYERED,
                &cls,
                &empty,
                WS_CHILD
                    | WS_TABSTOP
                    | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
                0,
                0,
                10,
                10,
                Some(parent),
                Some(windows::Win32::UI::WindowsAndMessaging::HMENU(1001 as _)),
                None,
                None,
            )
            .unwrap_or_default();
            if !h.is_invalid() {
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), 1, LWA_ALPHA);
            }
            h
        };
        unsafe {
            PARENT_FOR_SUBCLASS = parent;
            let prev = SetWindowLongPtrW(
                edit_hwnd,
                GWLP_WNDPROC,
                edit_subclass_proc as *const () as isize,
            );
            ORIG_EDIT_PROC = prev;
        }
        let mut host = Self {
            parent,
            edit_hwnd,
            active: None,
            font: HFONT::default(),
            bg_brush: HBRUSH::default(),
            bg_rgb: 0,
            fg_rgb: 0,
            dpi,
            suppress_change: false,
            last_rect: Rect::default(),
            last_scroll_x: 0.0,
            caret_visible: true,
            last_caret_reset: Instant::now(),
        };
        host.apply_theme(dpi, pal);
        let _ = unsafe { ShowWindow(edit_hwnd, SW_HIDE) };
        host
    }

    pub fn apply_theme(&mut self, dpi: f32, pal: &ThemePalette) {
        if (dpi - self.dpi).abs() > 0.1 || self.font.is_invalid() {
            self.dpi = dpi;
            if !self.font.is_invalid() {
                unsafe {
                    let _ = DeleteObject(self.font.into());
                }
            }
            let px = -((14.0 * dpi / 96.0).round() as i32);
            let fname = HSTRING::from("Microsoft YaHei UI");
            self.font = unsafe {
                CreateFontW(
                    px,
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    DEFAULT_PITCH.0 as u32 | FF_DONTCARE.0 as u32,
                    PCWSTR(fname.as_ptr()),
                )
            };
            unsafe {
                SendMessageW(
                    self.edit_hwnd,
                    WM_SETFONT,
                    Some(WPARAM(self.font.0 as usize)),
                    Some(LPARAM(1)),
                );
            }
        }
        self.bg_rgb = pal.edit_bg_rgb;
        self.fg_rgb = pal.edit_fg_rgb;
        if !self.bg_brush.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.bg_brush.into());
            }
        }
        self.bg_brush = unsafe { CreateSolidBrush(COLORREF(self.bg_rgb)) };
        unsafe {
            let _ = SendMessageW(self.edit_hwnd, WM_FONTCHANGE, None, None);
        }
    }

    pub fn focus_input(&mut self, id: InputId, text: &str, rect: Rect) {
        let same = self.active == Some(id);
        self.active = Some(id);
        self.reset_caret_blink();
        self.position_only(rect);
        if !same {
            self.set_text_silently(text);
            unsafe {
                let _ = ShowWindow(self.edit_hwnd, SW_SHOWNA);
                let _ = SetFocus(Some(self.edit_hwnd));
                let len = text.encode_utf16().count();
                SendMessageW(
                    self.edit_hwnd,
                    EM_SETSEL,
                    Some(WPARAM(len)),
                    Some(LPARAM(len as isize)),
                );
            }
        } else {
            unsafe {
                let _ = ShowWindow(self.edit_hwnd, SW_SHOWNA);
                let _ = SetFocus(Some(self.edit_hwnd));
            }
        }
    }

    pub fn position_only(&mut self, rect: Rect) {
        if self.active.is_none() {
            return;
        }
        let scale = self.dpi / 96.0;
        let x = (rect.x * scale).round() as i32;
        let y = (rect.y * scale).round() as i32;
        let w = (rect.w * scale).round().max(10.0) as i32;
        let h = (rect.h * scale).round().max(16.0) as i32;
        if (self.last_rect.x - rect.x).abs() > 0.4
            || (self.last_rect.y - rect.y).abs() > 0.4
            || (self.last_rect.w - rect.w).abs() > 0.4
            || (self.last_rect.h - rect.h).abs() > 0.4
        {
            self.last_rect = rect;
            unsafe {
                let _ = MoveWindow(self.edit_hwnd, x, y, w, h, true);
            }
        }
    }

    pub fn set_text_silently(&mut self, text: &str) {
        self.suppress_change = true;
        let w = HSTRING::from(text);
        unsafe {
            let _ = SetWindowTextW(self.edit_hwnd, &w);
            let len = text.encode_utf16().count();
            SendMessageW(
                self.edit_hwnd,
                EM_SETSEL,
                Some(WPARAM(len)),
                Some(LPARAM(len as isize)),
            );
        }
        self.suppress_change = false;
        self.reset_caret_blink();
    }

    pub fn reset_caret_blink(&mut self) {
        self.caret_visible = true;
        self.last_caret_reset = Instant::now();
    }

    pub fn set_selection(&mut self, start: u32, end: u32) {
        unsafe {
            SendMessageW(
                self.edit_hwnd,
                EM_SETSEL,
                Some(WPARAM(start as usize)),
                Some(LPARAM(end as isize)),
            );
        }
        self.reset_caret_blink();
    }

    pub fn get_selection(&self) -> (u32, u32) {
        let mut s = 0u32;
        let mut e = 0u32;
        unsafe {
            SendMessageW(
                self.edit_hwnd,
                EM_GETSEL,
                Some(WPARAM(&mut s as *mut u32 as usize)),
                Some(LPARAM(&mut e as *mut u32 as isize)),
            );
        }
        (s, e)
    }

    pub fn get_text(&self) -> String {
        unsafe {
            let len = GetWindowTextLengthW(self.edit_hwnd);
            if len <= 0 {
                return String::new();
            }
            let mut buf = vec![0u16; (len + 1) as usize];
            let read = GetWindowTextW(self.edit_hwnd, &mut buf);
            String::from_utf16_lossy(&buf[..read as usize])
        }
    }

    pub fn is_suppressed(&self) -> bool {
        self.suppress_change
    }

    pub fn hide(&mut self) {
        if self.active.take().is_some() {
            self.last_rect = Rect::default();
            unsafe {
                let _ = ShowWindow(self.edit_hwnd, SW_HIDE);
            }
        }
    }

    pub fn handle_ctl_color_edit(&self, hdc: windows::Win32::Graphics::Gdi::HDC) -> LRESULT {
        unsafe {
            SetTextColor(hdc, COLORREF(self.fg_rgb));
            SetBkColor(hdc, COLORREF(self.bg_rgb));
            LRESULT(self.bg_brush.0 as isize)
        }
    }

    pub fn clear_focus_to_parent(&mut self) {
        self.hide();
        unsafe {
            let _ = SetFocus(Some(self.parent));
        }
    }

    pub fn destroy(&mut self) {
        unsafe {
            if !self.edit_hwnd.is_invalid() {
                let _ = DestroyWindow(self.edit_hwnd);
            }
            if !self.font.is_invalid() {
                let _ = DeleteObject(self.font.into());
            }
            if !self.bg_brush.is_invalid() {
                let _ = DeleteObject(self.bg_brush.into());
            }
        }
    }
}
