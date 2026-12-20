use crate::bili::http_client;
use crate::ui::theme::{with_alpha, ThemePalette};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::OnceLock;
use std::time::Instant;
use windows::core::{Interface, HSTRING};
use windows::Foundation::TimeSpan;
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::{
    CompositionBitmapInterpolationMode, CompositionStretch, Compositor, ContainerVisual,
    SpriteVisual,
};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_COMPOSITE_MODE_SOURCE_OVER,
    D2D1_FIGURE_BEGIN_FILLED, D2D1_FIGURE_END_CLOSED, D2D1_GRADIENT_STOP, D2D1_PIXEL_FORMAT,
    D2D_RECT_F, D2D_SIZE_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    CLSID_D2D1Shadow, D2D1CreateFactory, ID2D1Bitmap, ID2D1Bitmap1, ID2D1Brush, ID2D1Device,
    ID2D1DeviceContext, ID2D1Effect, ID2D1Factory, ID2D1Factory1, ID2D1GradientStopCollection,
    ID2D1Image, ID2D1Layer, ID2D1LinearGradientBrush, ID2D1PathGeometry, ID2D1RenderTarget,
    ID2D1SolidColorBrush, ID2D1StrokeStyle, D2D1_ARC_SEGMENT, D2D1_ARC_SIZE_LARGE,
    D2D1_ARC_SIZE_SMALL, D2D1_BITMAP_BRUSH_PROPERTIES1, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_OPTIONS_TARGET,
    D2D1_BITMAP_PROPERTIES, D2D1_BITMAP_PROPERTIES1, D2D1_BRUSH_PROPERTIES, D2D1_CAP_STYLE_ROUND,
    D2D1_DASH_STYLE_CUSTOM, D2D1_DEBUG_LEVEL_NONE, D2D1_DEVICE_CONTEXT_OPTIONS_NONE,
    D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_DRAW_TEXT_OPTIONS_NO_SNAP, D2D1_ELLIPSE, D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_OPTIONS,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_INTERPOLATION_MODE_CUBIC,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_INTERPOLATION_MODE_LINEAR,
    D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1, D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES,
    D2D1_LINE_JOIN_ROUND, D2D1_PRIMITIVE_BLEND_COPY, D2D1_PRIMITIVE_BLEND_SOURCE_OVER,
    D2D1_PROPERTY_TYPE_ENUM, D2D1_PROPERTY_TYPE_FLOAT, D2D1_PROPERTY_TYPE_VECTOR4,
    D2D1_ROUNDED_RECT, D2D1_SHADOW_OPTIMIZATION_QUALITY,
    D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION, D2D1_SHADOW_PROP_COLOR,
    D2D1_SHADOW_PROP_OPTIMIZATION, D2D1_STROKE_STYLE_PROPERTIES,
    D2D1_SWEEP_DIRECTION_CLOCKWISE,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_11_0,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection, IDWriteInlineObject,
    IDWriteTextFormat, IDWriteTextLayout, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_HIT_TEST_METRICS, DWRITE_LINE_SPACING_METHOD_UNIFORM,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWRITE_WORD_WRAPPING_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1, IDXGISwapChain2,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1,
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT, DXGI_SWAP_EFFECT_FLIP_DISCARD,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICBitmapSource, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::Win32::System::WinRT::Composition::{ICompositorDesktopInterop, ICompositorInterop};
use windows::Win32::System::WinRT::{
    CreateDispatcherQueueController, DispatcherQueueOptions, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows_numerics::{Matrix3x2, Vector2};

#[inline]
fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}

#[inline]
fn mul_m32(a: &Matrix3x2, b: &Matrix3x2) -> Matrix3x2 {
    Matrix3x2 {
        M11: a.M11 * b.M11 + a.M12 * b.M21,
        M12: a.M11 * b.M12 + a.M12 * b.M22,
        M21: a.M21 * b.M11 + a.M22 * b.M21,
        M22: a.M21 * b.M12 + a.M22 * b.M22,
        M31: a.M31 * b.M11 + a.M32 * b.M21 + b.M31,
        M32: a.M31 * b.M12 + a.M32 * b.M22 + b.M32,
    }
}

pub struct TransformOpacityGuard {
    prev_transform: Matrix3x2,
    changed_transform: bool,
    layer: Option<ID2D1Layer>,
    offscreen: Option<OffscreenScaleState>,
}

struct OffscreenScaleState {
    prev_target: Option<ID2D1Image>,
    bmp: ID2D1Bitmap1,
    local_transform: Matrix3x2,
    opacity: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self {
            x,
            y,
            w: w.max(0.0),
            h: h.max(0.0),
        }
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.right() && py >= self.y && py <= self.bottom()
    }
    pub fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.x,
            top: self.y,
            right: self.x + self.w,
            bottom: self.y + self.h,
        }
    }
    pub fn inset(&self, d: f32) -> Self {
        Self::new(
            self.x + d,
            self.y + d,
            (self.w - 2.0 * d).max(0.0),
            (self.h - 2.0 * d).max(0.0),
        )
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VAlign {
    Top,
    Center,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontKind {
    Title,
    TitleSmall,
    Subtitle,
    Body,
    BodyStrong,
    Caption,
    CaptionStrong,
    Icon,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TextLayoutKey {
    text: String,
    kind: FontKind,
    size_q: u16,
    max_w_q: u32,
    max_h_q: u32,
    halign: u8,
    valign: u8,
    wrap: bool,
    ellipsis: bool,
}

#[derive(Clone)]
pub struct ShadowSlice {
    bmp: ID2D1Bitmap,
    pad: f32,
    cut: f32,
    tex_w: f32,
}

pub struct Gfx {
    pub d3d: ID3D11Device,
    pub d2d_factory: ID2D1Factory1,
    pub d2d_device: ID2D1Device,
    pub dc: ID2D1DeviceContext,
    pub swap_chain: IDXGISwapChain1,
    frame_waitable: HANDLE,
    _dq_controller: DispatcherQueueController,
    pub compositor: Compositor,
    _comp_target: DesktopWindowTarget,
    _root_visual: ContainerVisual,
    pub content_visual: SpriteVisual,
    pub dwrite: IDWriteFactory,
    pub brush: ID2D1SolidColorBrush,
    pub dashed_stroke: ID2D1StrokeStyle,
    pub round_stroke: ID2D1StrokeStyle,
    formats: HashMap<(u8, u16), IDWriteTextFormat>,
    text_layout_cache: HashMap<TextLayoutKey, (IDWriteTextLayout, f32, f32)>,
    tl_geo_cache: HashMap<(u32, u32, u32), ID2D1PathGeometry>,
    corners_geo_cache: RefCell<HashMap<(u32, u32, u16, u16, u16, u16), ID2D1PathGeometry>>,
    elev_stops_cache: RefCell<HashMap<(u8, bool), ID2D1GradientStopCollection>>,
    offscreen_scale_bmp: RefCell<Option<(ID2D1Bitmap1, u32, u32, u32)>>,
    offscreen_active: Cell<bool>,
    transform_depth: Cell<u32>,
    shadow_baked_dark: Option<bool>,
    shadow_card_r8: Option<ShadowSlice>,
    shadow_card_r4: Option<ShadowSlice>,
    shadow_popup_r8: Option<ShadowSlice>,
    ellipsis_trim: IDWriteInlineObject,
    ui_font_text: &'static str,
    ui_font_display: &'static str,
    ui_font_small: &'static str,
    pub dpi: f32,
    pub width_px: u32,
    pub height_px: u32,
}

impl Drop for Gfx {
    fn drop(&mut self) {
        if !self.frame_waitable.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.frame_waitable);
            }
        }
    }
}

impl Gfx {
    pub fn new(hwnd: HWND, dpi: f32) -> windows::core::Result<Self> {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let width_px = (rc.right - rc.left).max(1) as u32;
        let height_px = (rc.bottom - rc.top).max(1) as u32;

        let (d3d, _is_hw) = create_d3d_device()?;
        let dxgi_dev: IDXGIDevice = d3d.cast()?;
        let adapter: IDXGIAdapter = unsafe { dxgi_dev.GetAdapter()? };

        let opts = D2D1_FACTORY_OPTIONS {
            debugLevel: D2D1_DEBUG_LEVEL_NONE,
        };
        let d2d_factory: ID2D1Factory1 =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, Some(&opts))? };
        let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_dev)? };
        let dc = unsafe { d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)? };

        let dxgi_factory: IDXGIFactory2 = unsafe { adapter.GetParent()? };
        let sc_desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width_px,
            Height: height_px,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: false.into(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 3,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
        };
        let swap_chain =
            unsafe { dxgi_factory.CreateSwapChainForComposition(&d3d, &sc_desc, None)? };
        let sc2: IDXGISwapChain2 = swap_chain.cast()?;
        unsafe {
            sc2.SetMaximumFrameLatency(1)?;
        }
        let frame_waitable = unsafe { sc2.GetFrameLatencyWaitableObject() };

        let dq_opts = DispatcherQueueOptions {
            dwSize: std::mem::size_of::<DispatcherQueueOptions>() as u32,
            threadType: DQTYPE_THREAD_CURRENT,
            apartmentType: DQTAT_COM_NONE,
        };
        let dq_controller = unsafe { CreateDispatcherQueueController(dq_opts)? };
        let compositor = Compositor::new()?;
        let desktop_interop: ICompositorDesktopInterop = compositor.cast()?;
        let comp_target = unsafe { desktop_interop.CreateDesktopWindowTarget(hwnd, false)? };
        let root_visual = compositor.CreateContainerVisual()?;
        root_visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        comp_target.SetRoot(&root_visual)?;

        let comp_interop: ICompositorInterop = compositor.cast()?;
        let comp_surface = unsafe { comp_interop.CreateCompositionSurfaceForSwapChain(&swap_chain)? };
        let surface_brush = compositor.CreateSurfaceBrushWithSurface(&comp_surface)?;
        surface_brush.SetStretch(CompositionStretch::Fill)?;
        surface_brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::Linear)?;

        let content_visual = compositor.CreateSpriteVisual()?;
        content_visual.SetRelativeSizeAdjustment(Vector2 { X: 1.0, Y: 1.0 })?;
        content_visual.SetBrush(&surface_brush)?;
        root_visual.Children()?.InsertAtTop(&content_visual)?;

        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let has_font = |name: &str| -> bool {
            let mut coll: Option<IDWriteFontCollection> = None;
            if unsafe { dwrite.GetSystemFontCollection(&mut coll, false) }.is_err() {
                return false;
            }
            let Some(coll) = coll else { return false };
            let wname = HSTRING::from(name);
            let mut idx = 0u32;
            let mut exists = windows::core::BOOL::from(false);
            unsafe { coll.FindFamilyName(&wname, &mut idx, &mut exists).is_ok() && exists.as_bool() }
        };
        let ui_font_text = if has_font("Segoe UI Variable Text") {
            "Segoe UI Variable Text"
        } else if has_font("Segoe UI Variable") {
            "Segoe UI Variable"
        } else {
            "Microsoft YaHei UI"
        };
        let ui_font_display = if has_font("Segoe UI Variable Display") {
            "Segoe UI Variable Display"
        } else {
            ui_font_text
        };
        let ui_font_small = if has_font("Segoe UI Variable Small") {
            "Segoe UI Variable Small"
        } else {
            ui_font_text
        };

        let base_fmt = create_text_format(&dwrite, ui_font_text, 14.0, false)?;
        let ellipsis_trim = unsafe { dwrite.CreateEllipsisTrimmingSign(&base_fmt)? };
        let brush = unsafe {
            dc.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
                None,
            )?
        };

        let dash_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            dashCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            miterLimit: 10.0,
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            dashOffset: 0.0,
        };
        let dashed_stroke =
            unsafe { ID2D1Factory::CreateStrokeStyle(&d2d_factory, &dash_props, Some(&[4.0, 4.0]))? };
        let round_props = D2D1_STROKE_STYLE_PROPERTIES {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        let round_stroke =
            unsafe { ID2D1Factory::CreateStrokeStyle(&d2d_factory, &round_props, None)? };

        let mut gfx = Self {
            d3d,
            d2d_factory,
            d2d_device,
            dc,
            swap_chain,
            frame_waitable,
            _dq_controller: dq_controller,
            compositor,
            _comp_target: comp_target,
            _root_visual: root_visual,
            content_visual,
            dwrite,
            brush,
            dashed_stroke,
            round_stroke,
            formats: HashMap::new(),
            text_layout_cache: HashMap::new(),
            tl_geo_cache: HashMap::new(),
            corners_geo_cache: RefCell::new(HashMap::new()),
            elev_stops_cache: RefCell::new(HashMap::new()),
            offscreen_scale_bmp: RefCell::new(None),
            offscreen_active: Cell::new(false),
            transform_depth: Cell::new(0),
            shadow_baked_dark: None,
            shadow_card_r8: None,
            shadow_card_r4: None,
            shadow_popup_r8: None,
            ellipsis_trim,
            ui_font_text,
            ui_font_display,
            ui_font_small,
            dpi,
            width_px,
            height_px,
        };
        gfx.bind_target(dpi)?;
        Ok(gfx)
    }

    pub fn play_reveal_animation(&self) {
        if let (Ok(anim), Ok(ease)) = (
            self.compositor.CreateScalarKeyFrameAnimation(),
            self.compositor.CreateCubicBezierEasingFunction(
                Vector2 { X: 0.1, Y: 0.9 },
                Vector2 { X: 0.2, Y: 1.0 },
            ),
        ) {
            let _ = anim.SetDuration(TimeSpan { Duration: 1_800_000 }); // 180 ms
            let _ = anim.InsertKeyFrame(0.0, 0.0);
            let _ = anim.InsertKeyFrameWithEasingFunction(1.0, 1.0, &ease);
            let _ = self
                .content_visual
                .StartAnimation(&HSTRING::from("Opacity"), &anim);
        }
    }

    pub fn bind_target(&mut self, dpi: f32) -> windows::core::Result<()> {
        if (dpi - self.dpi).abs() > 0.1 {
            self.text_layout_cache.clear();
        }
        self.dpi = dpi;
        let surface: IDXGISurface = unsafe { self.swap_chain.GetBuffer(0)? };
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: dpi,
            dpiY: dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            ..Default::default()
        };
        let target: ID2D1Bitmap1 =
            unsafe { self.dc.CreateBitmapFromDxgiSurface(&surface, Some(&props))? };
        unsafe {
            self.dc.SetTarget(&target);
            self.dc.SetDpi(dpi, dpi);
        }
        Ok(())
    }

    pub fn resize(&mut self, w_px: u32, h_px: u32, dpi: f32) -> windows::core::Result<()> {
        let w = w_px.max(1);
        let h = h_px.max(1);
        if w == self.width_px && h == self.height_px && (dpi - self.dpi).abs() < 0.1 {
            return Ok(());
        }
        self.width_px = w;
        self.height_px = h;
        *self.offscreen_scale_bmp.borrow_mut() = None;
        unsafe {
            self.dc.SetTarget(None);
            self.swap_chain.ResizeBuffers(
                3,
                w,
                h,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
            )?;
        }
        self.bind_target(dpi)?;
        Ok(())
    }

    pub fn logical_size(&self) -> (f32, f32) {
        let scale = (self.dpi / 96.0).max(0.5);
        (self.width_px as f32 / scale, self.height_px as f32 / scale)
    }

    pub fn begin_draw(&self) {
        unsafe {
            if !self.frame_waitable.is_invalid() {
                let _ = WaitForSingleObject(self.frame_waitable, 8);
            }
            self.dc.BeginDraw();
            self.dc.SetTransform(&Matrix3x2::identity());
            self.dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
    }

    pub fn end_draw(&self) -> windows::core::Result<()> {
        unsafe {
            self.dc.EndDraw(None, None)?;
            self.swap_chain.Present(0, Default::default()).ok()?;
        }
        Ok(())
    }

    pub fn set_brush(&self, color: D2D1_COLOR_F) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&color);
        }
        &self.brush
    }

    pub fn fill_rect(&self, r: Rect, c: D2D1_COLOR_F) {
        if c.a <= 0.001 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let b = self.set_brush(c);
        unsafe {
            self.dc.FillRectangle(&r.d2d(), b);
        }
    }

    pub fn fill_round(&self, r: Rect, rad: f32, c: D2D1_COLOR_F) {
        if c.a <= 0.001 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let rr = D2D1_ROUNDED_RECT {
            rect: r.d2d(),
            radiusX: rad,
            radiusY: rad,
        };
        let b = self.set_brush(c);
        unsafe {
            self.dc.FillRoundedRectangle(&rr, b);
        }
    }

    pub fn stroke_round(&self, r: Rect, rad: f32, width: f32, c: D2D1_COLOR_F) {
        if c.a <= 0.001 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let inset = width * 0.5;
        let rr = D2D1_ROUNDED_RECT {
            rect: r.inset(inset).d2d(),
            radiusX: (rad - inset).max(0.0),
            radiusY: (rad - inset).max(0.0),
        };
        let b = self.set_brush(c);
        unsafe {
            self.dc.DrawRoundedRectangle(&rr, b, width, None);
        }
    }

    pub fn draw_line(
        &self,
        p0: (f32, f32),
        p1: (f32, f32),
        width: f32,
        c: D2D1_COLOR_F,
        dashed: bool,
    ) {
        if c.a <= 0.001 {
            return;
        }
        let b = self.set_brush(c);
        let style = if dashed {
            Some(&self.dashed_stroke)
        } else {
            None
        };
        unsafe {
            self.dc
                .DrawLine(pt(p0.0, p0.1), pt(p1.0, p1.1), b, width, style);
        }
    }

    pub fn draw_line_round(&self, p0: (f32, f32), p1: (f32, f32), width: f32, c: D2D1_COLOR_F) {
        if c.a <= 0.001 {
            return;
        }
        let b = self.set_brush(c);
        unsafe {
            self.dc
                .DrawLine(pt(p0.0, p0.1), pt(p1.0, p1.1), b, width, Some(&self.round_stroke));
        }
    }

    pub fn fill_circle(&self, cx: f32, cy: f32, rad: f32, c: D2D1_COLOR_F) {
        if c.a <= 0.001 || rad <= 0.0 {
            return;
        }
        let b = self.set_brush(c);
        let ell = D2D1_ELLIPSE {
            point: pt(cx, cy),
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            self.dc.FillEllipse(&ell, b);
        }
    }

    pub fn ensure_shadows(&mut self, is_dark: bool) {
        if self.shadow_baked_dark == Some(is_dark) {
            return;
        }
        let prev_target = unsafe { self.dc.GetTarget().ok() };
        unsafe {
            self.dc.SetDpi(96.0, 96.0);
            self.dc.SetTransform(&Matrix3x2::identity());
        }
        self.shadow_card_r8 =
            self.bake_shadow_slice(8.0, 7.0, 2.5, if is_dark { 0.24 } else { 0.08 });
        self.shadow_card_r4 =
            self.bake_shadow_slice(4.0, 6.0, 2.0, if is_dark { 0.22 } else { 0.07 });
        self.shadow_popup_r8 =
            self.bake_shadow_slice(8.0, 14.0, 6.0, if is_dark { 0.38 } else { 0.13 });
        unsafe {
            self.dc.SetTarget(prev_target.as_ref());
            self.dc.SetDpi(self.dpi, self.dpi);
        }
        self.shadow_baked_dark = Some(is_dark);
    }

    fn bake_shadow_slice(&self, rad: f32, sigma: f32, dy: f32, alpha: f32) -> Option<ShadowSlice> {
        let pad = (sigma * 3.5).ceil() + dy.ceil() + 4.0;
        let core = (rad * 2.0 + 16.0).ceil();
        let tex_w = pad * 2.0 + core;
        let tex_u = tex_w as u32;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let dst_props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: props.pixelFormat,
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_NONE,
            ..Default::default()
        };
        let shape_bmp: ID2D1Bitmap1 = unsafe {
            self.dc
                .CreateBitmap(D2D_SIZE_U { width: tex_u, height: tex_u }, None, 0, &props)
                .ok()?
        };
        let baked_bmp: ID2D1Bitmap1 = unsafe {
            self.dc
                .CreateBitmap(D2D_SIZE_U { width: tex_u, height: tex_u }, None, 0, &dst_props)
                .ok()?
        };

        let shape_rr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F {
                left: pad,
                top: pad,
                right: pad + core,
                bottom: pad + core,
            },
            radiusX: rad,
            radiusY: rad,
        };
        unsafe {
            self.dc.SetTarget(&shape_bmp);
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            let wb = self.set_brush(D2D1_COLOR_F {
                r: 1.0,
                g: 1.0,
                b: 1.0,
                a: 1.0,
            });
            self.dc.FillRoundedRectangle(&shape_rr, wb);
            self.dc.EndDraw(None, None).ok()?;
        }

        let effect: ID2D1Effect = unsafe { self.dc.CreateEffect(&CLSID_D2D1Shadow).ok()? };
        let shape_img: ID2D1Image = shape_bmp.cast().ok()?;
        let col_vec: [f32; 4] = [0.0, 0.0, 0.0, alpha];
        let col_bytes: [u8; 16] = unsafe { std::mem::transmute(col_vec) };
        let opt_val: u32 = D2D1_SHADOW_OPTIMIZATION_QUALITY.0 as u32;
        unsafe {
            effect.SetInput(0, &shape_img, false);
            effect
                .SetValue(
                    D2D1_SHADOW_PROP_BLUR_STANDARD_DEVIATION.0 as u32,
                    D2D1_PROPERTY_TYPE_FLOAT,
                    &sigma.to_le_bytes(),
                )
                .ok()?;
            effect
                .SetValue(
                    D2D1_SHADOW_PROP_COLOR.0 as u32,
                    D2D1_PROPERTY_TYPE_VECTOR4,
                    &col_bytes,
                )
                .ok()?;
            effect
                .SetValue(
                    D2D1_SHADOW_PROP_OPTIMIZATION.0 as u32,
                    D2D1_PROPERTY_TYPE_ENUM,
                    &opt_val.to_le_bytes(),
                )
                .ok()?;
        }
        let out_img: ID2D1Image = unsafe { effect.GetOutput().ok()? };
        unsafe {
            self.dc.SetTarget(&baked_bmp);
            self.dc.BeginDraw();
            self.dc.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            let off = pt(0.0, dy);
            self.dc.DrawImage(
                &out_img,
                Some(&off),
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            let clear_b = self.set_brush(D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            });
            self.dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            self.dc.FillRoundedRectangle(&shape_rr, clear_b);
            self.dc.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
            self.dc.EndDraw(None, None).ok()?;
        }
        let bmp: ID2D1Bitmap = baked_bmp.cast().ok()?;
        Some(ShadowSlice {
            bmp,
            pad,
            cut: pad + rad.ceil(),
            tex_w,
        })
    }

    pub fn draw_shadow_9slice(&self, slice: &ShadowSlice, r: Rect, alpha: f32) {
        let alpha = alpha.clamp(0.0, 1.0);
        if alpha <= 0.001 || r.w <= 0.5 || r.h <= 0.5 {
            return;
        }
        let outer = Rect::new(
            r.x - slice.pad,
            r.y - slice.pad,
            r.w + slice.pad * 2.0,
            r.h + slice.pad * 2.0,
        );
        let c = slice.cut.min(outer.w * 0.5).min(outer.h * 0.5);
        let sc = slice.cut;
        let sw = slice.tex_w;
        let sx = [0.0, sc, sw - sc, sw];
        let sy = [0.0, sc, sw - sc, sw];
        let dx = [outer.x, outer.x + c, outer.right() - c, outer.right()];
        let dy = [outer.y, outer.y + c, outer.bottom() - c, outer.bottom()];
        for row in 0..3 {
            for col in 0..3 {
                if row == 1 && col == 1 {
                    continue;
                }
                if dx[col + 1] <= dx[col] + 0.05 || dy[row + 1] <= dy[row] + 0.05 {
                    continue;
                }
                let src = D2D_RECT_F {
                    left: sx[col],
                    top: sy[row],
                    right: sx[col + 1],
                    bottom: sy[row + 1],
                };
                let dst = D2D_RECT_F {
                    left: dx[col],
                    top: dy[row],
                    right: dx[col + 1],
                    bottom: dy[row + 1],
                };
                unsafe {
                    ID2D1RenderTarget::DrawBitmap(
                        &self.dc,
                        &slice.bmp,
                        Some(&dst),
                        alpha,
                        D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                        Some(&src),
                    );
                }
            }
        }
    }

    pub fn draw_card(&self, r: Rect, rad: f32, pal: &ThemePalette, shadow: bool, alpha: f32) {
        if shadow {
            let slice = if rad >= 6.0 {
                self.shadow_card_r8.as_ref()
            } else {
                self.shadow_card_r4.as_ref()
            };
            if let Some(s) = slice {
                self.draw_shadow_9slice(s, r, alpha);
            }
        }
        self.fill_round(
            r.inset(0.5),
            (rad - 0.5).max(0.0),
            with_alpha(pal.card_bg, alpha),
        );
        self.stroke_round(r, rad, 1.0, with_alpha(pal.card_border, alpha));
    }

    pub fn draw_popup_shadow(&self, r: Rect, rad: f32, pal: &ThemePalette, alpha: f32) {
        if let Some(ref s) = self.shadow_popup_r8 {
            self.draw_shadow_9slice(s, r, alpha);
            return;
        }
        let shadow_base = if pal.is_dark {
            crate::ui::theme::rgba(0x00, 0x00, 0x00, 0x55)
        } else {
            crate::ui::theme::rgba(0x00, 0x00, 0x00, 0x24)
        };
        for (i, spread, sw) in [(1.0f32, 0.48f32, 1.5f32), (2.5, 0.34, 2.0), (4.5, 0.20, 2.6)] {
            let sr = Rect::new(r.x - i * 0.45, r.y + i * 0.7, r.w + i * 0.9, r.h + i * 1.0);
            self.stroke_round(
                sr,
                rad + i * 0.35,
                sw,
                with_alpha(shadow_base, spread * alpha),
            );
        }
    }

    pub fn fill_solid_popup(&self, r: Rect, rad: f32, pal: &ThemePalette, opacity: f32) {
        self.draw_popup_shadow(r, rad, pal, opacity);
        self.fill_round(r, rad, pal.popup_bg);
        self.stroke_round(r, rad, 1.0, pal.flyout_border);
    }

    fn get_or_create_elev_stops(
        &self,
        kind: u8,
        is_dark: bool,
        pal: Option<&ThemePalette>,
    ) -> Option<ID2D1GradientStopCollection> {
        let key = (kind, is_dark);
        if let Some(hit) = self.elev_stops_cache.borrow().get(&key) {
            return Some(hit.clone());
        }
        let stops_vec: Vec<D2D1_GRADIENT_STOP> = match kind {
            1 => {
                if is_dark {
                    vec![
                        D2D1_GRADIENT_STOP {
                            position: 0.0,
                            color: crate::ui::theme::rgba(0xFF, 0xFF, 0xFF, 0x14),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 0.90,
                            color: crate::ui::theme::rgba(0xFF, 0xFF, 0xFF, 0x14),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.0,
                            color: crate::ui::theme::rgba(0x00, 0x00, 0x00, 0x24),
                        },
                    ]
                } else {
                    vec![
                        D2D1_GRADIENT_STOP {
                            position: 0.0,
                            color: crate::ui::theme::rgba(0xFF, 0xFF, 0xFF, 0x14),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 0.90,
                            color: crate::ui::theme::rgba(0xFF, 0xFF, 0xFF, 0x14),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.0,
                            color: crate::ui::theme::rgba(0x00, 0x00, 0x00, 0x66),
                        },
                    ]
                }
            }
            2 => {
                let p = pal?;
                vec![
                    D2D1_GRADIENT_STOP {
                        position: 0.00,
                        color: p.control_border,
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.93,
                        color: p.control_border,
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.97,
                        color: p.textbox_bottom_border,
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.00,
                        color: p.textbox_bottom_border,
                    },
                ]
            }
            _ => {
                if is_dark {
                    vec![
                        D2D1_GRADIENT_STOP {
                            position: 0.0,
                            color: crate::ui::theme::rgba(0xFF, 0xFF, 0xFF, 0x18),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 0.11,
                            color: crate::ui::theme::rgba(0xFF, 0xFF, 0xFF, 0x12),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.0,
                            color: crate::ui::theme::rgba(0xFF, 0xFF, 0xFF, 0x12),
                        },
                    ]
                } else {
                    vec![
                        D2D1_GRADIENT_STOP {
                            position: 0.0,
                            color: crate::ui::theme::rgba(0x00, 0x00, 0x00, 0x0F),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 0.89,
                            color: crate::ui::theme::rgba(0x00, 0x00, 0x00, 0x0F),
                        },
                        D2D1_GRADIENT_STOP {
                            position: 1.0,
                            color: crate::ui::theme::rgba(0x00, 0x00, 0x00, 0x29),
                        },
                    ]
                }
            }
        };
        let coll: ID2D1GradientStopCollection = unsafe {
            ID2D1RenderTarget::CreateGradientStopCollection(
                &self.dc,
                &stops_vec,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )
            .ok()?
        };
        self.elev_stops_cache.borrow_mut().insert(key, coll.clone());
        Some(coll)
    }

    fn create_vertical_elevation_brush(
        &self,
        r: Rect,
        accent: bool,
        is_dark: bool,
    ) -> Option<ID2D1Brush> {
        let coll = self.get_or_create_elev_stops(if accent { 1 } else { 0 }, is_dark, None)?;
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: pt(r.x, r.y),
            endPoint: pt(r.x, r.bottom().max(r.y + 1.0)),
        };
        let lgb: ID2D1LinearGradientBrush =
            unsafe { self.dc.CreateLinearGradientBrush(&props, None, &coll).ok()? };
        lgb.cast().ok()
    }

    pub fn stroke_control_elevation(&self, r: Rect, rad: f32, pal: &ThemePalette) {
        self.stroke_elevation_corners(r, (rad, rad, rad, rad), false, pal);
    }

    pub fn stroke_accent_elevation(&self, r: Rect, rad: f32, pal: &ThemePalette) {
        self.stroke_elevation_corners(r, (rad, rad, rad, rad), true, pal);
    }

    pub fn stroke_textbox_elevation(&self, r: Rect, rad: f32, pal: &ThemePalette) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        if let Some(coll) = self.get_or_create_elev_stops(2, pal.is_dark, Some(pal)) {
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                startPoint: pt(r.x, r.y),
                endPoint: pt(r.x, r.bottom().max(r.y + 1.0)),
            };
            if let Ok(lgb) = unsafe { self.dc.CreateLinearGradientBrush(&props, None, &coll) } {
                if let Ok(brush) = lgb.cast::<ID2D1Brush>() {
                    let rr = D2D1_ROUNDED_RECT {
                        rect: r.inset(0.5).d2d(),
                        radiusX: (rad - 0.5).max(0.0),
                        radiusY: (rad - 0.5).max(0.0),
                    };
                    unsafe {
                        self.dc.DrawRoundedRectangle(&rr, &brush, 1.0, None);
                    }
                    return;
                }
            }
        }
        self.stroke_round(r, rad, 1.0, pal.control_border);
    }

    pub fn stroke_elevation_corners(
        &self,
        r: Rect,
        corners: (f32, f32, f32, f32),
        accent: bool,
        pal: &ThemePalette,
    ) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let uniform = (corners.0 - corners.1).abs() < 0.05
            && (corners.0 - corners.2).abs() < 0.05
            && (corners.0 - corners.3).abs() < 0.05;
        if let Some(brush) = self.create_vertical_elevation_brush(r, accent, pal.is_dark) {
            if uniform {
                let rad = corners.0;
                let rr = D2D1_ROUNDED_RECT {
                    rect: r.inset(0.5).d2d(),
                    radiusX: (rad - 0.5).max(0.0),
                    radiusY: (rad - 0.5).max(0.0),
                };
                unsafe {
                    self.dc.DrawRoundedRectangle(&rr, &brush, 1.0, None);
                }
            } else {
                let ir = r.inset(0.5);
                if let Some(geo) = self.get_or_create_corners_geo(
                    ir.w,
                    ir.h,
                    (corners.0 - 0.5).max(0.0),
                    (corners.1 - 0.5).max(0.0),
                    (corners.2 - 0.5).max(0.0),
                    (corners.3 - 0.5).max(0.0),
                ) {
                    let mut prev = Matrix3x2::identity();
                    unsafe {
                        self.dc.GetTransform(&mut prev);
                        let combined = mul_m32(&Matrix3x2::translation(ir.x, ir.y), &prev);
                        self.dc.SetTransform(&combined);
                        self.dc.DrawGeometry(&geo, &brush, 1.0, None);
                        self.dc.SetTransform(&prev);
                    }
                }
            }
            return;
        }
        let fallback = if accent {
            crate::ui::theme::rgba(0xFF, 0xFF, 0xFF, 0x14)
        } else {
            pal.control_border
        };
        if uniform {
            self.stroke_round(r, corners.0, 1.0, fallback);
        } else {
            self.stroke_round_corners(
                r, corners.0, corners.1, corners.2, corners.3, 1.0, fallback,
            );
        }
    }

    fn get_or_create_corners_geo(
        &self,
        w: f32,
        h: f32,
        tl: f32,
        tr: f32,
        br: f32,
        bl: f32,
    ) -> Option<ID2D1PathGeometry> {
        let key = (
            (w * 4.0).round().max(1.0) as u32,
            (h * 4.0).round().max(1.0) as u32,
            (tl * 4.0).round().clamp(0.0, 65000.0) as u16,
            (tr * 4.0).round().clamp(0.0, 65000.0) as u16,
            (br * 4.0).round().clamp(0.0, 65000.0) as u16,
            (bl * 4.0).round().clamp(0.0, 65000.0) as u16,
        );
        if let Some(g) = self.corners_geo_cache.borrow().get(&key) {
            return Some(g.clone());
        }
        let geo = self.create_corners_geo(Rect::new(0.0, 0.0, w, h), tl, tr, br, bl)?;
        let mut cache = self.corners_geo_cache.borrow_mut();
        if cache.len() >= 128 {
            cache.clear();
        }
        cache.insert(key, geo.clone());
        Some(geo)
    }

    fn create_corners_geo(
        &self,
        r: Rect,
        tl: f32,
        tr: f32,
        br: f32,
        bl: f32,
    ) -> Option<ID2D1PathGeometry> {
        let geo = unsafe { self.d2d_factory.CreatePathGeometry().ok()? };
        let sink = unsafe { geo.Open().ok()? };
        let mw = r.w * 0.5;
        let mh = r.h * 0.5;
        let tl = tl.clamp(0.0, mw.min(mh));
        let tr = tr.clamp(0.0, mw.min(mh));
        let br = br.clamp(0.0, mw.min(mh));
        let bl = bl.clamp(0.0, mw.min(mh));
        unsafe {
            sink.BeginFigure(pt(r.x + tl, r.y), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLine(pt(r.right() - tr, r.y));
            if tr > 0.1 {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: pt(r.right(), r.y + tr),
                    size: D2D_SIZE_F {
                        width: tr,
                        height: tr,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            }
            sink.AddLine(pt(r.right(), r.bottom() - br));
            if br > 0.1 {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: pt(r.right() - br, r.bottom()),
                    size: D2D_SIZE_F {
                        width: br,
                        height: br,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            }
            sink.AddLine(pt(r.x + bl, r.bottom()));
            if bl > 0.1 {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: pt(r.x, r.bottom() - bl),
                    size: D2D_SIZE_F {
                        width: bl,
                        height: bl,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            }
            sink.AddLine(pt(r.x, r.y + tl));
            if tl > 0.1 {
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: pt(r.x + tl, r.y),
                    size: D2D_SIZE_F {
                        width: tl,
                        height: tl,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
            }
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close().ok()?;
        }
        Some(geo.into())
    }

    pub fn fill_round_corners(
        &self,
        r: Rect,
        tl: f32,
        tr: f32,
        br: f32,
        bl: f32,
        c: D2D1_COLOR_F,
    ) {
        if c.a <= 0.001 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        if let Some(geo) = self.get_or_create_corners_geo(r.w, r.h, tl, tr, br, bl) {
            let b = self.set_brush(c);
            let mut prev = Matrix3x2::identity();
            unsafe {
                self.dc.GetTransform(&mut prev);
                let combined = mul_m32(&Matrix3x2::translation(r.x, r.y), &prev);
                self.dc.SetTransform(&combined);
                self.dc.FillGeometry(&geo, b, None);
                self.dc.SetTransform(&prev);
            }
        }
    }

    pub fn stroke_round_corners(
        &self,
        r: Rect,
        tl: f32,
        tr: f32,
        br: f32,
        bl: f32,
        width: f32,
        c: D2D1_COLOR_F,
    ) {
        if c.a <= 0.001 || r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let ins = width * 0.5;
        let ir = r.inset(ins);
        if let Some(geo) = self.get_or_create_corners_geo(
            ir.w,
            ir.h,
            (tl - ins).max(0.0),
            (tr - ins).max(0.0),
            (br - ins).max(0.0),
            (bl - ins).max(0.0),
        ) {
            let b = self.set_brush(c);
            let mut prev = Matrix3x2::identity();
            unsafe {
                self.dc.GetTransform(&mut prev);
                let combined = mul_m32(&Matrix3x2::translation(ir.x, ir.y), &prev);
                self.dc.SetTransform(&combined);
                self.dc.DrawGeometry(&geo, b, width, None);
                self.dc.SetTransform(&prev);
            }
        }
    }

    pub fn push_clip(&self, r: Rect) {
        unsafe {
            self.dc.PushAxisAlignedClip(
                &r.d2d(),
                windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            );
        }
    }

    pub fn pop_clip(&self) {
        unsafe {
            self.dc.PopAxisAlignedClip();
        }
    }

    fn create_top_left_rounded_geo(&self, r: Rect, rad: f32) -> Option<ID2D1PathGeometry> {
        let geo = unsafe { self.d2d_factory.CreatePathGeometry().ok()? };
        let sink = unsafe { geo.Open().ok()? };
        let rr = rad.min(r.w * 0.5).min(r.h * 0.5);
        unsafe {
            sink.BeginFigure(pt(r.x, r.y + rr), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: pt(r.x + rr, r.y),
                size: D2D_SIZE_F {
                    width: rr,
                    height: rr,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: D2D1_ARC_SIZE_SMALL,
            });
            sink.AddLine(pt(r.right(), r.y));
            sink.AddLine(pt(r.right(), r.bottom()));
            sink.AddLine(pt(r.x, r.bottom()));
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close().ok()?;
        }
        Some(geo.into())
    }

    fn get_or_create_tl_geo(&mut self, w: f32, h: f32, rad: f32) -> Option<ID2D1PathGeometry> {
        let key = (
            (w * 10.0).round().max(1.0) as u32,
            (h * 10.0).round().max(1.0) as u32,
            (rad * 10.0).round().max(0.0) as u32,
        );
        if let Some(g) = self.tl_geo_cache.get(&key) {
            return Some(g.clone());
        }
        if self.tl_geo_cache.len() > 64 {
            self.tl_geo_cache.clear();
        }
        let geo = self.create_top_left_rounded_geo(Rect::new(0.0, 0.0, w, h), rad)?;
        self.tl_geo_cache.insert(key, geo.clone());
        Some(geo)
    }

    pub fn fill_top_left_rounded(&mut self, dst: Rect, rad: f32, c: D2D1_COLOR_F) {
        if c.a <= 0.001 || dst.w <= 0.5 || dst.h <= 0.5 {
            return;
        }
        if let Some(geo) = self.get_or_create_tl_geo(dst.w, dst.h, rad) {
            let b = self.set_brush(c).clone();
            let mut prev = Matrix3x2::identity();
            unsafe {
                self.dc.GetTransform(&mut prev);
                let combined = mul_m32(&Matrix3x2::translation(dst.x, dst.y), &prev);
                self.dc.SetTransform(&combined);
                self.dc.FillGeometry(&geo, &b, None);
                self.dc.SetTransform(&prev);
            }
        }
    }

    pub fn stroke_top_left_rounded_edge(&mut self, dst: Rect, rad: f32, c: D2D1_COLOR_F) {
        if c.a <= 0.001 || dst.w <= 2.0 || dst.h <= 2.0 {
            return;
        }
        let rr = rad.min(dst.w * 0.5).min(dst.h * 0.5);
        if let Ok(geo) = unsafe { self.d2d_factory.CreatePathGeometry() } {
            if let Ok(sink) = unsafe { geo.Open() } {
                unsafe {
                    sink.BeginFigure(
                        pt(dst.x + 0.5, dst.bottom()),
                        windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_BEGIN_HOLLOW,
                    );
                    sink.AddLine(pt(dst.x + 0.5, dst.y + rr));
                    sink.AddArc(&D2D1_ARC_SEGMENT {
                        point: pt(dst.x + rr, dst.y + 0.5),
                        size: D2D_SIZE_F {
                            width: rr,
                            height: rr,
                        },
                        rotationAngle: 0.0,
                        sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                        arcSize: D2D1_ARC_SIZE_SMALL,
                    });
                    sink.AddLine(pt(dst.right(), dst.y + 0.5));
                    sink.EndFigure(
                        windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_END_OPEN,
                    );
                    if sink.Close().is_ok() {
                        let b = self.set_brush(c).clone();
                        self.dc.DrawGeometry(&geo, &b, 1.0, None);
                    }
                }
            }
        }
    }

    fn get_or_create_offscreen_scale_bmp(&self) -> Option<ID2D1Bitmap1> {
        let dpi_q = (self.dpi * 10.0).round() as u32;
        if let Some((ref bmp, bw, bh, bd)) = *self.offscreen_scale_bmp.borrow() {
            if bw == self.width_px && bh == self.height_px && bd == dpi_q {
                return Some(bmp.clone());
            }
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: self.dpi,
            dpiY: self.dpi,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET,
            ..Default::default()
        };
        let bmp = unsafe {
            self.dc
                .CreateBitmap(
                    D2D_SIZE_U {
                        width: self.width_px.max(1),
                        height: self.height_px.max(1),
                    },
                    None,
                    0,
                    &props,
                )
                .ok()?
        };
        *self.offscreen_scale_bmp.borrow_mut() =
            Some((bmp.clone(), self.width_px, self.height_px, dpi_q));
        Some(bmp)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_transform_opacity(
        &self,
        bounds: Rect,
        dx: f32,
        dy: f32,
        sx: f32,
        sy: f32,
        pivot_x: f32,
        pivot_y: f32,
        opacity: f32,
    ) -> TransformOpacityGuard {
        let mut prev = Matrix3x2::identity();
        unsafe {
            self.dc.GetTransform(&mut prev);
        }
        let has_scale = (sx - 1.0).abs() > 0.0005 || (sy - 1.0).abs() > 0.0005;
        let changed_transform = dx.abs() > 0.01 || dy.abs() > 0.01 || has_scale;
        let op = opacity.clamp(0.0, 1.0);

        // Render scaled modals/popups at crisp 1:1 into an offscreen bitmap and composite with GPU scaling
        // (matches WinUI 3 Composition Visual scaling — eliminates DirectWrite glyph re-hinting jitter).
        if has_scale && !self.offscreen_active.get() && self.transform_depth.get() == 0 {
            if let Some(bmp) = self.get_or_create_offscreen_scale_bmp() {
                let prev_target = unsafe { self.dc.GetTarget().ok() };
                let local = Matrix3x2 {
                    M11: sx,
                    M12: 0.0,
                    M21: 0.0,
                    M22: sy,
                    M31: pivot_x * (1.0 - sx) + dx,
                    M32: pivot_y * (1.0 - sy) + dy,
                };
                self.offscreen_active.set(true);
                unsafe {
                    self.dc.SetTarget(&bmp);
                    self.dc.SetTransform(&Matrix3x2::identity());
                    self.dc.Clear(Some(&D2D1_COLOR_F {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: 0.0,
                    }));
                }
                return TransformOpacityGuard {
                    prev_transform: prev,
                    changed_transform: false,
                    layer: None,
                    offscreen: Some(OffscreenScaleState {
                        prev_target,
                        bmp,
                        local_transform: local,
                        opacity: op,
                    }),
                };
            }
        }

        if changed_transform {
            self.transform_depth.set(self.transform_depth.get() + 1);
            let local = Matrix3x2 {
                M11: sx,
                M12: 0.0,
                M21: 0.0,
                M22: sy,
                M31: pivot_x * (1.0 - sx) + dx,
                M32: pivot_y * (1.0 - sy) + dy,
            };
            let combined = mul_m32(&local, &prev);
            unsafe {
                self.dc.SetTransform(&combined);
            }
        }
        let layer = if op < 0.999 {
            if let Ok(l) = unsafe { self.dc.CreateLayer(None) } {
                let padded = Rect::new(
                    bounds.x - 16.0,
                    bounds.y - 16.0,
                    bounds.w + 32.0,
                    bounds.h + 36.0,
                );
                let params = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: padded.d2d(),
                    geometricMask: std::mem::ManuallyDrop::new(None),
                    maskAntialiasMode:
                        windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: op,
                    opacityBrush: std::mem::ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                unsafe {
                    self.dc.PushLayer(&params, &l);
                }
                Some(l)
            } else {
                None
            }
        } else {
            None
        };
        TransformOpacityGuard {
            prev_transform: prev,
            changed_transform,
            layer,
            offscreen: None,
        }
    }

    pub fn pop_transform_opacity(&self, guard: TransformOpacityGuard) {
        if let Some(off) = guard.offscreen {
            self.offscreen_active.set(false);
            let (lw, lh) = self.logical_size();
            let dst = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: lw,
                bottom: lh,
            };
            let combined = mul_m32(&off.local_transform, &guard.prev_transform);
            unsafe {
                self.dc.SetTarget(off.prev_target.as_ref());
                self.dc.SetTransform(&combined);
                self.dc.DrawBitmap(
                    &off.bmp,
                    Some(&dst),
                    off.opacity,
                    D2D1_INTERPOLATION_MODE_LINEAR,
                    None,
                    None,
                );
                self.dc.SetTransform(&guard.prev_transform);
            }
            return;
        }
        if guard.layer.is_some() {
            unsafe {
                self.dc.PopLayer();
            }
        }
        if guard.changed_transform {
            self.transform_depth
                .set(self.transform_depth.get().saturating_sub(1));
            unsafe {
                self.dc.SetTransform(&guard.prev_transform);
            }
        }
    }

    pub fn draw_progress_ring(
        &self,
        cx: f32,
        cy: f32,
        radius: f32,
        stroke: f32,
        elapsed_sec: f32,
        c: D2D1_COLOR_F,
    ) {
        let Ok(geo) = (unsafe { self.d2d_factory.CreatePathGeometry() }) else {
            return;
        };
        let Ok(sink) = (unsafe { geo.Open() }) else {
            return;
        };
        let t = elapsed_sec.rem_euclid(2.0) / 2.0;
        let base_rot = -90.0 + 900.0 * t;
        let (trim_start, trim_end) = if t < 0.5 {
            let e = crate::ui::anim::cubic_bezier_y(0.167, 0.167, 0.833, 0.833, t * 2.0);
            (0.0, 0.03 + 0.47 * e)
        } else {
            let e = crate::ui::anim::cubic_bezier_y(0.167, 0.167, 0.833, 0.833, (t - 0.5) * 2.0);
            (0.50 * e, 0.50 + 0.03 * e)
        };
        let start_deg = base_rot + trim_start * 360.0;
        let sweep_deg = ((trim_end - trim_start) * 360.0).clamp(4.0, 355.0);
        let start_rad = start_deg.to_radians();
        let end_rad = (start_deg + sweep_deg).to_radians();
        let p0 = pt(cx + radius * start_rad.cos(), cy + radius * start_rad.sin());
        let p1 = pt(cx + radius * end_rad.cos(), cy + radius * end_rad.sin());
        unsafe {
            sink.BeginFigure(
                p0,
                windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_BEGIN_HOLLOW,
            );
            sink.AddArc(&D2D1_ARC_SEGMENT {
                point: p1,
                size: D2D_SIZE_F {
                    width: radius,
                    height: radius,
                },
                rotationAngle: 0.0,
                sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                arcSize: if sweep_deg >= 180.0 {
                    D2D1_ARC_SIZE_LARGE
                } else {
                    D2D1_ARC_SIZE_SMALL
                },
            });
            sink.EndFigure(windows::Win32::Graphics::Direct2D::Common::D2D1_FIGURE_END_OPEN);
            if sink.Close().is_ok() {
                let b = self.set_brush(c);
                self.dc.DrawGeometry(&geo, b, stroke, &self.round_stroke);
            }
        }
    }

    fn text_format(&mut self, kind: FontKind, custom_size: Option<f32>) -> IDWriteTextFormat {
        let disp = self.ui_font_display;
        let body = self.ui_font_text;
        let small = self.ui_font_small;
        let (family, default_sz, bold) = match kind {
            FontKind::Title => (disp, 28.0, true),
            FontKind::TitleSmall => (disp, 22.0, true),
            FontKind::Subtitle => (disp, 18.0, true),
            FontKind::Body => (body, 14.0, false),
            FontKind::BodyStrong => (body, 14.0, true),
            FontKind::Caption => (small, 12.0, false),
            FontKind::CaptionStrong => (small, 12.0, true),
            FontKind::Icon => ("Segoe Fluent Icons", 16.0, false),
        };
        let sz = custom_size.unwrap_or(default_sz);
        let key = (kind as u8, (sz * 10.0).round() as u16);
        if let Some(f) = self.formats.get(&key) {
            return f.clone();
        }
        let fmt = create_text_format(&self.dwrite, family, sz, bold).unwrap_or_else(|_| {
            create_text_format(&self.dwrite, "Microsoft YaHei UI", sz, bold).unwrap()
        });
        self.formats.insert(key, fmt.clone());
        fmt
    }

    #[allow(clippy::too_many_arguments)]
    fn get_or_create_text_layout(
        &mut self,
        text: &str,
        kind: FontKind,
        custom_size: Option<f32>,
        max_w: f32,
        max_h: f32,
        halign: TextAlign,
        valign: VAlign,
        wrap: bool,
        ellipsis: bool,
    ) -> Option<(IDWriteTextLayout, f32, f32)> {
        let sz_q = custom_size
            .map(|s| (s * 4.0).round().clamp(1.0, 65000.0) as u16)
            .unwrap_or(0);
        let key = TextLayoutKey {
            text: text.to_string(),
            kind,
            size_q: sz_q,
            max_w_q: (max_w.max(1.0) * 2.0).round() as u32,
            max_h_q: (max_h.max(1.0) * 2.0).round() as u32,
            halign: match halign {
                TextAlign::Left => 0,
                TextAlign::Center => 1,
                TextAlign::Right => 2,
            },
            valign: match valign {
                VAlign::Top => 0,
                VAlign::Center => 1,
            },
            wrap,
            ellipsis,
        };
        if let Some(hit) = self.text_layout_cache.get(&key) {
            return Some(hit.clone());
        }
        let fmt = self.text_format(kind, custom_size);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let Ok(layout) =
            (unsafe { self.dwrite.CreateTextLayout(&wide, &fmt, max_w.max(1.0), max_h.max(1.0)) })
        else {
            return None;
        };
        apply_cjk_regular_weight(&layout, &wide, kind);
        unsafe {
            let _ = layout.SetWordWrapping(if wrap {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                DWRITE_WORD_WRAPPING_NO_WRAP
            });
            if wrap && !matches!(kind, FontKind::Icon) {
                let sz = custom_size.unwrap_or(match kind {
                    FontKind::Title => 28.0,
                    FontKind::TitleSmall => 22.0,
                    FontKind::Subtitle => 18.0,
                    FontKind::Body | FontKind::BodyStrong => 14.0,
                    FontKind::Caption | FontKind::CaptionStrong => 12.0,
                    FontKind::Icon => 16.0,
                });
                let line_h = (sz * 1.42).round();
                let baseline = (sz * 1.12).round();
                let _ = layout.SetLineSpacing(
                    DWRITE_LINE_SPACING_METHOD_UNIFORM,
                    line_h,
                    baseline,
                );
            }
            let _ = layout.SetTextAlignment(match halign {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = layout.SetParagraphAlignment(match valign {
                VAlign::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                VAlign::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
            });
            if ellipsis {
                let trim = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = layout.SetTrimming(&trim, &self.ellipsis_trim);
            }
            let mut metrics = DWRITE_TEXT_METRICS::default();
            let (mw, mh) = if layout.GetMetrics(&mut metrics).is_ok() {
                (metrics.widthIncludingTrailingWhitespace, metrics.height)
            } else {
                (0.0, 0.0)
            };
            if self.text_layout_cache.len() >= 700 {
                self.text_layout_cache.clear();
            }
            self.text_layout_cache.insert(key, (layout.clone(), mw, mh));
            Some((layout, mw, mh))
        }
    }

    pub fn measure_text(
        &mut self,
        text: &str,
        kind: FontKind,
        custom_size: Option<f32>,
        max_w: f32,
        wrap: bool,
    ) -> (f32, f32) {
        if text.is_empty() {
            return (0.0, 0.0);
        }
        if let Some((_, mw, mh)) = self.get_or_create_text_layout(
            text,
            kind,
            custom_size,
            max_w,
            4000.0,
            TextAlign::Left,
            VAlign::Top,
            wrap,
            false,
        ) {
            (mw, mh)
        } else {
            (0.0, 0.0)
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        text: &str,
        r: Rect,
        kind: FontKind,
        custom_size: Option<f32>,
        color: D2D1_COLOR_F,
        halign: TextAlign,
        valign: VAlign,
        wrap: bool,
        ellipsis: bool,
    ) {
        if text.is_empty() || color.a <= 0.001 || r.w <= 0.5 || r.h <= 0.5 {
            return;
        }
        let Some((layout, _, _)) = self.get_or_create_text_layout(
            text,
            kind,
            custom_size,
            r.w,
            r.h,
            halign,
            valign,
            wrap,
            ellipsis,
        ) else {
            return;
        };
        unsafe {
            let b = self.set_brush(color);
            let mut opts = D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT;
            if self.transform_depth.get() > 0 {
                opts |= D2D1_DRAW_TEXT_OPTIONS_NO_SNAP;
            }
            self.dc.DrawTextLayout(pt(r.x, r.y), &layout, b, opts);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_editable_text(
        &mut self,
        text: &str,
        placeholder: &str,
        r: Rect,
        sel_start: u32,
        sel_end: u32,
        caret_visible: bool,
        pal: &ThemePalette,
    ) -> f32 {
        if r.w <= 1.0 || r.h <= 1.0 {
            return 0.0;
        }
        self.push_clip(r);
        if text.is_empty() {
            if !placeholder.is_empty() {
                self.draw_text(
                    placeholder,
                    r,
                    FontKind::Body,
                    None,
                    pal.text_secondary,
                    TextAlign::Left,
                    VAlign::Center,
                    false,
                    true,
                );
            }
            if caret_visible {
                let caret_r = Rect::new(r.x + 1.0, r.y + (r.h - 17.0) * 0.5, 1.5, 17.0);
                self.fill_rect(caret_r, pal.text_primary);
            }
            self.pop_clip();
            return 0.0;
        }

        let fmt = self.text_format(FontKind::Body, None);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let len = wide.len() as u32;
        let ss = sel_start.min(len);
        let se = sel_end.min(len);
        let mut out_scroll_x = 0.0f32;
        if let Ok(layout) =
            unsafe { self.dwrite.CreateTextLayout(&wide, &fmt, 10000.0, r.h.max(20.0)) }
        {
            unsafe {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);

                let mut sx = 0.0f32;
                let mut sy = 0.0f32;
                let mut hm = DWRITE_HIT_TEST_METRICS::default();
                let _ = layout.HitTestTextPosition(ss, false, &mut sx, &mut sy, &mut hm);

                let mut cx = 0.0f32;
                let mut cy = 0.0f32;
                let _ = layout.HitTestTextPosition(se, false, &mut cx, &mut cy, &mut hm);

                let mut tm = DWRITE_TEXT_METRICS::default();
                let _ = layout.GetMetrics(&mut tm);
                let th = tm.height.max(17.0);
                let ty = r.y + (r.h - th) * 0.5;
                let scroll_x = if cx > r.w - 3.0 {
                    cx - (r.w - 3.0)
                } else {
                    0.0
                };
                out_scroll_x = scroll_x;

                if ss != se {
                    let x0 = r.x + sx.min(cx) - scroll_x;
                    let w = (cx - sx).abs();
                    if w > 0.5 {
                        self.fill_rect(
                            Rect::new(x0, r.y + (r.h - 18.0) * 0.5, w, 18.0),
                            with_alpha(pal.accent, 0.28),
                        );
                    }
                }

                let b = self.set_brush(pal.text_primary);
                self.dc.DrawTextLayout(
                    pt(r.x - scroll_x, ty),
                    &layout,
                    b,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );

                if caret_visible {
                    let caret_x = (r.x + cx - scroll_x).clamp(r.x, r.right() - 1.5);
                    self.fill_rect(
                        Rect::new(caret_x, r.y + (r.h - 17.0) * 0.5, 1.5, 17.0),
                        pal.text_primary,
                    );
                }
            }
        }
        self.pop_clip();
        out_scroll_x
    }

    pub fn hit_test_editable_text(
        &mut self,
        text: &str,
        r: Rect,
        click_x: f32,
        scroll_x: f32,
    ) -> u32 {
        if text.is_empty() || r.w <= 1.0 {
            return 0;
        }
        let fmt = self.text_format(FontKind::Body, None);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let len = wide.len() as u32;
        if let Ok(layout) =
            unsafe { self.dwrite.CreateTextLayout(&wide, &fmt, 10000.0, r.h.max(20.0)) }
        {
            unsafe {
                let _ = layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
                let _ = layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
                let mut is_trailing = windows::core::BOOL::from(false);
                let mut is_inside = windows::core::BOOL::from(false);
                let mut hm = DWRITE_HIT_TEST_METRICS::default();
                let rel_x = (click_x - r.x + scroll_x).max(0.0);
                if layout
                    .HitTestPoint(rel_x, r.h * 0.5, &mut is_trailing, &mut is_inside, &mut hm)
                    .is_ok()
                {
                    let pos = hm.textPosition
                        + if is_trailing.as_bool() { hm.length } else { 0 };
                    return pos.min(len);
                }
            }
        }
        len
    }

    pub fn draw_glyph(&mut self, ch: char, r: Rect, size: f32, color: D2D1_COLOR_F) {
        let mut buf = [0u8; 4];
        let s = ch.encode_utf8(&mut buf);
        self.draw_text(
            s,
            r,
            FontKind::Icon,
            Some(size),
            color,
            TextAlign::Center,
            VAlign::Center,
            false,
            false,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_glyph_transformed(
        &mut self,
        ch: char,
        r: Rect,
        size: f32,
        dx: f32,
        dy: f32,
        scale: f32,
        deg: f32,
        color: D2D1_COLOR_F,
    ) {
        if (scale - 1.0).abs() <= 0.001
            && deg.abs() <= 0.05
            && dx.abs() <= 0.01
            && dy.abs() <= 0.01
        {
            self.draw_glyph(ch, r, size, color);
            return;
        }
        let mut prev = Matrix3x2::identity();
        unsafe {
            self.dc.GetTransform(&mut prev);
        }
        let rad = deg.to_radians();
        let cs = rad.cos() * scale;
        let sn = rad.sin() * scale;
        let cx = r.cx();
        let cy = r.cy();
        let m = Matrix3x2 {
            M11: cs,
            M12: sn,
            M21: -sn,
            M22: cs,
            M31: cx - cx * cs + cy * sn + dx,
            M32: cy - cx * sn - cy * cs + dy,
        };
        let combined = mul_m32(&m, &prev);
        unsafe {
            self.dc.SetTransform(&combined);
        }
        self.draw_glyph(ch, r, size, color);
        unsafe {
            self.dc.SetTransform(&prev);
        }
    }

    pub fn decode_bitmap_from_bytes(&self, bytes: &[u8], max_dim: u32) -> Option<ID2D1Bitmap> {
        let img = decode_with_wic("", bytes, max_dim).ok()?;
        self.create_bitmap_from_bgra(img.width, img.height, &img.bgra)
    }

    pub fn draw_bitmap_cover_rounded(
        &self,
        bmp: &ID2D1Bitmap,
        dst: Rect,
        rad: f32,
        opacity: f32,
    ) {
        self.draw_bitmap_rounded_mode(bmp, dst, rad, opacity, true);
    }

    pub fn draw_bitmap_contain_rounded(
        &self,
        bmp: &ID2D1Bitmap,
        dst: Rect,
        rad: f32,
        opacity: f32,
    ) {
        self.draw_bitmap_rounded_mode(bmp, dst, rad, opacity, false);
    }

    fn create_hq_bitmap_brush(
        &self,
        bmp: &ID2D1Bitmap,
        b_props: &D2D1_BRUSH_PROPERTIES,
    ) -> Option<ID2D1Brush> {
        for mode in [
            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
            D2D1_INTERPOLATION_MODE_CUBIC,
            D2D1_INTERPOLATION_MODE_LINEAR,
        ] {
            let bb_props = D2D1_BITMAP_BRUSH_PROPERTIES1 {
                extendModeX: D2D1_EXTEND_MODE_CLAMP,
                extendModeY: D2D1_EXTEND_MODE_CLAMP,
                interpolationMode: mode,
            };
            if let Ok(bb) =
                unsafe { self.dc.CreateBitmapBrush(bmp, Some(&bb_props), Some(b_props)) }
            {
                if let Ok(brush) = bb.cast::<ID2D1Brush>() {
                    return Some(brush);
                }
            }
        }
        None
    }

    pub fn draw_bitmap_cover_top_rounded(
        &self,
        bmp: &ID2D1Bitmap,
        dst: Rect,
        rad: f32,
        opacity: f32,
    ) {
        if opacity <= 0.001 || dst.w <= 0.5 || dst.h <= 0.5 {
            return;
        }
        let sz = unsafe { bmp.GetSize() };
        if sz.width <= 0.0 || sz.height <= 0.0 {
            return;
        }
        let scale = (dst.w / sz.width).max(dst.h / sz.height);
        let ox = (dst.w - sz.width * scale) * 0.5;
        let oy = (dst.h - sz.height * scale) * 0.5;
        let b_props = D2D1_BRUSH_PROPERTIES {
            opacity: opacity.clamp(0.0, 1.0),
            transform: Matrix3x2 {
                M11: scale,
                M12: 0.0,
                M21: 0.0,
                M22: scale,
                M31: ox,
                M32: oy,
            },
        };
        if let Some(brush) = self.create_hq_bitmap_brush(bmp, &b_props) {
            if let Some(geo) = self.get_or_create_corners_geo(dst.w, dst.h, rad, rad, 0.0, 0.0) {
                let mut prev = Matrix3x2::identity();
                unsafe {
                    self.dc.GetTransform(&mut prev);
                    let combined = mul_m32(&Matrix3x2::translation(dst.x, dst.y), &prev);
                    self.dc.SetTransform(&combined);
                    self.dc.FillGeometry(&geo, &brush, None);
                    self.dc.SetTransform(&prev);
                }
            }
        }
    }

    fn draw_bitmap_rounded_mode(
        &self,
        bmp: &ID2D1Bitmap,
        dst: Rect,
        rad: f32,
        opacity: f32,
        cover: bool,
    ) {
        if opacity <= 0.001 || dst.w <= 0.5 || dst.h <= 0.5 {
            return;
        }
        let sz = unsafe { bmp.GetSize() };
        if sz.width <= 0.0 || sz.height <= 0.0 {
            return;
        }
        let scale = if cover {
            (dst.w / sz.width).max(dst.h / sz.height)
        } else {
            (dst.w / sz.width).min(dst.h / sz.height)
        };
        let draw_w = sz.width * scale;
        let draw_h = sz.height * scale;
        let ox = dst.x + (dst.w - draw_w) * 0.5;
        let oy = dst.y + (dst.h - draw_h) * 0.5;
        let clip_dst = if cover {
            dst
        } else {
            Rect::new(ox, oy, draw_w, draw_h)
        };
        let b_props = D2D1_BRUSH_PROPERTIES {
            opacity: opacity.clamp(0.0, 1.0),
            transform: Matrix3x2 {
                M11: scale,
                M12: 0.0,
                M21: 0.0,
                M22: scale,
                M31: ox,
                M32: oy,
            },
        };
        if let Some(brush) = self.create_hq_bitmap_brush(bmp, &b_props) {
            let rr = D2D1_ROUNDED_RECT {
                rect: clip_dst.d2d(),
                radiusX: rad,
                radiusY: rad,
            };
            unsafe {
                self.dc.FillRoundedRectangle(&rr, &brush);
            }
        }
    }

    pub fn create_bitmap_from_bgra(&self, w: u32, h: u32, bgra: &[u8]) -> Option<ID2D1Bitmap> {
        let props = D2D1_BITMAP_PROPERTIES {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
        };
        unsafe {
            ID2D1RenderTarget::CreateBitmap(
                &self.dc,
                D2D_SIZE_U {
                    width: w,
                    height: h,
                },
                Some(bgra.as_ptr() as _),
                w * 4,
                &props,
            )
            .ok()
        }
    }
}

fn create_d3d_device() -> windows::core::Result<(ID3D11Device, bool)> {
    let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0];
    let mut dev = None;
    let hr = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            None,
        )
    };
    if hr.is_ok() {
        if let Some(d) = dev {
            return Ok((d, true));
        }
    }
    let mut warp = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut warp),
            None,
            None,
        )?;
    }
    Ok((warp.unwrap(), false))
}

#[inline]
fn is_cjk_u16(u: u16) -> bool {
    (0x2E80..=0x9FFF).contains(&u)
        || (0xF900..=0xFAFF).contains(&u)
        || (0xFF00..=0xFFEF).contains(&u)
}

fn apply_cjk_regular_weight(layout: &IDWriteTextLayout, wide: &[u16], kind: FontKind) {
    if !matches!(
        kind,
        FontKind::Title
            | FontKind::TitleSmall
            | FontKind::Subtitle
            | FontKind::BodyStrong
            | FontKind::CaptionStrong
    ) {
        return;
    }
    let mut i = 0;
    while i < wide.len() {
        if is_cjk_u16(wide[i]) {
            let start = i;
            i += 1;
            while i < wide.len() && is_cjk_u16(wide[i]) {
                i += 1;
            }
            unsafe {
                let _ = layout.SetFontWeight(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_TEXT_RANGE {
                        startPosition: start as u32,
                        length: (i - start) as u32,
                    },
                );
            }
        } else {
            i += 1;
        }
    }
}

fn create_text_format(
    dw: &IDWriteFactory,
    family: &str,
    size: f32,
    bold: bool,
) -> windows::core::Result<IDWriteTextFormat> {
    let fam = HSTRING::from(family);
    let loc = HSTRING::from("zh-CN");
    unsafe {
        dw.CreateTextFormat(
            &fam,
            None,
            if bold {
                DWRITE_FONT_WEIGHT_SEMI_BOLD
            } else {
                DWRITE_FONT_WEIGHT_NORMAL
            },
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            &loc,
        )
    }
}

pub fn progress_ring_elapsed(now: Instant) -> f32 {
    static BASE: OnceLock<Instant> = OnceLock::new();
    let b = *BASE.get_or_init(Instant::now);
    now.saturating_duration_since(b).as_secs_f32()
}

// ---------------- Image Cache & WIC Async Decoder ----------------

pub struct DecodedImage {
    pub key: String,
    pub width: u32,
    pub height: u32,
    pub orig_width: u32,
    pub orig_height: u32,
    pub bgra: Vec<u8>,
}

pub struct CachedBitmap {
    pub bmp: ID2D1Bitmap,
    pub orig_width: u32,
    pub orig_height: u32,
    pub inserted_at: Instant,
}

pub struct ImageCache {
    max_entries: usize,
    bitmaps: HashMap<String, CachedBitmap>,
    lru: VecDeque<String>,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
}

impl ImageCache {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries,
            bitmaps: HashMap::new(),
            lru: VecDeque::new(),
            in_flight: HashSet::new(),
            failed: HashSet::new(),
        }
    }

    pub fn get(&self, key: &str) -> Option<&CachedBitmap> {
        self.bitmaps.get(key)
    }

    pub fn is_loading(&self, key: &str) -> bool {
        self.in_flight.contains(key)
    }

    pub fn is_failed(&self, key: &str) -> bool {
        self.failed.contains(key)
    }

    pub fn needs_fetch(&self, key: &str) -> bool {
        !key.is_empty()
            && !self.bitmaps.contains_key(key)
            && !self.in_flight.contains(key)
            && !self.failed.contains(key)
    }

    pub fn mark_loading(&mut self, key: &str) {
        self.in_flight.insert(key.to_string());
    }

    pub fn insert_decoded(&mut self, gfx: &Gfx, img: DecodedImage) {
        self.in_flight.remove(&img.key);
        let Some(bmp) = gfx.create_bitmap_from_bgra(img.width, img.height, &img.bgra) else {
            self.failed.insert(img.key);
            return;
        };
        if self.bitmaps.len() >= self.max_entries {
            while let Some(old) = self.lru.pop_front() {
                if self.bitmaps.remove(&old).is_some() {
                    break;
                }
            }
        }
        self.bitmaps.insert(
            img.key.clone(),
            CachedBitmap {
                bmp,
                orig_width: img.orig_width,
                orig_height: img.orig_height,
                inserted_at: Instant::now(),
            },
        );
        self.lru.push_back(img.key);
    }

    pub fn mark_failed(&mut self, key: &str) {
        self.in_flight.remove(key);
        self.failed.insert(key.to_string());
    }

    pub fn clear(&mut self) {
        self.bitmaps.clear();
        self.lru.clear();
        self.failed.clear();
    }

    pub fn len(&self) -> usize {
        self.bitmaps.len()
    }

    pub fn any_fading_in(&self, now: Instant) -> bool {
        self.bitmaps
            .values()
            .any(|b| now.saturating_duration_since(b.inserted_at).as_secs_f32() < 0.20)
    }
}

pub async fn fetch_and_decode_image(
    key: String,
    url: String,
    max_dim: u32,
) -> Result<DecodedImage, String> {
    let resp = http_client()
        .get(&url)
        .send()
        .await
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?.to_vec();
    tokio::task::spawn_blocking(move || decode_with_wic(&key, &bytes, max_dim))
        .await
        .map_err(|e| e.to_string())?
}

pub fn decode_with_wic(key: &str, bytes: &[u8], max_dim: u32) -> Result<DecodedImage, String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| e.to_string())?;
        let stream = factory.CreateStream().map_err(|e| e.to_string())?;
        stream
            .InitializeFromMemory(bytes)
            .map_err(|e| e.to_string())?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .map_err(|e| e.to_string())?;
        let frame = decoder.GetFrame(0).map_err(|e| e.to_string())?;
        let mut orig_w = 0u32;
        let mut orig_h = 0u32;
        frame
            .GetSize(&mut orig_w, &mut orig_h)
            .map_err(|e| e.to_string())?;
        if orig_w == 0 || orig_h == 0 || orig_w > 12000 || orig_h > 12000 {
            return Err("invalid image size".into());
        }

        let (target_w, target_h, source): (u32, u32, IWICBitmapSource) =
            if max_dim > 0 && (orig_w > max_dim || orig_h > max_dim) {
                let ratio = (max_dim as f32 / orig_w as f32).min(max_dim as f32 / orig_h as f32);
                let tw = ((orig_w as f32 * ratio).round() as u32).max(1);
                let th = ((orig_h as f32 * ratio).round() as u32).max(1);
                let scaler = factory.CreateBitmapScaler().map_err(|e| e.to_string())?;
                scaler
                    .Initialize(&frame, tw, th, WICBitmapInterpolationModeFant)
                    .map_err(|e| e.to_string())?;
                (tw, th, scaler.cast().map_err(|e| e.to_string())?)
            } else {
                (orig_w, orig_h, frame.cast().map_err(|e| e.to_string())?)
            };

        let converter = factory.CreateFormatConverter().map_err(|e| e.to_string())?;
        converter
            .Initialize(
                &source,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .map_err(|e| e.to_string())?;
        let stride = target_w * 4;
        let mut bgra = vec![0u8; (stride * target_h) as usize];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut bgra)
            .map_err(|e| e.to_string())?;
        Ok(DecodedImage {
            key: key.to_string(),
            width: target_w,
            height: target_h,
            orig_width: orig_w,
            orig_height: orig_h,
            bgra,
        })
    }
}
