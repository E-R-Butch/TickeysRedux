//! Drawing shared by the native Windows controls. Sizes are in DIPs.
//! Binding a DC also works for printing a window and for software rendering.
use std::cell::RefCell;
use windows::{
    Win32::{
        Foundation::{BOOL, RECT},
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi::HDC,
        },
    },
    core::{PCWSTR, Result, w},
};
use windows_sys::Win32::{Foundation::RECT as WinRect, Graphics::Gdi::HDC as WinDC};

pub(super) use windows::Win32::Graphics::DirectWrite::{
    DWRITE_TEXT_ALIGNMENT_CENTER as CENTER, DWRITE_TEXT_ALIGNMENT_LEADING as LEFT,
    DWRITE_TEXT_ALIGNMENT_TRAILING as RIGHT,
};

#[derive(Clone, Copy)]
pub(super) struct Rect(pub f32, pub f32, pub f32, pub f32);

impl Rect {
    pub fn inset(self, amount: f32) -> Self {
        Self(
            self.0 + amount,
            self.1 + amount,
            self.2 - amount * 2.,
            self.3 - amount * 2.,
        )
    }
    fn raw(self) -> D2D_RECT_F {
        D2D_RECT_F {
            left: self.0,
            top: self.1,
            right: self.0 + self.2,
            bottom: self.1 + self.3,
        }
    }
    fn rounded(self, radius: f32) -> D2D1_ROUNDED_RECT {
        D2D1_ROUNDED_RECT {
            rect: self.raw(),
            radiusX: radius,
            radiusY: radius,
        }
    }
}

struct Fonts {
    legend: IDWriteTextFormat,
    title: IDWriteTextFormat,
    strong: IDWriteTextFormat,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    symbol: IDWriteTextFormat,
    tiny: IDWriteTextFormat,
}

impl Fonts {
    fn new(zh: bool) -> Result<Self> {
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut families = None;
            factory.GetSystemFontCollection(&mut families, false)?;
            let installed = |name: PCWSTR| {
                let mut exists = BOOL::default();
                families.as_ref().is_some_and(|collection| {
                    collection.FindFamilyName(name, &mut 0, &mut exists).is_ok() && exists.as_bool()
                })
            };
            let face = if zh {
                w!("Microsoft YaHei UI")
            } else if installed(w!("Segoe UI Variable Text")) {
                w!("Segoe UI Variable Text")
            } else {
                w!("Segoe UI")
            };
            let symbols = if installed(w!("Segoe Fluent Icons")) {
                w!("Segoe Fluent Icons")
            } else {
                w!("Segoe MDL2 Assets")
            };
            let locale = if zh { w!("zh-CN") } else { w!("en-US") };
            let format = |name: PCWSTR,
                          size: f32,
                          weight: DWRITE_FONT_WEIGHT|
             -> Result<IDWriteTextFormat> {
                let f = factory.CreateTextFormat(
                    name,
                    None,
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    locale,
                )?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                Ok(f)
            };
            Ok(Self {
                title: format(face, 22., DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                legend: format(w!("Segoe UI"), 9.5, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                strong: format(face, 14., DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                body: format(face, 14., DWRITE_FONT_WEIGHT_REGULAR)?,
                small: format(face, 12., DWRITE_FONT_WEIGHT_REGULAR)?,
                symbol: format(symbols, 18., DWRITE_FONT_WEIGHT_REGULAR)?,
                tiny: format(symbols, 14., DWRITE_FONT_WEIGHT_REGULAR)?,
            })
        }
    }
}

fn rgba(rgb: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 255) as f32 / 255.,
        g: ((rgb >> 8) & 255) as f32 / 255.,
        b: (rgb & 255) as f32 / 255.,
        a,
    }
}

pub(super) enum Font {
    Legend,
    Title,
    Strong,
    Body,
    Small,
    Symbol,
    Tiny,
}

struct Surface {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
}

impl Surface {
    fn new(factory: &ID2D1Factory) -> Result<Self> {
        unsafe {
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                ..Default::default()
            })?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&rgba(0, 1.), None)?;
            Ok(Self { target, brush })
        }
    }
}

pub(super) struct Renderer {
    factory: ID2D1Factory,
    fonts: Fonts,
    surface: RefCell<Option<Surface>>,
}

impl Renderer {
    pub fn new(zh: bool) -> Result<Self> {
        let factory = unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)? };
        let surface = RefCell::new(Some(Surface::new(&factory)?));
        Ok(Self {
            factory,
            fonts: Fonts::new(zh)?,
            surface,
        })
    }

    pub fn draw(
        &self,
        dc: WinDC,
        bounds: WinRect,
        dpi: u32,
        paint: impl Fn(&Canvas<'_>),
    ) -> Result<()> {
        if dc.is_null() || bounds.right <= bounds.left || bounds.bottom <= bounds.top {
            return Ok(());
        }
        let rect = RECT {
            left: bounds.left,
            top: bounds.top,
            right: bounds.right,
            bottom: bounds.bottom,
        };
        // Take the target out of the cache while drawing. Reentrant window
        // messages are then free to bind their own DC without borrowing it.
        let saved = self.surface.borrow_mut().take();
        let mut surface = match saved {
            Some(s) => s,
            None => Surface::new(&self.factory)?,
        };
        for attempt in 0..2 {
            let target = &surface.target;
            let result = unsafe {
                target.SetDpi(dpi as f32, dpi as f32);
                target.BindDC(HDC(dc as isize), &rect).and_then(|()| {
                    target.BeginDraw();
                    paint(&Canvas {
                        target,
                        brush: &surface.brush,
                        fonts: &self.fonts,
                    });
                    target.EndDraw(None, None)
                })
            };
            match result {
                Ok(()) => {
                    self.surface.replace(Some(surface));
                    return Ok(());
                }
                Err(_) if attempt == 0 => surface = Surface::new(&self.factory)?,
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }
}

pub(super) struct Canvas<'a> {
    target: &'a ID2D1DCRenderTarget,
    brush: &'a ID2D1SolidColorBrush,
    fonts: &'a Fonts,
}

impl Canvas<'_> {
    fn ink(&self, color: u32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.brush.SetColor(&rgba(color, 1.));
        }
        self.brush
    }
    pub fn clear(&self, color: u32, opacity: f32) {
        unsafe {
            self.target.Clear(Some(&rgba(color, opacity)));
        }
    }
    pub fn fill(&self, r: Rect, radius: f32, color: u32) {
        unsafe {
            self.target
                .FillRoundedRectangle(&r.rounded(radius), self.ink(color));
        }
    }
    pub fn outline(&self, r: Rect, radius: f32, color: u32, width: f32) {
        unsafe {
            self.target.DrawRoundedRectangle(
                &r.inset(width / 2.).rounded((radius - width / 2.).max(0.)),
                self.ink(color),
                width,
                None,
            );
        }
    }
    pub fn dot(&self, x: f32, y: f32, size: f32, color: u32) {
        self.fill(
            Rect(x - size / 2., y - size / 2., size, size),
            size / 2.,
            color,
        );
    }
    pub fn shade(&self, r: Rect, radius: f32, from: u32, to: u32) {
        let stops = [
            D2D1_GRADIENT_STOP {
                position: 0.,
                color: rgba(from, 1.),
            },
            D2D1_GRADIENT_STOP {
                position: 1.,
                color: rgba(to, 1.),
            },
        ];
        let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
            startPoint: D2D_POINT_2F {
                x: r.0 + r.2 / 4.,
                y: r.1,
            },
            endPoint: D2D_POINT_2F {
                x: r.0 + r.2 * 0.75,
                y: r.1 + r.3,
            },
        };
        unsafe {
            let brush = self
                .target
                .CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
                .and_then(|g| self.target.CreateLinearGradientBrush(&props, None, &g));
            if let Ok(brush) = brush {
                self.target.FillRoundedRectangle(&r.rounded(radius), &brush);
            } else {
                self.fill(r, radius, from);
            }
        }
    }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), color: u32, width: f32) {
        unsafe {
            self.target.DrawLine(
                D2D_POINT_2F { x: a.0, y: a.1 },
                D2D_POINT_2F { x: b.0, y: b.1 },
                self.ink(color),
                width,
                None,
            );
        }
        self.dot(a.0, a.1, width, color);
        self.dot(b.0, b.1, width, color);
    }
    pub fn text(&self, r: Rect, text: &str, font: Font, align: DWRITE_TEXT_ALIGNMENT, color: u32) {
        let format = match font {
            Font::Legend => &self.fonts.legend,
            Font::Title => &self.fonts.title,
            Font::Strong => &self.fonts.strong,
            Font::Body => &self.fonts.body,
            Font::Small => &self.fonts.small,
            Font::Symbol => &self.fonts.symbol,
            Font::Tiny => &self.fonts.tiny,
        };
        unsafe {
            let _ = format.SetTextAlignment(align);
            self.target.DrawText(
                &text.encode_utf16().collect::<Vec<_>>(),
                format,
                &r.raw(),
                self.ink(color),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}
