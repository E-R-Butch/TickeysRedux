//! Per-monitor DPI-aware Win32 settings. The controls keep native focus,
// keyboard traversal and accessible names. All layout units are 96-DPI pixels.
use super::*;
use windows_sys::Win32::{Graphics::Gdi::*, UI::HiDpi::*};

pub(super) const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
const WIDTH: i32 = 536;
const HEIGHT: i32 = 418;
const WHITE: u32 = 0xffffff;
const BACK: u32 = 0xf4f7fa;
const INK: u32 = 0x192b3e;
const MUTED: u32 = 0x526578;
const LINE: u32 = 0xd9e2ea;
const TEAL: u32 = 0x006d72;
const DOWN: u32 = 0x005357;

const fn color(rgb: u32) -> COLORREF {
    (rgb >> 16) | (rgb & 0xff00) | ((rgb & 255) << 16)
}

fn px(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

pub(super) fn icon(size: i32, hwnd: HWND) -> HICON {
    unsafe {
        let side = px(size, GetDpiForWindow(hwnd));
        LoadImageW(
            GetModuleHandleW(null()),
            101usize as _,
            IMAGE_ICON,
            side,
            side,
            LR_SHARED,
        )
    }
}

fn font(dpi: u32, size: i32, weight: u32, zh: bool) -> HFONT {
    let name = if zh {
        w!("Microsoft YaHei UI")
    } else {
        w!("Segoe UI")
    };
    unsafe {
        CreateFontW(
            -px(size, dpi),
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as _,
            0,
            0,
            CLEARTYPE_QUALITY as _,
            0,
            name,
        )
    }
}

#[derive(Clone, Copy)]
struct Fonts {
    title: HFONT,
    section: HFONT,
    body: HFONT,
    small: HFONT,
}

impl Fonts {
    const EMPTY: Self = Self {
        title: null_mut(),
        section: null_mut(),
        body: null_mut(),
        small: null_mut(),
    };

    fn release(self) {
        for h in [self.title, self.section, self.body, self.small] {
            if !h.is_null() {
                unsafe {
                    DeleteObject(h);
                }
            }
        }
    }
}

pub(super) struct View {
    hwnd: HWND,
    dpi: Cell<u32>,
    fonts: Cell<Fonts>,
    status: Cell<(&'static str, bool)>,
    paper: HBRUSH,
    backdrop: HBRUSH,
}

impl Drop for View {
    fn drop(&mut self) {
        self.fonts.get().release();
        unsafe {
            DeleteObject(self.paper);
            DeleteObject(self.backdrop);
        }
    }
}

impl View {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            dpi: Cell::new(96),
            fonts: Cell::new(Fonts::EMPTY),
            status: Cell::new(("", false)),
            paper: unsafe { CreateSolidBrush(color(WHITE)) },
            backdrop: unsafe { CreateSolidBrush(color(BACK)) },
        }
    }

    fn control(&self, id: u32) -> HWND {
        unsafe { GetDlgItem(self.hwnd, id as _) }
    }

    fn add(&self, id: u32, label: &str, style: u32) -> Result<HWND, String> {
        let class = if matches!(id, VOLUME | PITCH) {
            TRACKBAR_CLASSW
        } else {
            w!("Button")
        };
        let h = unsafe {
            CreateWindowExW(
                0,
                class,
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                0,
                0,
                1,
                1,
                self.hwnd,
                id as usize as _,
                GetModuleHandleW(null()),
                null(),
            )
        };
        if h.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(h)
    }

    pub fn create(&self, app: &App) -> Result<(), String> {
        let l = app.lang;
        let button = BS_OWNERDRAW as u32;
        self.add(PAUSE, app.pause_label(), button)?;
        self.add(PREVIEW, l.t("试听", "Test sound"), button)?;
        for (i, scheme) in app.schemes.iter().enumerate() {
            self.add(PACK + i as u32, &l.pack(scheme), button)?;
        }
        for (id, name, min, max, step) in [
            (VOLUME, l.t("音量", "Volume"), 0, 10000, 100),
            (PITCH, l.t("音调", "Pitch"), 25, 200, 1),
        ] {
            let bar = self.add(id, name, TBS_NOTICKS | TBS_TRANSPARENTBKGND)?;
            unsafe {
                SendMessageW(bar, TBM_SETRANGEMIN, 0, min);
                SendMessageW(bar, TBM_SETRANGEMAX, 0, max);
                SendMessageW(bar, TBM_SETLINESIZE, 0, step);
                SendMessageW(bar, TBM_SETPAGESIZE, 0, step * 10);
            }
        }
        self.add(
            STARTUP,
            l.t("登录时自动启动", "Start at login"),
            BS_AUTOCHECKBOX as _,
        )?;
        self.add(ABOUT, l.t("关于", "About"), button)?;
        self.add(QUIT, l.t("退出", "Quit"), button)?;
        self.add(HIDE, l.t("收起到托盘", "Hide to tray"), button)?;
        self.layout(app, unsafe { GetDpiForWindow(self.hwnd) }, None);
        Ok(())
    }

    fn rect(&self, x: i32, y: i32, width: i32, height: i32) -> RECT {
        let dpi = self.dpi.get();
        RECT {
            left: px(x, dpi),
            top: px(y, dpi),
            right: px(x + width, dpi),
            bottom: px(y + height, dpi),
        }
    }

    fn place(&self, id: u32, x: i32, y: i32, width: i32, height: i32) {
        let r = self.rect(x, y, width, height);
        let h = self.control(id);
        unsafe {
            SendMessageW(h, WM_SETFONT, self.fonts.get().body as usize, 0);
            MoveWindow(h, r.left, r.top, r.right - r.left, r.bottom - r.top, 1);
        }
    }

    pub fn layout(&self, app: &App, dpi: u32, origin: Option<(i32, i32)>) {
        if dpi == 0 {
            return;
        }
        self.dpi.set(dpi);
        let fonts = self.fonts.replace(Fonts {
            title: font(dpi, 24, FW_SEMIBOLD, false),
            section: font(dpi, 15, FW_SEMIBOLD, app.lang.0),
            body: font(dpi, 14, FW_NORMAL, app.lang.0),
            small: font(dpi, 13, FW_NORMAL, app.lang.0),
        });
        let mut r = self.rect(0, 0, WIDTH, HEIGHT);
        unsafe {
            AdjustWindowRectExForDpi(&mut r, STYLE, 0, 0, dpi);
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            let (x, y) = origin.unwrap_or_else(|| {
                let monitor = MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST);
                let mut info = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as _,
                    ..Default::default()
                };
                GetMonitorInfoW(monitor, &mut info);
                let work = info.rcWork;
                (
                    work.left + (work.right - work.left - w).max(0) / 2,
                    work.top + (work.bottom - work.top - h).max(0) / 2,
                )
            });
            SetWindowPos(
                self.hwnd,
                null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        self.place(PAUSE, 404, 26, 108, 36);
        self.place(PREVIEW, 398, 103, 94, 30);
        for i in 0..app.schemes.len() as i32 {
            self.place(PACK + i as u32, 44 + i % 4 * 114, 145 + i / 4 * 45, 106, 37);
        }
        self.place(VOLUME, 112, 253, 308, 26);
        self.place(PITCH, 112, 297, 308, 26);
        self.place(STARTUP, 28, 364, 206, 34);
        self.place(ABOUT, 246, 363, 66, 36);
        self.place(QUIT, 314, 363, 66, 36);
        self.place(HIDE, 390, 363, 122, 36);
        unsafe {
            InvalidateRect(self.hwnd, null(), 0);
        }
        fonts.release();
    }

    pub fn startup(&self) {
        unsafe {
            SendMessageW(
                self.control(STARTUP),
                BM_SETCHECK,
                preferences::at_login() as usize,
                0,
            );
        }
    }

    pub fn refresh_status(&self, app: &App) {
        let next = app.status();
        if self.status.replace(next) != next {
            unsafe {
                InvalidateRect(self.hwnd, &self.rect(86, 49, 310, 33), 0);
            }
        }
    }

    pub fn sync(&self, app: &App) {
        self.startup();
        self.levels(app);
        self.refresh_status(app);
        unsafe {
            SetWindowTextW(self.control(PAUSE), wide(app.pause_label()).as_ptr());
            InvalidateRect(self.control(PAUSE), null(), 0);
            for i in 0..app.schemes.len() {
                InvalidateRect(self.control(PACK + i as u32), null(), 0);
            }
        }
    }

    pub fn levels(&self, app: &App) {
        let model = app.model.borrow();
        let p = &model.prefs;
        for (id, value) in [(VOLUME, p.volume_percent), (PITCH, p.pitch)] {
            let bar = self.control(id);
            let pos = (value * 100.).round() as isize;
            unsafe {
                if SendMessageW(bar, WM_USER, 0, 0) != pos {
                    SendMessageW(bar, TBM_SETPOS, 1, pos);
                }
            }
        }
        unsafe {
            InvalidateRect(self.hwnd, &self.rect(420, 242, 79, 91), 0);
        }
    }

    pub fn slider(&self, app: &App, bar: HWND) {
        if bar != self.control(VOLUME) && bar != self.control(PITCH) {
            return;
        }
        // TBM_GETPOS is WM_USER + 0.
        let value = unsafe { SendMessageW(bar, WM_USER, 0, 0) } as f32 / 100.;
        if bar == self.control(VOLUME) {
            app.set_levels(Some(value), None);
        } else {
            app.set_levels(None, Some(value));
        }
    }

    pub fn background(&self, dc: HDC, child: HWND) -> isize {
        let footer = child == self.control(STARTUP);
        unsafe {
            SetTextColor(dc, color(INK));
            SetBkColor(dc, color(if footer { BACK } else { WHITE }));
        }
        if footer {
            self.backdrop as isize
        } else {
            self.paper as isize
        }
    }

    pub fn paint(&self, app: &App) {
        let mut ps = PAINTSTRUCT::default();
        let dc = unsafe { BeginPaint(self.hwnd, &mut ps) };
        let f = self.fonts.get();
        let l = app.lang;
        let (status, active) = self.status.get();
        let (volume, pitch) = {
            let m = app.model.borrow();
            (m.prefs.volume_percent, m.prefs.pitch)
        };
        unsafe {
            FillRect(dc, &ps.rcPaint, self.backdrop);
            let r = self.rect(24, 17, 56, 56);
            DrawIconEx(
                dc,
                r.left,
                r.top,
                icon(56, self.hwnd),
                r.right - r.left,
                r.bottom - r.top,
                0,
                null_mut(),
                DI_NORMAL,
            );
        }
        text(
            dc,
            self.rect(94, 13, 295, 36),
            "Tickeys Redux",
            f.title,
            INK,
            DT_LEFT,
        );
        let dot = if active { 0x16865b } else { 0xc2771b };
        rounded(dc, self.rect(96, 57, 8, 8), dot, dot, px(8, self.dpi.get()));
        text(
            dc,
            self.rect(112, 49, 288, 24),
            status,
            f.small,
            MUTED,
            DT_LEFT,
        );
        rounded(
            dc,
            self.rect(24, 88, 488, 258),
            WHITE,
            LINE,
            px(18, self.dpi.get()),
        );
        text(
            dc,
            self.rect(44, 101, 300, 34),
            l.t("音效方案", "Sound scheme"),
            f.section,
            INK,
            DT_LEFT,
        );
        text(
            dc,
            self.rect(44, 251, 66, 30),
            l.t("音量", "Volume"),
            f.body,
            INK,
            DT_LEFT,
        );
        text(
            dc,
            self.rect(44, 295, 66, 30),
            l.t("音调", "Pitch"),
            f.body,
            INK,
            DT_LEFT,
        );
        let volume = if volume.fract() == 0.0 {
            format!("{volume:.0}%")
        } else {
            format!("{volume:.2}%")
        };
        text(
            dc,
            self.rect(422, 251, 70, 30),
            &volume,
            f.body,
            TEAL,
            DT_RIGHT,
        );
        text(
            dc,
            self.rect(422, 295, 70, 30),
            &format!("{pitch:.2}×"),
            f.body,
            TEAL,
            DT_RIGHT,
        );
        unsafe {
            EndPaint(self.hwnd, &ps);
        }
    }

    pub fn draw_button(&self, app: &App, item: &DRAWITEMSTRUCT) {
        let id = item.CtlID;
        let dc = item.hDC;
        let r = item.rcItem;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let focused = item.itemState & (ODS_FOCUS | ODS_NOFOCUSRECT) == ODS_FOCUS;
        let is_pack = (PACK..PACK + app.schemes.len() as u32).contains(&id);
        let selected = is_pack && id == PACK + app.selected() as u32;
        let brush = if is_pack || id == PREVIEW {
            self.paper
        } else {
            self.backdrop
        };
        unsafe {
            FillRect(dc, &r, brush);
        }
        let (fill, edge, ink) = if selected || id == HIDE {
            let bg = if pressed { DOWN } else { TEAL };
            (bg, bg, WHITE)
        } else if pressed {
            (0xd2ebea, TEAL, TEAL)
        } else if id == PREVIEW {
            (0xe3f4f3, 0xe3f4f3, TEAL)
        } else if matches!(id, ABOUT | QUIT) {
            (BACK, BACK, MUTED)
        } else {
            (WHITE, LINE, INK)
        };
        rounded(dc, r, fill, edge, px(12, self.dpi.get()));
        let mut buf = [0u16; 128];
        let len = unsafe { GetWindowTextW(item.hwndItem, buf.as_mut_ptr(), buf.len() as _) };
        let name = String::from_utf16_lossy(&buf[..len as usize]);
        let f = self.fonts.get();
        let font = if is_pack && !app.lang.0 {
            f.small
        } else {
            f.body
        };
        text(dc, r, &name, font, ink, DT_CENTER);
        if focused {
            let inset = px(4, self.dpi.get());
            let outline = RECT {
                left: inset,
                top: inset,
                right: r.right - inset,
                bottom: r.bottom - inset,
            };
            unsafe {
                DrawFocusRect(dc, &outline);
            }
        }
    }
}

fn text(dc: HDC, mut r: RECT, s: &str, font: HFONT, ink: u32, align: u32) {
    unsafe {
        let saved = SaveDC(dc);
        SelectObject(dc, font);
        SetTextColor(dc, color(ink));
        SetBkMode(dc, TRANSPARENT as _);
        DrawTextW(
            dc,
            wide(s).as_ptr(),
            -1,
            &mut r,
            align | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
        RestoreDC(dc, saved);
    }
}

fn rounded(dc: HDC, r: RECT, fill: u32, line: u32, radius: i32) {
    unsafe {
        let saved = SaveDC(dc);
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SelectObject(dc, GetStockObject(DC_PEN));
        SetDCBrushColor(dc, color(fill));
        SetDCPenColor(dc, color(line));
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        RestoreDC(dc, saved);
    }
}
