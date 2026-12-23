//! Холст: Direct2D без видеокарты поверх обычного битмапа.
//!
//! Программный режим выбран специально. Окна маленькие и меняются раз в пару минут,
//! а инициализация Direct3D держала бы в памяти драйвер NVIDIA.

use std::ffi::c_void;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{Interface, PCWSTR, Result, w};
use windows_numerics::Vector2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

impl Color {
    pub const fn hex(rgb: u32, alpha: f32) -> Self {
        Self(
            (rgb >> 16 & 0xFF) as f32 / 255.0,
            (rgb >> 8 & 0xFF) as f32 / 255.0,
            (rgb & 0xFF) as f32 / 255.0,
            alpha,
        )
    }

    pub fn fade(self, by: f32) -> Self {
        Self(self.0, self.1, self.2, self.3 * by)
    }

    pub fn mix(self, to: Self, t: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Self(m(self.0, to.0), m(self.1, to.1), m(self.2, to.2), m(self.3, to.3))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn inflate(self, by: f32) -> Self {
        Self::new(self.x - by, self.y - by, self.w + 2.0 * by, self.h + 2.0 * by)
    }
}

#[derive(Clone, Copy)]
pub struct Font {
    family: PCWSTR,
    size: f32,
    weight: i32,
}

impl Font {
    pub const fn text(size: f32) -> Self {
        Self { family: w!("Segoe UI Variable Text"), size, weight: 400 }
    }

    pub const fn small(size: f32) -> Self {
        Self { family: w!("Segoe UI Variable Small"), size, weight: 400 }
    }

    pub const fn display(size: f32) -> Self {
        Self { family: w!("Segoe UI Variable Display"), size, weight: 600 }
    }

    /// Системный набор иконок Windows 11.
    pub const fn icon(size: f32) -> Self {
        Self { family: w!("Segoe Fluent Icons"), size, weight: 400 }
    }

    pub const fn bold(self) -> Self {
        Self { weight: 600, ..self }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone)]
pub struct Gfx {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
}

impl Gfx {
    pub fn new() -> Result<Self> {
        unsafe {
            Ok(Self {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
            })
        }
    }

    fn layout(&self, text: &str, font: Font) -> Result<IDWriteTextLayout> {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let format = self.dwrite.CreateTextFormat(
                font.family,
                None,
                DWRITE_FONT_WEIGHT(font.weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font.size,
                w!("ru-RU"),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            self.dwrite.CreateTextLayout(&text, &format, 4096.0, 4096.0)
        }
    }

    pub fn width(&self, text: &str, font: Font) -> f32 {
        self.layout(text, font).map_or(0.0, |l| size_of_layout(&l).0)
    }
}

fn size_of_layout(layout: &IDWriteTextLayout) -> (f32, f32) {
    let mut m = DWRITE_TEXT_METRICS::default();
    let _ = unsafe { layout.GetMetrics(&mut m) };
    (m.widthIncludingTrailingWhitespace, m.height)
}

pub struct Canvas {
    gfx: Gfx,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    pub width: i32,
    pub height: i32,
    pub scale: f32,
    /// Общая прозрачность и сдвиг для переходов между экранами.
    pub opacity: f32,
    pub shift: f32,
}

impl Canvas {
    /// Размер в пикселях, `scale` равен 1.0 при 96 dpi.
    pub fn new(gfx: &Gfx, width: i32, height: i32, scale: f32) -> Result<Self> {
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut::<c_void>();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            let target = gfx.d2d.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                ..Default::default()
            })?;
            target.SetDpi(96.0 * scale, 96.0 * scale);
            // ClearType на прозрачном фоне даёт цветную кайму, панель задач тоже рисует серым.
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let black = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
            let brush = target.CreateSolidColorBrush(&black, None)?;
            Ok(Self {
                gfx: gfx.clone(),
                dc,
                bitmap,
                previous,
                bits: bits as *mut u8,
                target,
                brush,
                width,
                height,
                scale,
                opacity: 1.0,
                shift: 0.0,
            })
        }
    }

    pub fn paint(&mut self, background: Color, draw: impl FnOnce(&mut Self)) {
        let area = RECT { left: 0, top: 0, right: self.width, bottom: self.height };
        unsafe {
            if self.target.BindDC(self.dc, &area).is_err() {
                return;
            }
            self.target.BeginDraw();
            self.target.Clear(Some(&d2d_color(background)));
            (self.opacity, self.shift) = (1.0, 0.0);
            draw(self);
            let _ = self.target.EndDraw(None, None);
            let _ = GdiFlush();
        }
    }

    /// Выравнивает координату по пикселям, чтобы края были резкими.
    pub fn snap(&self, v: f32) -> f32 {
        (v * self.scale).round() / self.scale
    }

    fn brush(&self, color: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&d2d_color(color.fade(self.opacity))) };
        &self.brush
    }

    fn rect(&self, r: Rect) -> D2D_RECT_F {
        let x = r.x + self.shift;
        D2D_RECT_F { left: x, top: r.y, right: x + r.w, bottom: r.y + r.h }
    }

    pub fn fill(&self, r: Rect, radius: f32, color: Color) {
        let shape = D2D1_ROUNDED_RECT { rect: self.rect(r), radiusX: radius, radiusY: radius };
        unsafe { self.target.FillRoundedRectangle(&shape, self.brush(color)) };
    }

    /// Слитная фигура из овалов и капсул: полупрозрачный цвет на пересечениях не удваивается.
    pub fn fill_union(&self, parts: &[Rect], color: Color) {
        let build = || unsafe {
            let mut shapes = Vec::with_capacity(parts.len());
            for part in parts {
                let radius = part.w / 2.0;
                let shape = D2D1_ROUNDED_RECT { rect: self.rect(*part), radiusX: radius, radiusY: radius };
                shapes.push(Some(self.gfx.d2d.CreateRoundedRectangleGeometry(&shape)?.cast::<ID2D1Geometry>()?));
            }
            self.gfx.d2d.CreateGeometryGroup(D2D1_FILL_MODE_WINDING, &shapes)
        };
        if let Ok(group) = build() {
            unsafe { self.target.FillGeometry(&group, self.brush(color), None) };
        }
    }

    pub fn stroke(&self, r: Rect, radius: f32, thickness: f32, color: Color) {
        let inner = r.inflate(-thickness / 2.0);
        let radius = radius - thickness / 2.0;
        let shape = D2D1_ROUNDED_RECT { rect: self.rect(inner), radiusX: radius, radiusY: radius };
        unsafe { self.target.DrawRoundedRectangle(&shape, self.brush(color), thickness, None) };
    }

    pub fn clipped(&mut self, clip: Rect, draw: impl FnOnce(&mut Self)) {
        unsafe { self.target.PushAxisAlignedClip(&self.rect(clip), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        draw(self);
        unsafe { self.target.PopAxisAlignedClip() };
    }

    pub fn gfx(&self) -> &Gfx {
        &self.gfx
    }

    pub fn measure(&self, text: &str, font: Font) -> f32 {
        self.gfx.width(text, font)
    }

    /// `y` задаёт середину строки по вертикали. Возвращает ширину текста.
    pub fn text(&self, text: &str, font: Font, x: f32, y: f32, align: Align, color: Color) -> f32 {
        let Ok(layout) = self.gfx.layout(text, font) else { return 0.0 };
        let (w, h) = size_of_layout(&layout);
        let left = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let origin = Vector2 { x: self.snap(left) + self.shift, y: self.snap(y - h / 2.0) };
        unsafe {
            self.target.DrawTextLayout(origin, &layout, self.brush(color), D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        w
    }

    /// Показывает холст в слоистом окне вместе с прозрачностью.
    pub fn present_layered(&self, window: HWND) -> Result<()> {
        let size = SIZE { cx: self.width, cy: self.height };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            UpdateLayeredWindow(
                window, None, None, Some(&size), Some(self.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA,
            )
        }
    }

    pub fn blit(&self, to: HDC) {
        let _ = unsafe { BitBlt(to, 0, 0, self.width, self.height, Some(self.dc), 0, 0, SRCCOPY) };
    }

    /// Пиксели BGRA с умноженной прозрачностью, строки сверху вниз.
    pub fn pixels(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize) }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn d2d_color(c: Color) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 }
}
