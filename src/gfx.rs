//! The canvas: Direct2D without a graphics card on top of a plain bitmap.
//!
//! Software mode is a deliberate choice. The windows are small and change once in a couple of minutes,
//! while Direct3D would keep the whole graphics driver in memory.

use crate::lang::Lang;
use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::Rc;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{HSTRING, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

impl Color {
    pub const fn hex(rgb: u32, alpha: f32) -> Self {
        Self((rgb >> 16 & 0xFF) as f32 / 255.0, (rgb >> 8 & 0xFF) as f32 / 255.0, (rgb & 0xFF) as f32 / 255.0, alpha)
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

    /// The system icon set of Windows 11.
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

/// A rounded rectangle, a capsule or an oval, turned around its middle.
#[derive(Clone, Copy)]
pub struct Piece {
    center: (f32, f32),
    size: (f32, f32),
    radius: (f32, f32),
    /// Degrees clockwise.
    turn: f32,
    cut: bool,
}

impl Piece {
    pub const fn oval(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { center: (x, y), size: (w, h), radius: (w, h), turn: 0.0, cut: false }
    }

    pub const fn block(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Self {
        Self { center: (x, y), size: (w, h), radius: (radius, radius), turn: 0.0, cut: false }
    }

    pub const fn turn(self, turn: f32) -> Self {
        Self { turn, ..self }
    }

    pub const fn cut(self) -> Self {
        Self { cut: true, ..self }
    }
}

#[derive(Clone)]
pub struct Shape(ID2D1PathGeometry);

impl Shape {
    /// Top left corner, width and height.
    pub fn bounds(&self) -> (f32, f32, f32, f32) {
        let r = unsafe { self.0.GetBounds(None) }.unwrap_or_default();
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}

#[derive(Clone)]
pub struct Gfx {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    /// The same character is drawn differently in Chinese, Japanese and Korean, so fonts have to know the language.
    pub lang: Lang,
    shapes: Rc<RefCell<Vec<(*const Piece, Shape)>>>,
}

impl Gfx {
    pub fn new(lang: Lang) -> Result<Self> {
        unsafe {
            Ok(Self {
                lang,
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?,
                dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                shapes: Rc::default(),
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
                &HSTRING::from(self.lang.tag),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            self.dwrite.CreateTextLayout(&text, &format, 4096.0, 4096.0)
        }
    }

    /// A finished shape. Built once: an animation needs it on every frame.
    pub fn shape(&self, pieces: &'static [Piece]) -> Result<Shape> {
        let key = pieces.as_ptr();
        if let Some((_, shape)) = self.shapes.borrow().iter().find(|(k, _)| *k == key) {
            return Ok(shape.clone());
        }
        let shape = self.assemble(pieces)?;
        self.shapes.borrow_mut().push((key, shape.clone()));
        Ok(shape)
    }

    /// Puts the pieces together in order: adds each one or cuts it out of what is already there.
    fn assemble(&self, pieces: &[Piece]) -> Result<Shape> {
        unsafe {
            let mut whole = self.d2d.CreatePathGeometry()?;
            let sink = whole.Open()?;
            sink.Close()?;
            for p in pieces {
                let (w, h) = (p.size.0 / 2.0, p.size.1 / 2.0);
                let (rx, ry) = (p.radius.0.min(w), p.radius.1.min(h));
                let rect = D2D_RECT_F { left: -w, top: -h, right: w, bottom: h };
                let flat =
                    self.d2d.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect, radiusX: rx, radiusY: ry })?;
                let (sin, cos) = p.turn.to_radians().sin_cos();
                let place = Matrix3x2 { m11: cos, m12: sin, m21: -sin, m22: cos, m31: p.center.0, m32: p.center.1 };
                let mode = if p.cut { D2D1_COMBINE_MODE_EXCLUDE } else { D2D1_COMBINE_MODE_UNION };
                let next = self.d2d.CreatePathGeometry()?;
                let sink = next.Open()?;
                whole.CombineWithGeometry(&flat, mode, Some(&place), 0.005, &sink)?;
                sink.Close()?;
                whole = next;
            }
            Ok(Shape(whole))
        }
    }

    pub fn has_font(&self, font: Font) -> bool {
        unsafe {
            let mut fonts = None;
            let (mut index, mut found) = (0, false.into());
            let _ = self.dwrite.GetSystemFontCollection(&mut fonts, false);
            fonts.is_some_and(|f| f.FindFamilyName(font.family, &mut index, &mut found).is_ok()) && found.as_bool()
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
    /// Common opacity and shift for transitions between pages.
    pub opacity: f32,
    pub shift: f32,
}

impl Canvas {
    /// Size in pixels, `scale` is 1.0 at 96 dpi.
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
            // ClearType leaves a colored fringe on a transparent background, and the taskbar uses grayscale too.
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

    pub fn lang(&self) -> Lang {
        self.gfx.lang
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

    /// Aligns a coordinate to pixels to keep edges sharp.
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

    /// Draws a shape with its top left corner at `x`, `y` and a unit equal to `k`.
    /// `mirror` flips it within the width `mirror`.
    pub fn shape(&self, shape: &Shape, (x, y): (f32, f32), k: f32, mirror: Option<f32>, color: Color) {
        let x = x + self.shift;
        let place = match mirror {
            None => Matrix3x2 { m11: k, m12: 0.0, m21: 0.0, m22: k, m31: x, m32: y },
            Some(w) => Matrix3x2 { m11: -k, m12: 0.0, m21: 0.0, m22: k, m31: x + w * k, m32: y },
        };
        unsafe {
            self.target.SetTransform(&place);
            self.target.FillGeometry(&shape.0, self.brush(color), None);
            self.target.SetTransform(&Matrix3x2::identity());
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

    /// `y` is the vertical middle of the line. Returns the width of the text.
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

    /// Shows the canvas in a layered window together with its transparency.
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
                window,
                None,
                None,
                Some(&size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    pub fn blit(&self, to: HDC) {
        let _ = unsafe { BitBlt(to, 0, 0, self.width, self.height, Some(self.dc), 0, 0, SRCCOPY) };
    }

    /// BGRA pixels with premultiplied alpha, rows from the top down.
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
