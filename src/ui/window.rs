use crate::bili::api::{self, ParsedCollection};
use crate::bili::downloader::{
    self, build_unique_path, pick_image_extension, DownloadStatus, DownloadTaskSpec,
};
use crate::core::{qr, sanitize_filename, settings};
use crate::ui::anim::{Curve, GrowlKind, Tween};
use crate::ui::dialogs::{
    open_shell_target, pick_folder, pick_qr_image_file, read_clipboard_payload, ClipboardPayload,
};
use crate::ui::gfx::{fetch_and_decode_image, FontKind, Gfx, Rect, TextAlign, VAlign};
use crate::ui::overlays;
use crate::ui::pages::parse;
use crate::ui::state::{
    Action, AppEvent, AppState, ComboKind, DownloadTaskItem, HitRegistry, MediaFilter, ModalKind,
    SearchFilter, ToggleId,
};
use crate::ui::text_input::{
    InputId, NativeEditHost, WM_EDIT_BLUR, WM_EDIT_LBUTTONDRAG, WM_EDIT_LBUTTONDOWN,
    WM_EDIT_REDRAW, WM_EDIT_SPECIAL_KEY,
};
use crate::ui::theme::{lerp_color, palette, resolve_is_dark, rgba, with_alpha, ThemePalette};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmFlush, DwmSetWindowAttribute, DWMWINDOWATTRIBUTE,
    DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, FillRect, GetMonitorInfoW, GetStockObject, MonitorFromWindow,
    ScreenToClient, UpdateWindow, BLACK_BRUSH, HBRUSH, HDC, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_ESCAPE, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_SHIFT,
};
use windows::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const WM_APP_EVENT: u32 = WM_APP + 1;
pub const WM_VSYNC_TICK: u32 = WM_APP + 4;
const IDT_PERIODIC: usize = 2;
const IDT_CARET_BLINK: usize = 7;

const WND_CLASS: &str = "CollectionDownRustWnd";
const TITLEBAR_H: f32 = 42.0;

const HELP_SCREENSHOT_BYTES: &[u8] = include_bytes!("../../assets/Screenshot.jpg");
const NO_IMAGE_BYTES: &[u8] = include_bytes!("../../assets/NoImage.png");

struct VsyncPacer {
    active: Arc<(Mutex<bool>, Condvar)>,
    tick_pending: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl VsyncPacer {
    fn new(hwnd_raw: usize) -> Self {
        let active = Arc::new((Mutex::new(false), Condvar::new()));
        let tick_pending = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));

        let act_c = Arc::clone(&active);
        let pend_c = Arc::clone(&tick_pending);
        let stop_c = Arc::clone(&stop);

        let thread = std::thread::Builder::new()
            .name("dwm-vsync-pacer".into())
            .spawn(move || {
                while !stop_c.load(Ordering::Acquire) {
                    {
                        let (lk, cvar) = &*act_c;
                        let mut g = lk.lock().unwrap();
                        while !*g && !stop_c.load(Ordering::Acquire) {
                            g = cvar.wait(g).unwrap();
                        }
                    }
                    if stop_c.load(Ordering::Acquire) {
                        break;
                    }
                    let flushed = unsafe { DwmFlush().is_ok() };
                    if !flushed {
                        std::thread::sleep(Duration::from_millis(8));
                    }
                    if stop_c.load(Ordering::Acquire) {
                        break;
                    }
                    if !pend_c.swap(true, Ordering::AcqRel) {
                        unsafe {
                            let _ = PostMessageW(
                                Some(HWND(hwnd_raw as _)),
                                WM_VSYNC_TICK,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                }
            })
            .ok();

        Self {
            active,
            tick_pending,
            stop,
            thread,
        }
    }

    fn set_active(&self, on: bool) {
        let (lk, cvar) = &*self.active;
        let mut g = lk.lock().unwrap();
        if *g != on {
            *g = on;
            if on {
                cvar.notify_one();
            }
        }
    }

    fn ack_tick(&self) {
        self.tick_pending.store(false, Ordering::Release);
    }

    fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        {
            let (lk, cvar) = &*self.active;
            let mut g = lk.lock().unwrap();
            *g = false;
            cvar.notify_all();
        }
        if let Some(h) = self.thread.take() {
            let _ = h.join();
        }
    }
}

fn post_event(tx: &Sender<AppEvent>, hwnd_raw: usize, ev: AppEvent) {
    let _ = tx.send(ev);
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd_raw as _)),
            WM_APP_EVENT,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

fn loword_i16(lp: LPARAM) -> i16 {
    (lp.0 & 0xFFFF) as u16 as i16
}

fn hiword_i16(lp: LPARAM) -> i16 {
    ((lp.0 >> 16) & 0xFFFF) as u16 as i16
}

pub struct MainWindow {
    hwnd: HWND,
    gfx: Gfx,
    st: AppState,
    evt_rx: Receiver<AppEvent>,
    hits: HitRegistry,
    edit_host: NativeEditHost,
    vsync: VsyncPacer,
    img_sem: Arc<Semaphore>,
    dpi: f32,
    dirty: bool,
    vsync_active: bool,
    last_render_at: Instant,
    last_anim_tick: Instant,
    tracking_leave: bool,
    mouse_down_action: Option<Action>,
    last_card_click: Option<(usize, Instant)>,
    edit_drag_anchor: u32,
    cloaked: bool,
    mica_enabled: bool,
}

impl MainWindow {
    pub fn run(rt: tokio::runtime::Handle) -> windows::core::Result<()> {
        let cls_name = HSTRING::from(WND_CLASS);
        let hinst = unsafe { GetModuleHandleW(None)? };
        let hicon = unsafe {
            LoadImageW(
                Some(hinst.into()),
                PCWSTR(1 as _),
                IMAGE_ICON,
                0,
                0,
                LR_DEFAULTSIZE | LR_SHARED,
            )
            .ok()
            .map(|h| HICON(h.0))
            .unwrap_or_default()
        };

        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(Self::wnd_proc),
            hInstance: hinst.into(),
            hIcon: hicon,
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            hbrBackground: unsafe { HBRUSH(GetStockObject(BLACK_BRUSH).0) },
            lpszClassName: PCWSTR(cls_name.as_ptr()),
            hIconSm: hicon,
            ..Default::default()
        };
        unsafe {
            RegisterClassExW(&wc);
        }

        let cfg = settings::get();
        let sys_dpi = unsafe { GetDpiForSystem() as f32 }.max(96.0);
        let sys_scale = sys_dpi / 96.0;
        let mut wa = RECT::default();
        unsafe {
            let _ = SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some(&mut wa as *mut _ as *mut _),
                Default::default(),
            );
        }
        let max_w = (wa.right - wa.left).max(880);
        let max_h = (wa.bottom - wa.top).max(620);
        let min_w = ((880.0 * sys_scale).round() as i32).min(max_w);
        let min_h = ((620.0 * sys_scale).round() as i32).min(max_h);
        let (req_w, req_h) = if cfg.has_saved_window_size {
            (
                cfg.window_width.clamp(min_w, max_w),
                cfg.window_height.clamp(min_h, max_h),
            )
        } else {
            (min_w, min_h)
        };
        let sx = wa.left + ((wa.right - wa.left - req_w) / 2).max(0);
        let sy = wa.top + ((wa.bottom - wa.top - req_h) / 2).max(0);

        let title = HSTRING::from("CollectionDown");
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                &cls_name,
                &title,
                WINDOW_STYLE(
                    WS_OVERLAPPED.0
                        | WS_CAPTION.0
                        | WS_THICKFRAME.0
                        | WS_MINIMIZEBOX.0
                        | WS_MAXIMIZEBOX.0,
                ),
                sx,
                sy,
                req_w,
                req_h,
                None,
                None,
                Some(hinst.into()),
                None,
            )?
        };

        unsafe {
            DragAcceptFiles(hwnd, true);
        }

        // Cloak briefly until first Direct2D frame presents (zero white flash)
        let cloak_val: u32 = 1;
        let mica_enabled = unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(13), // DWMWA_CLOAK
                &cloak_val as *const _ as *const _,
                4,
            );
            let corner_pref: u32 = 2; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(33), // DWMWA_WINDOW_CORNER_PREFERENCE
                &corner_pref as *const _ as *const _,
                4,
            );
            let margins = MARGINS {
                cxLeftWidth: -1,
                cxRightWidth: -1,
                cyTopHeight: -1,
                cyBottomHeight: -1,
            };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            let backdrop: u32 = 2; // DWMSBT_MAINWINDOW (Win11 Mica)
            let mut mica_enabled = DwmSetWindowAttribute(
                hwnd,
                DWMWINDOWATTRIBUTE(38), // DWMWA_SYSTEMBACKDROP_TYPE
                &backdrop as *const _ as *const _,
                4,
            )
            .is_ok();
            if !mica_enabled {
                let legacy_mica: u32 = 1; // DWMWA_MICA_EFFECT (Win11 21H2)
                mica_enabled = DwmSetWindowAttribute(
                    hwnd,
                    DWMWINDOWATTRIBUTE(1029),
                    &legacy_mica as *const _ as *const _,
                    4,
                )
                .is_ok();
            }
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            mica_enabled
        };

        let dpi = unsafe { GetDpiForWindow(hwnd) as f32 }.max(96.0);
        let gfx = Gfx::new(hwnd, dpi)?;
        let (evt_tx, evt_rx) = mpsc::channel();
        let mut st = AppState::new(rt, evt_tx, hwnd);
        st.is_dark = resolve_is_dark();

        st.help_screenshot = gfx.decode_bitmap_from_bytes(HELP_SCREENSHOT_BYTES, 720);
        st.no_image_bmp = gfx.decode_bitmap_from_bytes(NO_IMAGE_BYTES, 512);

        let pal = palette(st.is_dark);
        let edit_host = NativeEditHost::new(hwnd, dpi, &pal);

        let dark_val: u32 = if st.is_dark { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_val as *const _ as *const _,
                4,
            );
        }

        let now = Instant::now();
        let app = Box::new(Self {
            hwnd,
            gfx,
            st,
            evt_rx,
            hits: HitRegistry::default(),
            edit_host,
            vsync: VsyncPacer::new(hwnd.0 as usize),
            img_sem: Arc::new(Semaphore::new(6)),
            dpi,
            dirty: false,
            vsync_active: false,
            last_render_at: now - Duration::from_secs(1),
            last_anim_tick: now,
            tracking_leave: false,
            mouse_down_action: None,
            last_card_click: None,
            edit_drag_anchor: 0,
            cloaked: true,
            mica_enabled,
        });

        let raw_ptr = Box::into_raw(app);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw_ptr as isize);
            SetTimer(Some(hwnd), IDT_PERIODIC, 250, None);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = UpdateWindow(hwnd);
            (&mut *raw_ptr).render();
        }

        let mut msg = MSG::default();
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(raw_ptr));
        }
        Ok(())
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_NCCALCSIZE && wparam.0 != 0 && lparam.0 != 0 {
            let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
            if IsZoomed(hwnd).as_bool() {
                let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                    params.rgrc[0] = mi.rcWork;
                }
            }
            return LRESULT(0);
        }
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Self;
        if ptr.is_null() {
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let this = &mut *ptr;
        this.handle_msg(hwnd, msg, wparam, lparam)
    }

    fn client_logical_rect(&self) -> Rect {
        let (w, h) = self.gfx.logical_size();
        Rect::new(0.0, 0.0, w, h)
    }

    fn title_right_rects(&self, w: f32) -> (Rect, Rect, Rect, Rect) {
        let bw = 46.0;
        let close_r = Rect::new(w - bw, 0.0, bw, TITLEBAR_H);
        let max_r = Rect::new(w - bw * 2.0, 0.0, bw, TITLEBAR_H);
        let min_r = Rect::new(w - bw * 3.0, 0.0, bw, TITLEBAR_H);
        let settings_r = Rect::new(w - bw * 3.0 - 40.0, 4.0, 34.0, TITLEBAR_H - 8.0);
        (settings_r, min_r, max_r, close_r)
    }

    fn handle_msg(&mut self, hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        unsafe {
            match msg {
                WM_GETMINMAXINFO => {
                    let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
                    let scale = self.dpi / 96.0;
                    mmi.ptMinTrackSize.x = (880.0 * scale).round() as i32;
                    mmi.ptMinTrackSize.y = (620.0 * scale).round() as i32;
                    LRESULT(0)
                }
                WM_NCCALCSIZE => {
                    if wparam.0 != 0 && lparam.0 != 0 {
                        let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                        if IsZoomed(hwnd).as_bool() {
                            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                            let mut mi = MONITORINFO {
                                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                                ..Default::default()
                            };
                            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                                params.rgrc[0] = mi.rcWork;
                            }
                        }
                        return LRESULT(0);
                    }
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                }
                WM_NCHITTEST => {
                    let pt_screen = POINT {
                        x: loword_i16(lparam) as i32,
                        y: hiword_i16(lparam) as i32,
                    };
                    let mut pt_client = pt_screen;
                    let _ = ScreenToClient(hwnd, &mut pt_client);
                    let scale = self.dpi / 96.0;
                    let lx = pt_client.x as f32 / scale;
                    let ly = pt_client.y as f32 / scale;
                    let (w, h) = self.gfx.logical_size();

                    if !IsZoomed(hwnd).as_bool() {
                        let b = 6.0f32;
                        let left = lx < b;
                        let right = lx >= w - b;
                        let top = ly < 4.0;
                        let bottom = ly >= h - b;
                        if top && left {
                            return LRESULT(HTTOPLEFT as isize);
                        }
                        if top && right {
                            return LRESULT(HTTOPRIGHT as isize);
                        }
                        if bottom && left {
                            return LRESULT(HTBOTTOMLEFT as isize);
                        }
                        if bottom && right {
                            return LRESULT(HTBOTTOMRIGHT as isize);
                        }
                        if left {
                            return LRESULT(HTLEFT as isize);
                        }
                        if right {
                            return LRESULT(HTRIGHT as isize);
                        }
                        if top {
                            return LRESULT(HTTOP as isize);
                        }
                        if bottom {
                            return LRESULT(HTBOTTOM as isize);
                        }
                    }

                    if ly >= 0.0 && ly < TITLEBAR_H {
                        let (set_r, min_r, max_r, close_r) = self.title_right_rects(w);
                        if set_r.contains(lx, ly)
                            || min_r.contains(lx, ly)
                            || max_r.contains(lx, ly)
                            || close_r.contains(lx, ly)
                            || self.st.modal.is_some()
                        {
                            return LRESULT(HTCLIENT as isize);
                        }
                        return LRESULT(HTCAPTION as isize);
                    }
                    LRESULT(HTCLIENT as isize)
                }
                WM_SIZE => {
                    let nw = (lparam.0 & 0xFFFF) as u32;
                    let nh = ((lparam.0 >> 16) & 0xFFFF) as u32;
                    if nw > 0 && nh > 0 && wparam.0 != SIZE_MINIMIZED as usize {
                        let _ = self.gfx.resize(nw, nh, self.dpi);
                        if !IsZoomed(hwnd).as_bool() {
                            settings::save_window_size(nw as i32, nh as i32);
                        }
                        self.render();
                    }
                    LRESULT(0)
                }
                WM_DPICHANGED => {
                    let new_dpi = (wparam.0 & 0xFFFF) as f32;
                    self.dpi = new_dpi.max(96.0);
                    let suggested = &*(lparam.0 as *const RECT);
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        suggested.left,
                        suggested.top,
                        suggested.right - suggested.left,
                        suggested.bottom - suggested.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    self.gfx.dpi = self.dpi;
                    let pal = palette(self.st.is_dark);
                    self.edit_host.apply_theme(self.dpi, &pal);
                    self.render();
                    LRESULT(0)
                }
                WM_ACTIVATE => {
                    let active = (wparam.0 & 0xFFFF) != WA_INACTIVE as usize;
                    if self.st.window_active != active {
                        self.st.window_active = active;
                        self.schedule_render();
                    }
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                }
                WM_SETTINGCHANGE => {
                    if settings::get().theme == "Default" {
                        self.apply_theme_to_window();
                        self.render();
                    }
                    LRESULT(0)
                }
                WM_ERASEBKGND => LRESULT(1),
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let hdc = BeginPaint(hwnd, &mut ps);
                    let _ = FillRect(hdc, &ps.rcPaint, HBRUSH(GetStockObject(BLACK_BRUSH).0));
                    let _ = EndPaint(hwnd, &ps);
                    self.render();
                    LRESULT(0)
                }
                WM_DROPFILES => {
                    let hdrop = HDROP(wparam.0 as _);
                    let cnt = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
                    if cnt > 0 {
                        let len = DragQueryFileW(hdrop, 0, None);
                        if len > 0 {
                            let mut buf = vec![0u16; (len + 1) as usize];
                            DragQueryFileW(hdrop, 0, Some(&mut buf));
                            let path = String::from_utf16_lossy(&buf[..len as usize]);
                            self.decode_qr_path(PathBuf::from(path));
                        }
                    }
                    DragFinish(hdrop);
                    LRESULT(0)
                }
                WM_MOUSEMOVE | WM_NCMOUSEMOVE => {
                    if msg == WM_NCMOUSEMOVE {
                        self.st.pointer_x = -1000.0;
                        self.st.pointer_y = -1000.0;
                        self.st.mouse_pos = None;
                    }
                    let (lx, ly) = if msg == WM_MOUSEMOVE {
                        let scale = self.dpi / 96.0;
                        let p = (
                            loword_i16(lparam) as f32 / scale,
                            hiword_i16(lparam) as f32 / scale,
                        );
                        self.st.mouse_pos = Some(p);
                        p
                    } else {
                        (-1000.0, -1000.0)
                    };
                    self.st.pointer_x = lx;
                    self.st.pointer_y = ly;
                    if msg == WM_MOUSEMOVE && !self.tracking_leave {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        self.tracking_leave = TrackMouseEvent(&mut tme).is_ok();
                    }

                    let new_hov = self.hits.hit_test(lx, ly).cloned();
                    if new_hov != self.st.hover_action {
                        self.st.set_hover_action(new_hov, Instant::now());
                        self.schedule_render();
                    } else if self.st.parsed.is_some() || self.st.modal == Some(ModalKind::Search) {
                        self.schedule_render();
                    }
                    LRESULT(0)
                }
                WM_MOUSELEAVE => {
                    self.tracking_leave = false;
                    self.st.set_hover_action(None, Instant::now());
                    self.st.pointer_x = -1000.0;
                    self.st.pointer_y = -1000.0;
                    self.st.mouse_pos = None;
                    self.schedule_render();
                    LRESULT(0)
                }
                WM_LBUTTONDOWN => {
                    let scale = self.dpi / 96.0;
                    let lx = loword_i16(lparam) as f32 / scale;
                    let ly = hiword_i16(lparam) as f32 / scale;
                    self.st.pointer_x = lx;
                    self.st.pointer_y = ly;

                    self.mouse_down_action = self.hits.hit_test(lx, ly).cloned();
                    self.st.pressed_action = self.mouse_down_action.clone();
                    if !matches!(
                        self.mouse_down_action,
                        Some(Action::FocusInput(_) | Action::ClearInput(_))
                    ) {
                        self.edit_host.clear_focus_to_parent();
                    }
                    self.schedule_render();
                    LRESULT(0)
                }
                WM_LBUTTONUP => {
                    let scale = self.dpi / 96.0;
                    let lx = loword_i16(lparam) as f32 / scale;
                    let ly = hiword_i16(lparam) as f32 / scale;
                    let up_act = self.hits.hit_test(lx, ly).cloned();
                    let down_act = self.mouse_down_action.take();
                    self.st.pressed_action = None;

                    if let (Some(d), Some(u)) = (down_act, up_act) {
                        if d == u {
                            self.execute_action(u);
                        }
                    }
                    self.schedule_render();
                    LRESULT(0)
                }
                WM_MOUSEWHEEL => {
                    let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as f32;
                    let step = -(delta / 120.0) * 84.0;
                    let (mx, my) = self
                        .st
                        .mouse_pos
                        .unwrap_or((self.st.pointer_x, self.st.pointer_y));

                    if self.st.combo_popup.open.is_some() {
                        // Do not scroll background while combo dropdown is open
                    } else if let Some(modal) = self.st.modal {
                        match modal {
                            ModalKind::Search => {
                                if self.hits.search_modal_viewport.contains(mx, my) {
                                    self.st.search_scroll_target = (self.st.search_scroll_target
                                        + step)
                                        .clamp(0.0, self.st.search_scroll_max);
                                    if self.st.search_has_more
                                        && !self.st.search_loading
                                        && self.st.search_page > 0
                                        && self.st.search_scroll_max > 0.0
                                        && self.st.search_scroll_target
                                            >= self.st.search_scroll_max - 120.0
                                    {
                                        self.fetch_search_page(self.st.search_page + 1);
                                    }
                                    self.schedule_render();
                                }
                            }
                            ModalKind::Settings => {
                                if self.hits.settings_modal_viewport.contains(mx, my) {
                                    self.st.settings_scroll_target = (self.st.settings_scroll_target
                                        + step)
                                        .clamp(0.0, self.st.settings_scroll_max);
                                    self.schedule_render();
                                }
                            }
                            ModalKind::Lightbox(_) => {}
                        }
                    } else {
                        if self.hits.inspector_dl_viewport.contains(mx, my) {
                            self.st.inspector_dl_scroll_target = (self.st.inspector_dl_scroll_target
                                + step)
                                .clamp(0.0, self.st.inspector_dl_scroll_max);
                        } else {
                            self.st.gallery_scroll_target = (self.st.gallery_scroll_target + step)
                                .clamp(0.0, self.st.gallery_scroll_max);
                        }
                        self.schedule_render();
                    }
                    LRESULT(0)
                }
                WM_KEYDOWN => {
                    let vk = wparam.0 as u16;
                    if vk == VK_ESCAPE.0 {
                        if self.st.combo_popup.open.is_some() {
                            self.st.combo_popup.set_open(None);
                        } else if self.st.modal.is_some() {
                            self.st.close_modal();
                        } else {
                            self.edit_host.clear_focus_to_parent();
                        }
                        self.schedule_render();
                    } else if vk == b'V' as u16
                        && (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0
                        && self.edit_host.active.is_none()
                    {
                        self.handle_global_paste();
                        self.schedule_render();
                    } else if matches!(self.st.modal, Some(ModalKind::Lightbox(_))) {
                        if vk == VK_LEFT.0 {
                            self.execute_action(Action::LightboxPrev);
                            self.schedule_render();
                        } else if vk == VK_RIGHT.0 {
                            self.execute_action(Action::LightboxNext);
                            self.schedule_render();
                        }
                    }
                    LRESULT(0)
                }
                WM_COMMAND => {
                    let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
                    if code == EN_CHANGE && !self.edit_host.is_suppressed() {
                        if let Some(id) = self.edit_host.active {
                            let val = self.edit_host.get_text();
                            self.set_input_text(id, &val);
                            self.edit_host.reset_caret_blink();
                            self.schedule_render();
                        }
                    }
                    LRESULT(0)
                }
                WM_CTLCOLOREDIT => self.edit_host.handle_ctl_color_edit(HDC(wparam.0 as _)),
                WM_EDIT_SPECIAL_KEY => {
                    let vk = wparam.0 as u16;
                    if vk == VK_RETURN.0 {
                        match self.edit_host.active {
                            Some(InputId::ParseUrl) => {
                                self.edit_host.clear_focus_to_parent();
                                self.start_parse_url();
                            }
                            Some(InputId::SearchKeyword) => {
                                self.edit_host.clear_focus_to_parent();
                                self.start_new_search();
                            }
                            Some(InputId::SavePath) => {
                                let p = self.st.save_dir_text.trim().to_string();
                                settings::update(|s| s.save_dir = p);
                                self.edit_host.clear_focus_to_parent();
                            }
                            None => {}
                        }
                    } else if vk == VK_ESCAPE.0 {
                        self.edit_host.clear_focus_to_parent();
                    }
                    self.schedule_render();
                    LRESULT(0)
                }
                WM_EDIT_BLUR => {
                    if let Some(id) = self.edit_host.active {
                        let val = self.edit_host.get_text();
                        self.set_input_text(id, &val);
                        if id == InputId::SavePath {
                            let p = self.st.save_dir_text.trim().to_string();
                            settings::update(|s| s.save_dir = p);
                        }
                    }
                    self.edit_host.hide();
                    self.schedule_render();
                    LRESULT(0)
                }
                WM_EDIT_REDRAW => {
                    self.edit_host.reset_caret_blink();
                    self.schedule_render();
                    LRESULT(0)
                }
                WM_EDIT_LBUTTONDOWN => {
                    if let Some(id) = self.edit_host.active {
                        let scale = self.dpi / 96.0;
                        let lx = self.edit_host.last_rect.x + loword_i16(lparam) as f32 / scale;
                        let inner = self
                            .hits
                            .input_rects
                            .get(&id)
                            .copied()
                            .unwrap_or(self.edit_host.last_rect);
                        let txt = self.edit_host.get_text();
                        let pos = self.gfx.hit_test_editable_text(
                            &txt,
                            inner,
                            lx,
                            self.edit_host.last_scroll_x,
                        );
                        let shift = (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0;
                        if shift {
                            let anchor = self.edit_drag_anchor;
                            self.edit_host.set_selection(anchor, pos);
                        } else {
                            self.edit_drag_anchor = pos;
                            self.edit_host.set_selection(pos, pos);
                        }
                        self.schedule_render();
                    }
                    LRESULT(0)
                }
                WM_EDIT_LBUTTONDRAG => {
                    if let Some(id) = self.edit_host.active {
                        let scale = self.dpi / 96.0;
                        let lx = self.edit_host.last_rect.x + loword_i16(lparam) as f32 / scale;
                        let inner = self
                            .hits
                            .input_rects
                            .get(&id)
                            .copied()
                            .unwrap_or(self.edit_host.last_rect);
                        let txt = self.edit_host.get_text();
                        let pos = self.gfx.hit_test_editable_text(
                            &txt,
                            inner,
                            lx,
                            self.edit_host.last_scroll_x,
                        );
                        let anchor = self.edit_drag_anchor;
                        self.edit_host.set_selection(anchor, pos);
                        self.schedule_render();
                    }
                    LRESULT(0)
                }
                WM_TIMER => {
                    if wparam.0 == IDT_CARET_BLINK {
                        if self.edit_host.active.is_some() {
                            if self.edit_host.last_caret_reset.elapsed()
                                >= Duration::from_millis(500)
                            {
                                self.edit_host.caret_visible = !self.edit_host.caret_visible;
                                self.edit_host.last_caret_reset = Instant::now();
                                self.schedule_render();
                            }
                        } else {
                            let _ = KillTimer(Some(hwnd), IDT_CARET_BLINK);
                        }
                    } else if wparam.0 == IDT_PERIODIC {
                        let now = Instant::now();
                        let prev_len = self.st.growl.items.len();
                        let growl_anim = self.st.growl.tick(now, self.st.mouse_pos);
                        if growl_anim || self.st.growl.items.len() != prev_len {
                            self.schedule_render();
                        }
                    }
                    LRESULT(0)
                }
                WM_VSYNC_TICK => {
                    self.vsync.ack_tick();
                    self.render();
                    LRESULT(0)
                }
                WM_APP_EVENT => {
                    self.drain_app_events();
                    self.schedule_render();
                    LRESULT(0)
                }
                WM_CLOSE => {
                    if let Some(ref cancel) = self.st.download_cancel {
                        cancel.store(true, Ordering::Release);
                    }
                    let _ = DestroyWindow(hwnd);
                    LRESULT(0)
                }
                WM_DESTROY => {
                    self.vsync.shutdown();
                    let _ = KillTimer(Some(hwnd), IDT_PERIODIC);
                    let _ = KillTimer(Some(hwnd), IDT_CARET_BLINK);
                    self.edit_host.destroy();
                    PostQuitMessage(0);
                    LRESULT(0)
                }
                _ => DefWindowProcW(hwnd, msg, wparam, lparam),
            }
        }
    }

    fn apply_theme_to_window(&mut self) {
        self.st.is_dark = resolve_is_dark();
        let pal = palette(self.st.is_dark);
        self.edit_host.apply_theme(self.dpi, &pal);
        let dark_val: u32 = if self.st.is_dark { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark_val as *const _ as *const _,
                4,
            );
        }
    }

    fn schedule_render(&mut self) {
        self.dirty = true;
        if self.vsync_active {
            // Already paced by DwmFlush VSync; avoid out-of-phase double renders
            return;
        }
        self.vsync_active = true;
        self.vsync.set_active(true);
        if self.last_render_at.elapsed() >= Duration::from_millis(12) {
            self.render();
        }
    }

    fn render(&mut self) {
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_anim_tick)
            .as_secs_f32();
        self.last_anim_tick = now;
        self.dirty = false;
        self.last_render_at = now;

        let scroll_or_bar_anim = self.st.step_smooth_scroll_and_bars(dt);
        if self.st.card_enter_active
            && now.saturating_duration_since(self.st.card_enter_start) >= Duration::from_millis(560)
        {
            self.st.card_enter_active = false;
        }
        if self.st.search_enter_active
            && now.saturating_duration_since(self.st.search_enter_start)
                >= Duration::from_millis(520)
        {
            self.st.search_enter_active = false;
        }
        let _ = self.st.growl.tick(now, self.st.mouse_pos);

        let pal = palette(self.st.is_dark);
        self.hits.clear();
        self.st.prune_settled_hover_tweens(now);
        self.hits.sync_hover_factors(&self.st.hover_tweens, now);
        let client = self.client_logical_rect();

        self.gfx.ensure_shadows(self.st.is_dark);
        self.gfx.begin_draw();
        unsafe {
            let clear_col = if self.mica_enabled {
                rgba(0, 0, 0, 0)
            } else {
                pal.bg_fallback
            };
            self.gfx.dc.Clear(Some(&clear_col));
        }

        // 1. Minimal WinUI 3 TitleBar (no Back / no Hamburger / no NavigationView)
        self.draw_titlebar(&pal, client.w);

        // 2. Unified Single-Page Content Area directly over Mica
        let content = Rect::new(
            0.0,
            TITLEBAR_H,
            client.w.max(200.0),
            (client.h - TITLEBAR_H).max(200.0),
        );
        let page_y = self.st.page_enter_y.value(now);
        let page_alpha = self.st.page_enter_alpha.value(now);
        self.gfx.push_clip(content);
        let page_guard = self.gfx.push_transform_opacity(
            content,
            0.0,
            page_y,
            1.0,
            1.0,
            content.x,
            content.y,
            page_alpha,
        );
        parse::draw(
            &mut self.gfx,
            &mut self.st,
            &mut self.hits,
            &mut self.edit_host,
            &pal,
            content,
            now,
        );
        self.gfx.pop_transform_opacity(page_guard);
        self.gfx.pop_clip();

        // Dispatch viewport-based lazy thumbnail fetches queued during draw
        if !self.st.pending_lazy_urls.is_empty() {
            let batch = std::mem::take(&mut self.st.pending_lazy_urls);
            for (url, max_dim) in batch {
                self.enqueue_image_fetch(url.clone(), url, max_dim);
            }
        }

        // 3. Overlays (Search dialog, Settings dialog, Lightbox, ComboBox popup, Growl)
        overlays::draw(
            &mut self.gfx,
            &mut self.st,
            &mut self.hits,
            &mut self.edit_host,
            &pal,
            client,
            now,
        );

        let _ = self.gfx.end_draw();

        if let Some(active_id) = self.edit_host.active {
            if !self.hits.input_rects.contains_key(&active_id) {
                self.edit_host.hide();
            }
        }

        // Uncloak after first frame + smooth GPU reveal
        if self.cloaked {
            self.cloaked = false;
            self.gfx.play_reveal_animation();
            let t_rev = Instant::now();
            self.st.startup_anim_start = Some(t_rev);
            self.st.page_enter_y = Tween::new(10.0, 0.0, 15, 240, Curve::FluentEaseOut);
            self.st.page_enter_alpha = Tween::new(0.0, 1.0, 15, 180, Curve::FluentEaseOut);
            let zero: u32 = 0;
            unsafe {
                let _ = DwmSetWindowAttribute(
                    self.hwnd,
                    DWMWINDOWATTRIBUTE(13),
                    &zero as *const _ as *const _,
                    4,
                );
            }
        }

        let any_loading_img = self
            .st
            .parsed
            .as_ref()
            .is_some_and(|c| c.items.iter().any(|i| self.st.images.is_loading(&i.image_url)))
            || (self.st.modal == Some(ModalKind::Search)
                && self
                    .st
                    .search_results
                    .iter()
                    .any(|r| self.st.images.is_loading(&r.cover_url)));

        let any_indeterminate_dl = self
            .st
            .download_tasks
            .iter()
            .any(|t| t.status == DownloadStatus::Downloading && t.total.is_none());

        let animating = scroll_or_bar_anim
            || self.dirty
            || self.st.media_filter_indicator.is_active(now)
            || self.st.search_filter_indicator.is_active(now)
            || self.st.page_enter_y.is_active(now)
            || self.st.page_enter_alpha.is_active(now)
            || self.st.any_hover_animating(now)
            || self.st.any_startup_animating(now)
            || self.st.ring_opacity.is_active(now)
            || self.st.ring_scale.is_active(now)
            || self.st.empty_filter_alpha.is_active(now)
            || self.st.summary_text_w.is_active(now)
            || self.st.parsing
            || self.st.search_loading
            || self.st.card_enter_active
            || self.st.search_enter_active
            || self.st.any_card_lift_animating(now)
            || self.st.any_toggle_animating(now)
            || self.st.any_checkbox_animating(now)
            || self.st.modal_anim.is_animating(now)
            || self.st.lightbox_slide.is_active(now)
            || self.st.combo_popup.anim.is_animating(now)
            || self.st.growl.is_animating(now)
            || self.st.images.any_fading_in(now)
            || (self.st.parsed.is_none()
                && !self.st.parsing
                && self.st.modal.is_none()
                && self.st.empty_arrow_start.is_some_and(|t0| {
                    now.saturating_duration_since(t0) < Duration::from_millis(1650)
                }))
            || any_loading_img
            || any_indeterminate_dl;

        self.vsync_active = animating;
        self.vsync.set_active(animating);
    }

    fn draw_titlebar(&mut self, pal: &ThemePalette, w: f32) {
        let active = self.st.window_active;
        // Left: App title + subtle version
        let title_x = 16.0f32;
        let app_title = "CollectionDown";
        let title_w = self
            .gfx
            .measure_text(app_title, FontKind::Caption, Some(12.0), 200.0, false)
            .0;
        let title_fg = if active {
            pal.text_primary
        } else {
            pal.text_disabled
        };
        let ver_fg = if active {
            pal.text_tertiary
        } else {
            with_alpha(pal.text_disabled, 0.75)
        };
        self.gfx.draw_text(
            app_title,
            Rect::new(title_x, 0.0, (w - 240.0).max(120.0), TITLEBAR_H),
            FontKind::Caption,
            Some(12.0),
            title_fg,
            TextAlign::Left,
            VAlign::Center,
            false,
            true,
        );
        self.gfx.draw_text(
            env!("CARGO_PKG_VERSION"),
            Rect::new(title_x + title_w + 8.0, 0.5, 60.0, TITLEBAR_H),
            FontKind::Caption,
            Some(11.0),
            ver_fg,
            TextAlign::Left,
            VAlign::Center,
            false,
            false,
        );

        let (set_r, min_r, max_r, close_r) = self.title_right_rects(w);

        // Subtle Settings gear button in titlebar
        let s_ht = self
            .hits
            .hover_factor(self.st.hover_action.as_ref(), &Action::OpenSettingsModal);
        let s_prs = self.st.pressed_action.as_ref() == Some(&Action::OpenSettingsModal);
        if s_prs {
            self.gfx.fill_round(set_r, 4.0, pal.subtle_pressed);
        } else if s_ht > 0.005 {
            self.gfx
                .fill_round(set_r, 4.0, with_alpha(pal.subtle_hover, s_ht));
        }
        let gear_fg = if active || s_prs {
            pal.text_secondary
        } else {
            lerp_color(pal.text_disabled, pal.text_secondary, s_ht)
        };
        self.gfx.draw_glyph('\u{E713}', set_r, 13.0, gear_fg);
        self.hits.push(set_r, Action::OpenSettingsModal);

        // WinUI 3 Caption Buttons (_, □, ×)
        let cap_rest_fg = if active {
            pal.text_primary
        } else {
            pal.text_disabled
        };
        for (r, act, ch, is_close) in [
            (min_r, Action::TitleMin, '\u{E921}', false),
            (
                max_r,
                Action::TitleMax,
                if unsafe { IsZoomed(self.hwnd).as_bool() } {
                    '\u{E923}'
                } else {
                    '\u{E922}'
                },
                false,
            ),
            (close_r, Action::TitleClose, '\u{E8BB}', true),
        ] {
            let ht = self.hits.hover_factor(self.st.hover_action.as_ref(), &act);
            let prs = self.st.pressed_action.as_ref() == Some(&act);
            let (bg, fg) = if is_close {
                if prs {
                    (rgba(196, 43, 28, 220), rgba(255, 255, 255, 255))
                } else {
                    (
                        rgba(196, 43, 28, (255.0 * ht).round() as u8),
                        lerp_color(cap_rest_fg, rgba(255, 255, 255, 255), ht),
                    )
                }
            } else if prs {
                (pal.subtle_pressed, pal.text_primary)
            } else {
                (
                    with_alpha(pal.subtle_hover, ht),
                    lerp_color(cap_rest_fg, pal.text_primary, ht),
                )
            };
            if bg.a > 0.005 {
                self.gfx.fill_rect(r, bg);
            }
            self.gfx.draw_glyph(ch, r, 10.0, fg);
            self.hits.push(r, act);
        }
    }

    fn get_input_text(&self, id: InputId) -> String {
        match id {
            InputId::ParseUrl => self.st.url_text.clone(),
            InputId::SavePath => self.st.save_dir_text.clone(),
            InputId::SearchKeyword => self.st.search_keyword.clone(),
        }
    }

    fn set_input_text(&mut self, id: InputId, val: &str) {
        match id {
            InputId::ParseUrl => self.st.url_text = val.to_string(),
            InputId::SavePath => self.st.save_dir_text = val.to_string(),
            InputId::SearchKeyword => self.st.search_keyword = val.to_string(),
        }
    }

    fn execute_action(&mut self, act: Action) {
        let now = Instant::now();
        match act {
            Action::Noop => {}
            Action::BackdropDismiss => {
                self.st.combo_popup.set_open(None);
                self.edit_host.clear_focus_to_parent();
            }
            Action::TitleMin => unsafe {
                let _ = ShowWindow(self.hwnd, SW_MINIMIZE);
            },
            Action::TitleMax => unsafe {
                let _ = ShowWindow(
                    self.hwnd,
                    if IsZoomed(self.hwnd).as_bool() {
                        SW_RESTORE
                    } else {
                        SW_MAXIMIZE
                    },
                );
            },
            Action::TitleClose => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            Action::OpenSearchModal => {
                self.edit_host.clear_focus_to_parent();
                self.st.show_modal(ModalKind::Search);
            }
            Action::OpenSettingsModal => {
                self.edit_host.clear_focus_to_parent();
                self.st.show_modal(ModalKind::Settings);
            }
            Action::CloseModal | Action::CloseModalFooter | Action::ModalBackdropDismiss => {
                self.edit_host.clear_focus_to_parent();
                self.st.close_modal();
            }
            Action::FocusInput(id) => {
                if let Some(rect) = self.hits.input_rects.get(&id).copied() {
                    let was_same = self.edit_host.active == Some(id);
                    let txt = self.get_input_text(id);
                    let scroll_x = if was_same { self.edit_host.last_scroll_x } else { 0.0 };
                    self.edit_host.focus_input(id, &txt, rect);
                    let pos = self
                        .gfx
                        .hit_test_editable_text(&txt, rect, self.st.pointer_x, scroll_x);
                    self.edit_drag_anchor = pos;
                    self.edit_host.set_selection(pos, pos);
                    unsafe {
                        SetTimer(Some(self.hwnd), IDT_CARET_BLINK, 530, None);
                    }
                    self.st.combo_popup.set_open(None);
                }
            }
            Action::ClearInput(id) => {
                self.set_input_text(id, "");
                if self.edit_host.active == Some(id) {
                    self.edit_host.set_text_silently("");
                }
            }
            Action::PickQrFile => {
                if let Some(path) = pick_qr_image_file(self.hwnd) {
                    self.decode_qr_path(PathBuf::from(path));
                }
            }
            Action::ParseUrl => self.start_parse_url(),
            Action::MediaFilterSelect(f) => {
                if self.st.media_filter != f {
                    let cur = self.st.media_filter_indicator.value(now);
                    let tgt = match f {
                        MediaFilter::All => 0.0,
                        MediaFilter::Image => 1.0,
                        MediaFilter::More => 2.0,
                    };
                    self.st.media_filter = f;
                    self.st.media_filter_indicator =
                        Tween::new(cur, tgt, 0, 220, Curve::FluentEaseOut);
                    self.st.gallery_layout_dirty = true;
                    self.st.card_enter_active = false;
                    self.st.gallery_scroll_target = 0.0;
                }
            }
            Action::CardClick(uid) => {
                self.st.inspected_uid = Some(uid);
                let is_dbl = self
                    .last_card_click
                    .is_some_and(|(prev_uid, t0)| prev_uid == uid && t0.elapsed() <= Duration::from_millis(360));
                if self.st.selected_uids.contains(&uid) {
                    self.st.selected_uids.remove(&uid);
                } else {
                    self.st.selected_uids.insert(uid);
                }
                if is_dbl {
                    self.last_card_click = None;
                    let can_preview = self
                        .st
                        .parsed
                        .as_ref()
                        .and_then(|c| c.items.iter().find(|i| i.uid == uid))
                        .is_some_and(|i| !i.only_video && !i.image_url.is_empty());
                    if can_preview {
                        self.execute_action(Action::CardPreview(uid));
                    }
                } else {
                    self.last_card_click = Some((uid, now));
                }
            }
            Action::CardToggleCheck(uid) => {
                self.last_card_click = None;
                self.st.inspected_uid = Some(uid);
                if self.st.selected_uids.contains(&uid) {
                    self.st.selected_uids.remove(&uid);
                } else {
                    self.st.selected_uids.insert(uid);
                }
            }
            Action::CardPreview(uid) => {
                self.st.inspected_uid = Some(uid);
                self.st.lightbox_prev_uid = None;
                self.st.lightbox_slide = Tween::settled(1.0);
                self.st.show_modal(ModalKind::Lightbox(uid));
                if let Some(url) = self
                    .st
                    .parsed
                    .as_ref()
                    .and_then(|c| c.items.iter().find(|i| i.uid == uid))
                    .map(|i| i.image_url.clone())
                {
                    if !url.is_empty() {
                        self.enqueue_image_fetch(format!("full:{url}"), url, 2048);
                    }
                }
            }
            Action::SelectAllVisible => {
                let uids: Vec<usize> = self
                    .st
                    .visible_media_items()
                    .into_iter()
                    .map(|i| i.uid)
                    .collect();
                for u in uids {
                    self.st.selected_uids.insert(u);
                }
            }
            Action::ToggleSelectCategory(cat) => {
                let cat_uids: Vec<usize> = self
                    .st
                    .visible_media_items()
                    .into_iter()
                    .filter(|i| i.category == cat)
                    .map(|i| i.uid)
                    .collect();
                let all_selected = !cat_uids.is_empty()
                    && cat_uids.iter().all(|u| self.st.selected_uids.contains(u));
                if all_selected {
                    for u in cat_uids {
                        self.st.selected_uids.remove(&u);
                    }
                } else {
                    for u in cat_uids {
                        self.st.selected_uids.insert(u);
                    }
                }
            }
            Action::InvertSelection => {
                let uids: Vec<usize> = self
                    .st
                    .visible_media_items()
                    .into_iter()
                    .map(|i| i.uid)
                    .collect();
                for u in uids {
                    if self.st.selected_uids.contains(&u) {
                        self.st.selected_uids.remove(&u);
                    } else {
                        self.st.selected_uids.insert(u);
                    }
                }
            }
            Action::ClearSelection => {
                self.st.selected_uids.clear();
            }
            Action::PickSaveDir => {
                if let Some(dir) = pick_folder(self.hwnd, &self.st.save_dir_text) {
                    self.st.save_dir_text = dir.clone();
                    settings::update(|s| s.save_dir = dir);
                }
            }
            Action::OpenSaveDir => {
                let target = if self.st.last_download_dir.is_dir() {
                    self.st.last_download_dir.to_string_lossy().into_owned()
                } else {
                    let p = PathBuf::from(self.st.save_dir_text.trim());
                    let _ = std::fs::create_dir_all(&p);
                    p.to_string_lossy().into_owned()
                };
                if !target.is_empty() {
                    open_shell_target(self.hwnd, &target);
                }
            }
            Action::ToggleDownloadVideo => {
                self.st.download_video = !self.st.download_video;
            }
            Action::ToggleDisplayMore => {
                self.st.display_more_resources = !self.st.display_more_resources;
                self.st.gallery_layout_dirty = true;
                self.st.card_enter_active = false;
            }
            Action::ToggleCreateSubfolder => {
                self.st.create_subfolder = !self.st.create_subfolder;
                let v = self.st.create_subfolder;
                settings::update(|s| s.create_subfolder = v);
            }
            Action::StartDownload => self.start_batch_download(),
            Action::CancelDownload => {
                if let Some(ref c) = self.st.download_cancel {
                    c.store(true, Ordering::Release);
                }
            }
            Action::SearchSubmit => self.start_new_search(),
            Action::SearchFilterSelect(f) => {
                if self.st.search_filter != f {
                    let cur = self.st.search_filter_indicator.value(now);
                    let tgt = match f {
                        SearchFilter::All => 0.0,
                        SearchFilter::Collection => 1.0,
                        SearchFilter::Suit => 2.0,
                    };
                    self.st.search_filter = f;
                    self.st.search_filter_indicator =
                        Tween::new(cur, tgt, 0, 220, Curve::FluentEaseOut);
                    self.st.search_layout_dirty = true;
                    self.st.search_enter_active = false;
                    self.st.search_scroll_target = 0.0;
                }
            }
            Action::SearchRecentClick(kw) => {
                self.st.search_keyword = kw;
                self.start_new_search();
            }
            Action::SearchClearRecents => {
                settings::clear_recent_searches();
            }
            Action::SearchPickResult(idx) => {
                if let Some(item) = self.st.search_results.get(idx).cloned() {
                    self.st.url_text = item.jump_link;
                    self.st.close_modal();
                    self.start_parse_url();
                }
            }
            Action::SearchLoadMore => {
                if !self.st.search_loading && self.st.search_has_more && self.st.search_page > 0 {
                    self.fetch_search_page(self.st.search_page + 1);
                }
            }
            Action::SearchBackToTop => {
                self.st.search_scroll_target = 0.0;
            }
            Action::DownloadRetryTask(task_id) => {
                self.retry_single_task(task_id);
            }
            Action::DownloadOpenFile(task_id) => {
                if let Some(t) = self.st.download_tasks.iter().find(|t| t.id == task_id) {
                    open_shell_target(self.hwnd, &t.dest_path.to_string_lossy());
                }
            }
            Action::DownloadClearFinished => {
                self.st.download_tasks.retain(|t| {
                    matches!(t.status, DownloadStatus::Queued | DownloadStatus::Downloading)
                });
            }
            Action::OpenCombo(kind) => {
                if self.st.combo_popup.open == Some(kind) {
                    self.st.combo_popup.set_open(None);
                } else {
                    self.st.combo_popup.set_open(Some(kind));
                }
            }
            Action::SelectCombo(kind, idx) => {
                self.st.combo_popup.set_open(None);
                match kind {
                    ComboKind::Theme => {
                        let theme = match idx {
                            1 => "Light",
                            2 => "Dark",
                            _ => "Default",
                        };
                        settings::update(|s| s.theme = theme.to_string());
                        self.apply_theme_to_window();
                    }
                    ComboKind::Concurrency => {
                        let n = match idx {
                            0 => 1,
                            1 => 2,
                            3 => 6,
                            4 => 8,
                            _ => 4,
                        };
                        settings::update(|s| s.max_concurrent_downloads = n);
                    }
                }
            }
            Action::SettingPickDefaultDir => {
                let cur = settings::get().save_dir;
                if let Some(dir) = pick_folder(self.hwnd, &cur) {
                    self.st.save_dir_text = dir.clone();
                    settings::update(|s| s.save_dir = dir);
                }
            }
            Action::SettingToggle(tid) => match tid {
                ToggleId::SettingCreateSubfolder => {
                    let next = !settings::get().create_subfolder;
                    self.st.create_subfolder = next;
                    settings::update(|s| s.create_subfolder = next);
                }
                ToggleId::SettingDownloadVideo => {
                    let next = !settings::get().download_video_default;
                    self.st.download_video = next;
                    settings::update(|s| s.download_video_default = next);
                }
                ToggleId::SettingDisplayMore => {
                    let next = !settings::get().display_more_default;
                    self.st.display_more_resources = next;
                    self.st.gallery_layout_dirty = true;
                    self.st.card_enter_active = false;
                    settings::update(|s| s.display_more_default = next);
                }
            },
            Action::SettingClearCache => {
                let n = self.st.images.len();
                self.st.images.clear();
                self.st.growl.push(
                    GrowlKind::Info,
                    "缓存已清理",
                    &format!("已释放 {n} 张缩略图纹理"),
                );
            }
            Action::LightboxPrev => self.step_lightbox(-1),
            Action::LightboxNext => self.step_lightbox(1),
            Action::LightboxToggleSelect => {
                if let Some(ModalKind::Lightbox(uid)) = self.st.modal {
                    if self.st.selected_uids.contains(&uid) {
                        self.st.selected_uids.remove(&uid);
                    } else {
                        self.st.selected_uids.insert(uid);
                    }
                }
            }
            Action::GrowlDismiss(id) => {
                self.st.growl.dismiss(id);
            }
        }
    }

    fn step_lightbox(&mut self, delta: isize) {
        let Some(ModalKind::Lightbox(cur_uid)) = self.st.modal else {
            return;
        };
        let vis: Vec<(usize, String)> = self
            .st
            .visible_media_items()
            .into_iter()
            .filter(|i| !i.only_video)
            .map(|i| (i.uid, i.image_url.clone()))
            .collect();
        if vis.is_empty() {
            return;
        }
        let pos = vis.iter().position(|(u, _)| *u == cur_uid).unwrap_or(0);
        let next_pos = (pos as isize + delta).rem_euclid(vis.len() as isize) as usize;
        let (next_uid, next_url) = vis[next_pos].clone();
        if next_uid != cur_uid {
            self.st.lightbox_prev_uid = Some(cur_uid);
            self.st.lightbox_slide_dir = if delta >= 0 { 1.0 } else { -1.0 };
            self.st.lightbox_slide = Tween::new(0.0, 1.0, 0, 260, Curve::FluentEaseOut);
        }
        self.st.modal = Some(ModalKind::Lightbox(next_uid));
        self.st.inspected_uid = Some(next_uid);
        if !next_url.is_empty() {
            self.enqueue_image_fetch(format!("full:{next_url}"), next_url, 2048);
        }
    }

    fn decode_qr_path(&mut self, path: PathBuf) {
        let tx = self.st.evt_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        self.st.rt.spawn_blocking(move || {
            let res = qr::decode_qr_from_file(&path);
            post_event(&tx, hwnd_raw, AppEvent::QrDecoded(res));
        });
    }

    fn handle_global_paste(&mut self) {
        match read_clipboard_payload(self.hwnd) {
            Some(ClipboardPayload::Text(text)) => {
                if self.st.modal == Some(ModalKind::Search) {
                    self.st.search_keyword = text;
                    self.start_new_search();
                } else {
                    self.st.close_modal();
                    self.st.url_text = text;
                    self.start_parse_url();
                }
            }
            Some(ClipboardPayload::ImageBgra { w, h, bgra }) => {
                self.st.close_modal();
                self.st
                    .growl
                    .push(GrowlKind::Info, "正在识别剪贴板图片", "尝试从截图解析二维码...");
                let tx = self.st.evt_tx.clone();
                let hwnd_raw = self.hwnd.0 as usize;
                self.st.rt.spawn_blocking(move || {
                    let res = qr::decode_qr_from_bgra(w, h, &bgra);
                    post_event(&tx, hwnd_raw, AppEvent::QrDecoded(res));
                });
            }
            None => {}
        }
    }

    fn start_parse_url(&mut self) {
        let raw = self.st.url_text.trim().to_string();
        if raw.is_empty() {
            self.st
                .growl
                .push(GrowlKind::Warning, "请输入链接", "请先粘贴链接或选择二维码图片");
            return;
        }
        self.st.parse_version = self.st.parse_version.wrapping_add(1);
        let ver = self.st.parse_version;
        self.st.parsing = true;
        self.st.parse_error = None;
        self.st.ring_opacity = Tween::new(0.0, 1.0, 0, 240, Curve::EaseInOut);
        self.st.ring_scale = Tween::new(0.86, 1.0, 0, 240, Curve::FluentEaseOut);

        let tx = self.st.evt_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        self.st.rt.spawn(async move {
            let res = api::parse_url(&raw).await;
            post_event(&tx, hwnd_raw, AppEvent::UrlParsed { version: ver, res });
        });
    }

    fn start_new_search(&mut self) {
        let kw = self.st.search_keyword.trim().to_string();
        if kw.is_empty() {
            return;
        }
        settings::add_recent_search(&kw);
        self.st.search_version = self.st.search_version.wrapping_add(1);
        self.st.search_results.clear();
        self.st.search_card_pos_anims.clear();
        self.st.search_prev_visible_idxs.clear();
        self.st.search_last_cols = 0;
        self.st.search_layout_dirty = false;
        self.st.search_scroll = 0.0;
        self.st.search_scroll_target = 0.0;
        self.st.search_page = 0;
        self.st.search_has_more = true;
        self.fetch_search_page(1);
    }

    fn fetch_search_page(&mut self, page: u32) {
        let kw = self.st.search_keyword.trim().to_string();
        if kw.is_empty() {
            return;
        }
        let ver = self.st.search_version;
        self.st.search_loading = true;
        let tx = self.st.evt_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        self.st.rt.spawn(async move {
            let res = api::search_mall(&kw, page).await;
            post_event(
                &tx,
                hwnd_raw,
                AppEvent::SearchFinished {
                    version: ver,
                    page,
                    res,
                },
            );
        });
    }

    fn enqueue_image_fetch(&mut self, key: String, url: String, max_dim: u32) {
        if url.is_empty() || !self.st.images.needs_fetch(&key) {
            return;
        }
        self.st.images.mark_loading(&key);
        let tx = self.st.evt_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        let sem = Arc::clone(&self.img_sem);
        self.st.rt.spawn(async move {
            let Ok(_permit) = sem.acquire().await else {
                return;
            };
            match fetch_and_decode_image(key.clone(), url, max_dim).await {
                Ok(img) => post_event(&tx, hwnd_raw, AppEvent::ImageReady(img)),
                Err(_) => post_event(&tx, hwnd_raw, AppEvent::ImageFailed(key)),
            }
        });
    }

    fn prefetch_primary_thumbnails(&mut self) {
        let Some(ref col) = self.st.parsed else {
            return;
        };
        let urls: Vec<String> = col
            .items
            .iter()
            .filter(|i| !i.category.is_more() && !i.only_video && !i.image_url.is_empty())
            .map(|i| i.image_url.clone())
            .collect();
        for url in urls {
            self.enqueue_image_fetch(url.clone(), url, 520);
        }
    }

    fn start_batch_download(&mut self) {
        if self.st.downloading_batch {
            return;
        }
        let save_root = self.st.save_dir_text.trim().to_string();
        if save_root.is_empty() {
            self.st
                .growl
                .push(GrowlKind::Warning, "请选择保存目录", "请先设置文件保存目录");
            return;
        }
        let Some(ref col) = self.st.parsed else {
            return;
        };
        if self.st.selected_uids.is_empty() {
            self.st
                .growl
                .push(GrowlKind::Warning, "未选择资源", "请至少选择一张图片或视频");
            return;
        }

        let target_dir = if self.st.create_subfolder {
            PathBuf::from(&save_root).join(sanitize_filename(&col.title))
        } else {
            PathBuf::from(&save_root)
        };
        self.st.last_download_dir = target_dir.clone();

        let mut used_names: HashSet<String> = HashSet::new();
        let mut specs: Vec<DownloadTaskSpec> = Vec::new();
        let want_video = self.st.download_video;

        for item in &col.items {
            if !self.st.selected_uids.contains(&item.uid) {
                continue;
            }
            if !item.only_video && !item.image_url.is_empty() {
                let ext = pick_image_extension(&item.image_url);
                let dest = build_unique_path(&target_dir, &item.name, ext, &mut used_names);
                let display_name = dest
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| format!("{}.{ext}", item.name));
                let id = self.st.next_task_id;
                self.st.next_task_id += 1;
                specs.push(DownloadTaskSpec {
                    id,
                    display_name,
                    url: item.image_url.clone(),
                    dest_path: dest,
                    is_video: false,
                });
            }
            if item.has_video && (want_video || item.only_video) {
                if let Some(ref vurl) = item.video_url {
                    let vname = if item.only_video {
                        item.name.clone()
                    } else {
                        format!("{}·视频", item.name)
                    };
                    let dest = build_unique_path(&target_dir, &vname, "mp4", &mut used_names);
                    let display_name = dest
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| format!("{vname}.mp4"));
                    let id = self.st.next_task_id;
                    self.st.next_task_id += 1;
                    specs.push(DownloadTaskSpec {
                        id,
                        display_name,
                        url: vurl.clone(),
                        dest_path: dest,
                        is_video: true,
                    });
                }
            }
        }

        if specs.is_empty() {
            self.st
                .growl
                .push(GrowlKind::Warning, "无可下载项", "选中的条目没有可用的资源链接");
            return;
        }

        for s in &specs {
            self.st.download_tasks.push(DownloadTaskItem {
                id: s.id,
                display_name: s.display_name.clone(),
                url: s.url.clone(),
                dest_path: s.dest_path.clone(),
                is_video: s.is_video,
                status: DownloadStatus::Queued,
                downloaded: 0,
                total: None,
                speed_bps: 0.0,
                error: None,
                display_progress: 0.0,
            });
        }

        let cancel_flag = Arc::new(AtomicBool::new(false));
        self.st.download_cancel = Some(Arc::clone(&cancel_flag));
        self.st.downloading_batch = true;
        let conc = settings::get().max_concurrent_downloads.clamp(1, 8) as usize;
        let total = specs.len();

        let tx = self.st.evt_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        let completed_cnt = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let failed_cnt = Arc::new(std::sync::atomic::AtomicUsize::new(0));

        let c_cnt = Arc::clone(&completed_cnt);
        let f_cnt = Arc::clone(&failed_cnt);
        let tx_done = tx.clone();
        let cancel_check = Arc::clone(&cancel_flag);

        self.st.rt.spawn(async move {
            downloader::run_download_batch(specs, conc, cancel_flag, move |upd| {
                if upd.status == DownloadStatus::Completed {
                    c_cnt.fetch_add(1, Ordering::Relaxed);
                } else if upd.status == DownloadStatus::Failed {
                    f_cnt.fetch_add(1, Ordering::Relaxed);
                }
                post_event(&tx, hwnd_raw, AppEvent::DownloadProgress(upd));
            })
            .await;

            post_event(
                &tx_done,
                hwnd_raw,
                AppEvent::DownloadBatchFinished {
                    total,
                    completed: completed_cnt.load(Ordering::Relaxed),
                    failed: failed_cnt.load(Ordering::Relaxed),
                    cancelled: cancel_check.load(Ordering::Acquire),
                },
            );
        });
    }

    fn retry_single_task(&mut self, task_id: u64) {
        let Some(task) = self.st.download_tasks.iter_mut().find(|t| t.id == task_id) else {
            return;
        };
        task.status = DownloadStatus::Queued;
        task.downloaded = 0;
        task.total = None;
        task.speed_bps = 0.0;
        task.error = None;
        task.display_progress = 0.0;

        let spec = DownloadTaskSpec {
            id: task.id,
            display_name: task.display_name.clone(),
            url: task.url.clone(),
            dest_path: task.dest_path.clone(),
            is_video: task.is_video,
        };
        let tx = self.st.evt_tx.clone();
        let hwnd_raw = self.hwnd.0 as usize;
        let cancel = Arc::new(AtomicBool::new(false));
        self.st.rt.spawn(async move {
            downloader::download_single(
                spec,
                cancel,
                Arc::new(move |upd| {
                    post_event(&tx, hwnd_raw, AppEvent::DownloadProgress(upd));
                }),
            )
            .await;
        });
    }

    fn drain_app_events(&mut self) {
        let mut uploaded_bitmaps = 0usize;
        while let Ok(ev) = self.evt_rx.try_recv() {
            match ev {
                AppEvent::QrDecoded(res) => match res {
                    Ok(url) => {
                        self.st.url_text = url;
                        self.st.close_modal();
                        self.st
                            .growl
                            .push(GrowlKind::Success, "二维码识别成功", "正在自动解析...");
                        self.start_parse_url();
                    }
                    Err(err) => {
                        self.st.growl.push(GrowlKind::Error, "识别失败", &err);
                    }
                },
                AppEvent::UrlParsed { version, res } => {
                    if version != self.st.parse_version {
                        continue;
                    }
                    self.st.parsing = false;
                    self.st.ring_opacity = Tween::new(1.0, 0.0, 0, 180, Curve::FastExit);
                    match res {
                        Ok(col) => self.on_collection_parsed(col),
                        Err(err) => {
                            self.st.parse_error = Some(err.clone());
                            self.st.growl.push(GrowlKind::Error, "解析失败", &err);
                        }
                    }
                }
                AppEvent::SearchFinished { version, page, res } => {
                    if version != self.st.search_version {
                        continue;
                    }
                    self.st.search_loading = false;
                    match res {
                        Ok(items) => {
                            self.st.search_page = page;
                            if items.is_empty() {
                                self.st.search_has_more = false;
                            } else {
                                if page == 1 {
                                    self.st.search_enter_start = Instant::now();
                                    self.st.search_enter_active = true;
                                }
                                let urls: Vec<String> = items
                                    .iter()
                                    .filter(|i| !i.cover_url.is_empty())
                                    .map(|i| i.cover_url.clone())
                                    .collect();
                                self.st.search_results.extend(items);
                                for u in urls {
                                    self.enqueue_image_fetch(u.clone(), u, 320);
                                }
                            }
                        }
                        Err(err) => {
                            self.st.growl.push(GrowlKind::Error, "搜索失败", &err);
                        }
                    }
                }
                AppEvent::ImageReady(img) => {
                    let key = img.key.clone();
                    let ow = img.orig_width;
                    let oh = img.orig_height;
                    self.st.images.insert_decoded(&self.gfx, img);
                    if let Some(ref mut col) = self.st.parsed {
                        for item in &mut col.items {
                            if item.image_url == key && (item.width == 0 || item.height == 0) {
                                item.width = ow;
                                item.height = oh;
                            }
                        }
                    }
                    uploaded_bitmaps += 1;
                    if uploaded_bitmaps >= 2 {
                        unsafe {
                            let _ = PostMessageW(
                                Some(self.hwnd),
                                WM_APP_EVENT,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                        break;
                    }
                }
                AppEvent::ImageFailed(key) => {
                    self.st.images.mark_failed(&key);
                }
                AppEvent::DownloadProgress(upd) => {
                    if let Some(t) = self.st.download_tasks.iter_mut().find(|t| t.id == upd.id) {
                        t.status = upd.status;
                        t.downloaded = upd.downloaded;
                        if upd.total.is_some() {
                            t.total = upd.total;
                        }
                        t.speed_bps = upd.speed_bps;
                        if upd.error.is_some() {
                            t.error = upd.error;
                        }
                    }
                }
                AppEvent::DownloadBatchFinished {
                    total,
                    completed,
                    failed,
                    cancelled,
                } => {
                    self.st.downloading_batch = false;
                    self.st.download_cancel = None;
                    if cancelled {
                        self.st.growl.push(
                            GrowlKind::Warning,
                            "下载已取消",
                            &format!("已完成 {completed}/{total}"),
                        );
                    } else if failed > 0 {
                        self.st.growl.push(
                            GrowlKind::Warning,
                            "下载部分完成",
                            &format!("成功 {completed} 个，失败 {failed} 个"),
                        );
                    } else {
                        self.st.growl.push(
                            GrowlKind::Success,
                            "下载完成",
                            &format!("已保存 {completed} 个文件"),
                        );
                    }
                }
            }
        }
    }

    fn on_collection_parsed(&mut self, col: ParsedCollection) {
        let count = col.items.len();
        let title = col.title.clone();
        let first_uid = col
            .items
            .iter()
            .find(|i| !i.category.is_more())
            .or_else(|| col.items.first())
            .map(|i| i.uid);
        self.st.parsed = Some(col);
        self.st.parse_error = None;
        self.st.selected_uids.clear();
        self.st.inspected_uid = first_uid;
        self.st.card_pos_anims.clear();
        self.st.exiting_cards.clear();
        self.st.prev_visible_uids.clear();
        self.st.pending_lazy_urls.clear();
        self.st.empty_filter_alpha = Tween::settled(0.0);
        self.st.empty_filter_was_empty = false;
        self.st.last_gallery_cols = 0;
        self.st.gallery_layout_dirty = false;
        self.st.gallery_scroll = 0.0;
        self.st.gallery_scroll_target = 0.0;
        self.st.media_filter = MediaFilter::All;
        self.st.media_filter_indicator = Tween::settled(0.0);
        self.st.card_enter_start = Instant::now();
        self.st.card_enter_active = true;
        self.prefetch_primary_thumbnails();
        self.st.growl.push(
            GrowlKind::Success,
            "解析成功",
            &format!("{title} · 共 {count} 项"),
        );
    }
}
