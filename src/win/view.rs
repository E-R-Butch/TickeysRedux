//! Win32 hosts the controls and owns keyboard navigation, accessibility and
//! pointer capture. Direct2D renders their Fluent appearance in logical pixels.
mod about;

use super::{
    art,
    draw::{CENTER, Canvas, Font, LEFT, RIGHT, Rect, Renderer},
    theme::Theme,
    *,
};
use std::time::Instant;
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::{
        HiDpi::*,
        Input::KeyboardAndMouse::*,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
    },
};

pub(super) const STYLE: u32 = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
const WIDTH: i32 = 608;
const TITLE: u32 = 501;
const STATUS: u32 = 502;
const SCHEMES: u32 = 503;
const VOLUME_LABEL: u32 = 504;
const PITCH_LABEL: u32 = 505;
const VOLUME_VALUE: u32 = 506;
const PITCH_VALUE: u32 = 507;
const TBM_GETPOS: u32 = WM_USER;
const TRANSITION: f32 = 0.14;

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

#[derive(Clone, Copy)]
struct Layout {
    grid_top: i32,
    tile_height: i32,
    levels_top: i32,
    row: i32,
    login_top: i32,
    footer: i32,
    height: i32,
}

impl Layout {
    fn new(packs: usize, compact: bool) -> Self {
        let (grid_top, tile_height, row, space) = if compact {
            (110, 65, 44, 12)
        } else {
            (132, 82, 56, 20)
        };
        let levels_top = grid_top + packs.div_ceil(4) as i32 * (tile_height + 8) - 8 + space;
        let login_top = levels_top + row * 2 + 6;
        let footer = login_top + row + space;
        Self {
            grid_top,
            tile_height,
            levels_top,
            row,
            login_top,
            footer,
            height: footer + if compact { 56 } else { 70 },
        }
    }
    fn tile(&self, i: i32) -> (i32, i32, i32, i32) {
        (
            24 + (i % 4) * 142,
            self.grid_top + (i / 4) * (self.tile_height + 8),
            134,
            self.tile_height,
        )
    }

    fn adjacent_row(index: usize, count: usize, down: bool) -> usize {
        let rows = (count - index % 4).div_ceil(4);
        let step = if down { 1 } else { rows - 1 };
        ((index / 4 + step) % rows) * 4 + index % 4
    }
}

#[derive(Clone, Copy)]
struct Motion {
    id: u32,
    start: Instant,
    from: f32,
}

impl Motion {
    fn progress(self) -> f32 {
        (self.start.elapsed().as_secs_f32() / TRANSITION).min(1.)
    }
    fn position(self, to: f32) -> f32 {
        to + (self.from - to) * (1. - self.progress()).powi(3)
    }
}

pub(super) struct View {
    hwnd: HWND,
    dpi: Cell<u32>,
    layout: Cell<Layout>,
    theme: Cell<Theme>,
    renderer: Renderer,
    status: Cell<(&'static str, bool)>,
    hover: Cell<u32>,
    initialized: Cell<bool>,
    motion: Cell<Option<Motion>>,
    pub(super) about: Cell<bool>,
}

impl View {
    pub fn new(hwnd: HWND, lang: Language) -> Result<Self, String> {
        Ok(Self {
            hwnd,
            dpi: Cell::new(96),
            layout: Cell::new(Layout::new(8, false)),
            theme: Cell::new(Theme::read(hwnd)),
            renderer: Renderer::new(lang.0).map_err(|e| e.to_string())?,
            status: Cell::new(("", false)),
            hover: Cell::new(0),
            initialized: Cell::new(false),
            motion: Cell::new(None),
            about: Cell::new(false),
        })
    }

    fn control(&self, id: u32) -> HWND {
        unsafe { GetDlgItem(self.hwnd, id as _) }
    }

    // IsDialogMessage treats a group of radio buttons as one linear list.
    // Preserve its left/right behaviour but move vertically within a column.
    pub fn navigate(&self, app: &App, msg: &MSG) -> bool {
        let key = msg.wParam as u16;
        if msg.message != WM_KEYDOWN || !matches!(key, VK_UP | VK_DOWN) {
            return false;
        }
        let count = app.schemes.len();
        let id = unsafe { GetDlgCtrlID(msg.hwnd) } as u32;
        if !(PACK..PACK + count as u32).contains(&id) || self.control(id) != msg.hwnd {
            return false;
        }
        let next = Layout::adjacent_row((id - PACK) as usize, count, key == VK_DOWN);
        let button = self.control(PACK + next as u32);
        unsafe {
            SendMessageW(
                self.hwnd,
                WM_CHANGEUISTATE,
                (UIS_CLEAR | (UISF_HIDEFOCUS << 16)) as _,
                0,
            );
            SetFocus(button);
            if SendMessageW(button, BM_GETCHECK, 0, 0) != BST_CHECKED as isize {
                SendMessageW(button, BM_CLICK, 0, 0);
            }
        }
        true
    }

    fn invalidate(&self, id: u32) {
        let h = self.control(id);
        if !h.is_null() {
            unsafe {
                InvalidateRect(h, null(), 0);
            }
        }
    }

    fn repaint(&self) {
        unsafe {
            RedrawWindow(
                self.hwnd,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_ALLCHILDREN,
            );
        }
    }

    pub fn refresh_theme(&self) {
        let next = Theme::read(self.hwnd);
        if self.theme.replace(next) != next {
            self.finish_motion();
            self.repaint();
        }
    }

    fn add(&self, id: u32, name: &str, style: u32) -> Result<HWND, String> {
        let class = match id {
            VOLUME | PITCH => TRACKBAR_CLASSW,
            TITLE..=PITCH_VALUE | about::NAME..=about::NOTICES => w!("Static"),
            _ => w!("Button"),
        };
        let h = unsafe {
            CreateWindowExW(
                0,
                class,
                wide(name).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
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
        if h.is_null() || unsafe { SetWindowSubclass(h, Some(child_proc), id as usize, 0) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(h)
    }

    pub fn create(&self, app: &App) -> Result<(), String> {
        let l = app.lang;
        let button = WS_TABSTOP | WS_GROUP | BS_PUSHBUTTON as u32;
        let toggle = WS_TABSTOP | WS_GROUP | BS_CHECKBOX as u32;
        self.add(TITLE, l.t("键盘音效", "Typing sounds"), 0)?;
        self.add(STATUS, "", 0)?;
        self.add(PAUSE, l.t("启用键盘音效", "Enable typing sounds"), toggle)?;
        self.add(SCHEMES, l.t("音效方案", "Sound scheme"), 0)?;
        self.add(PREVIEW, l.t("试听", "Preview"), button)?;
        for (i, scheme) in app.schemes.iter().enumerate() {
            let radio = BS_AUTORADIOBUTTON as u32 | if i == 0 { WS_GROUP | WS_TABSTOP } else { 0 };
            self.add(PACK + i as u32, &l.pack(scheme), radio)?;
        }
        // A real static label immediately precedes each trackbar so the
        // standard Windows accessibility provider can resolve its name.
        for (id, label, value, name, min, max, step) in [
            (
                VOLUME,
                VOLUME_LABEL,
                VOLUME_VALUE,
                l.t("音量", "Volume"),
                0,
                10000,
                100,
            ),
            (
                PITCH,
                PITCH_LABEL,
                PITCH_VALUE,
                l.t("音调", "Pitch"),
                25,
                200,
                1,
            ),
        ] {
            self.add(label, name, WS_GROUP)?;
            let bar = self.add(id, name, WS_TABSTOP | TBS_NOTICKS)?;
            self.add(value, "", 0)?;
            unsafe {
                SendMessageW(bar, TBM_SETRANGEMIN, 0, min);
                SendMessageW(bar, TBM_SETRANGEMAX, 0, max);
                SendMessageW(bar, TBM_SETLINESIZE, 0, step);
                SendMessageW(bar, TBM_SETPAGESIZE, 0, step * 10);
            }
        }
        self.add(STARTUP, l.t("登录时自动启动", "Start at login"), toggle)?;
        self.add(ABOUT, l.t("关于", "About"), button)?;
        self.create_about(l, button)?;
        self.add(QUIT, l.t("退出", "Quit"), button)?;
        self.add(HIDE, l.t("收起到托盘", "Hide to tray"), button)?;
        unsafe {
            SendMessageW(
                self.hwnd,
                WM_CHANGEUISTATE,
                (UIS_SET | (UISF_HIDEFOCUS << 16)) as _,
                0,
            );
        }
        self.layout(app, unsafe { GetDpiForWindow(self.hwnd) }, None);
        Ok(())
    }

    fn place(&self, id: u32, rect: (i32, i32, i32, i32)) {
        let dpi = self.dpi.get();
        let (x, y, w, h) = rect;
        let (left, top) = (px(x, dpi), px(y, dpi));
        unsafe {
            MoveWindow(
                self.control(id),
                left,
                top,
                px(x + w, dpi) - left,
                px(y + h, dpi) - top,
                0,
            );
        }
    }

    pub fn layout(&self, app: &App, dpi: u32, origin: Option<(i32, i32)>) {
        if dpi == 0 {
            return;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut frame = RECT::default();
        unsafe {
            let mon = match origin {
                Some((x, y)) => MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
                None => MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST),
            };
            GetMonitorInfoW(mon, &mut info);
            AdjustWindowRectExForDpi(&mut frame, STYLE, 0, 0, dpi);
        }
        let work = info.rcWork;
        let extra_w = frame.right - frame.left;
        let extra_h = frame.bottom - frame.top;
        let room_w = work.right - work.left - extra_w;
        let room_h = work.bottom - work.top - extra_h;
        let mut layout = Layout::new(app.schemes.len(), false);
        if px(layout.height, dpi) > room_h {
            layout = Layout::new(app.schemes.len(), true);
        }
        let scale = if room_w > 0 && room_h > 0 {
            dpi.min(
                (room_w * 96 / WIDTH)
                    .min(room_h * 96 / layout.height)
                    .max(48) as u32,
            )
        } else {
            dpi
        };
        self.layout.set(layout);
        self.dpi.set(scale);
        let (w, h) = (
            px(WIDTH, scale) + extra_w,
            px(layout.height, scale) + extra_h,
        );
        let (x, y) = origin.unwrap_or((
            work.left + (work.right - work.left - w) / 2,
            work.top + (work.bottom - work.top - h) / 2,
        ));
        unsafe {
            SetWindowPos(
                self.hwnd,
                null_mut(),
                x.clamp(work.left, (work.right - w).max(work.left)),
                y.clamp(work.top, (work.bottom - h).max(work.top)),
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        let compact = layout.grid_top < 120;
        let top = if compact { 4 } else { 12 };
        self.place(TITLE, (24, top, 380, 38));
        self.place(STATUS, (24, top + 40, 398, 21));
        self.place(PAUSE, (478, top + 10, 106, 40));
        self.place(SCHEMES, (24, layout.grid_top - 44, 400, 32));
        self.place(PREVIEW, (482, layout.grid_top - 44, 102, 32));
        for i in 0..app.schemes.len() {
            self.place(PACK + i as u32, layout.tile(i as i32));
        }
        for (bar, label, value, offset) in [
            (VOLUME, VOLUME_LABEL, VOLUME_VALUE, 0),
            (PITCH, PITCH_LABEL, PITCH_VALUE, 1),
        ] {
            let y = layout.levels_top + layout.row * offset + (layout.row - 34) / 2;
            self.place(label, (40, y, 102, 34));
            self.place(bar, (148, y, 332, 34));
            self.place(value, (486, y, 82, 34));
        }
        self.place(STARTUP, (24, layout.login_top, 560, layout.row));
        let y = layout.footer + (layout.height - layout.footer - 34) / 2;
        self.place(ABOUT, (24, y, 94, 34));
        self.place_about(layout, y);
        self.place(QUIT, (346, y, 92, 34));
        self.place(HIDE, (448, y, 136, 34));
        self.repaint();
    }

    fn check(&self, id: u32, checked: bool) {
        let ctrl = self.control(id);
        let old = unsafe { SendMessageW(ctrl, BM_GETCHECK, 0, 0) } == BST_CHECKED as isize;
        if checked == old {
            return;
        }
        if matches!(id, STARTUP | PAUSE)
            && self.initialized.get()
            && self.theme.get().motion
            && unsafe { IsWindowVisible(self.hwnd) } != 0
        {
            let from = self.switch_position(id, old);
            self.finish_motion();
            self.motion.set(Some(Motion {
                id,
                start: Instant::now(),
                from,
            }));
            if unsafe { SetTimer(self.hwnd, MOTION, 16, None) } == 0 {
                self.motion.set(None);
            }
        }
        unsafe {
            SendMessageW(ctrl, BM_SETCHECK, usize::from(checked), 0);
        }
        self.invalidate(id);
    }

    fn finish_motion(&self) {
        if let Some(m) = self.motion.take() {
            unsafe {
                KillTimer(self.hwnd, MOTION);
            }
            self.invalidate(m.id);
        }
    }

    pub fn animate(&self) {
        if let Some(m) = self.motion.get() {
            if m.progress() >= 1. {
                self.finish_motion();
            } else {
                self.invalidate(m.id);
            }
        }
    }

    fn switch_position(&self, id: u32, enabled: bool) -> f32 {
        let end = if enabled { 1. } else { 0. };
        self.motion
            .get()
            .filter(|m| m.id == id)
            .map_or(end, |m| m.position(end))
    }

    pub fn startup(&self) {
        self.check(STARTUP, preferences::at_login());
    }

    fn label(&self, id: u32, text: &str) {
        unsafe {
            SetWindowTextW(self.control(id), wide(text).as_ptr());
        }
    }

    pub fn refresh_status(&self, app: &App) {
        let status = app.status();
        if self.status.replace(status) != status {
            self.label(STATUS, status.0);
        }
    }

    pub fn sync(&self, app: &App) {
        let enabled = !app.model.borrow().prefs.paused;
        self.check(PAUSE, enabled);
        let selected = app.selected();
        for i in 0..app.schemes.len() {
            self.check(PACK + i as u32, i == selected);
        }
        self.startup();
        self.levels(app);
        self.refresh_status(app);
        self.initialized.set(true);
        self.repaint();
    }

    pub fn levels(&self, app: &App) {
        let (volume, pitch) = {
            let model = app.model.borrow();
            (model.prefs.volume_percent, model.prefs.pitch)
        };
        for (id, value) in [(VOLUME, volume), (PITCH, pitch)] {
            let h = self.control(id);
            let pos = (value * 100.).round() as isize;
            unsafe {
                if SendMessageW(h, TBM_GETPOS, 0, 0) != pos {
                    // Redraw also recomputes the native thumb hit rectangle.
                    // With FALSE the value changes but the thumb stays at zero.
                    SendMessageW(h, TBM_SETPOS, 1, pos);
                }
            }
            self.invalidate(id);
        }
        let n = format!("{volume:.2}");
        self.label(
            VOLUME_VALUE,
            &format!("{}%", n.trim_end_matches('0').trim_end_matches('.')),
        );
        self.label(PITCH_VALUE, &format!("{pitch:.2}×"));
    }

    pub fn slider(&self, app: &App, bar: HWND) {
        if bar != self.control(VOLUME) && bar != self.control(PITCH) {
            return;
        }
        let value = unsafe { SendMessageW(bar, TBM_GETPOS, 0, 0) } as f32 / 100.;
        if bar == self.control(VOLUME) {
            app.set_levels(Some(value), None);
        } else {
            app.set_levels(None, Some(value));
        }
    }

    pub fn paint(&self, print: Option<HDC>) {
        let mut ps = PAINTSTRUCT::default();
        let dc = print.unwrap_or_else(|| unsafe { BeginPaint(self.hwnd, &mut ps) });
        let mut rect = RECT::default();
        unsafe {
            GetClientRect(self.hwnd, &mut rect);
        }
        let t = self.theme.get();
        let a = self.layout.get();
        let dpi = self.dpi.get();
        let _ = self.renderer.draw(dc, rect, dpi, |c| {
            backdrop(c, t);
            let rule = 96. / dpi as f32;
            c.fill(Rect(0., a.footer as f32, WIDTH as f32, rule), 0., t.border);
            if self.about.get() {
                return;
            }
            let group = Rect(24., a.levels_top as f32, 560., (2 * a.row) as f32);
            panel(c, group, t, t.card);
            c.fill(
                Rect(25., (a.levels_top + a.row) as f32, 558., rule),
                0.,
                t.border,
            );
        });
        if self.about.get() {
            self.draw_logo(dc, a);
        }
        if print.is_none() {
            unsafe {
                EndPaint(self.hwnd, &ps);
            }
        }
    }
}

fn mix(a: u32, b: u32, weight: u32) -> u32 {
    let channel = |shift: u32| {
        (((a >> shift) & 255) * (100 - weight) + ((b >> shift) & 255) * weight + 50) / 100
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

fn backdrop(c: &Canvas, t: Theme) {
    // A translucent neutral layer lets DWM composite the user's wallpaper
    // tint. Use a completely opaque surface for classic and contrast themes.
    c.clear(
        t.base,
        if t.mica {
            if t.dark { 0.54 } else { 0.78 }
        } else {
            1.
        },
    );
}

fn panel(c: &Canvas, r: Rect, t: Theme, bg: u32) {
    c.fill(r, 8., bg);
    c.outline(r, 8., t.border, 1.);
}

fn toggle(c: &Canvas, t: Theme, center: (f32, f32), position: f32, hot: bool, down: bool) {
    let (x, y) = center;
    let r = Rect(x - 20., y - 10., 40., 20.);
    let on = position >= 0.5;
    let foreground = if on { t.on_accent } else { t.secondary };
    if on {
        let weight = if t.contrast {
            0
        } else if down {
            20
        } else if hot {
            10
        } else {
            0
        };
        c.fill(r, 10., mix(t.accent, t.base, weight));
    } else {
        if hot {
            c.fill(r, 10., t.control_hot);
        }
        c.outline(r, 10., t.secondary, 1.);
    }
    let width = if down {
        17.
    } else if hot {
        14.
    } else {
        12.
    };
    let h = if down || hot { 14. } else { 12. };
    let inset = if down { 3. } else { 10. - width / 2. };
    c.fill(
        Rect(
            x - 20. + inset + (40. - width - 2. * inset) * position,
            y - h / 2.,
            width,
            h,
        ),
        h / 2.,
        foreground,
    );
}

fn slider(c: &Canvas, t: Theme, r: Rect, knob: f32, hot: bool, down: bool) {
    let y = r.3 / 2.;
    let x = knob.clamp(10., (r.2 - 10.).max(10.));
    let span = (r.2 - 20.).max(0.);
    c.fill(Rect(10., y - 2., span, 4.), 2., t.track);
    if x > 10. {
        c.fill(Rect(10., y - 2., x - 10., 4.), 2., t.accent);
    }
    if !t.contrast {
        c.dot(x, y + 1., 21., mix(t.card, 0, if t.dark { 22 } else { 10 }));
    }
    c.dot(x, y, 20., t.thumb);
    c.outline(
        Rect(x - 10., y - 10., 20., 20.),
        10.,
        if t.contrast { t.text } else { t.border },
        0.8,
    );
    c.dot(
        x,
        y,
        if down {
            8.
        } else if hot {
            14.
        } else {
            10.
        },
        t.accent,
    );
}

fn scheme(c: &Canvas, t: Theme, r: Rect, pack: &AudioScheme, name: &str, state: State) {
    let compact = r.3 < 75.;
    let selected = state.checked;
    let bg = if selected && t.contrast {
        t.accent
    } else if state.pressed {
        mix(t.card, t.text, 9)
    } else if selected {
        mix(
            if state.hover { t.card_hot } else { t.card },
            t.accent,
            if t.dark { 12 } else { 7 },
        )
    } else if state.hover {
        t.card_hot
    } else {
        t.card
    };
    let ink = if selected && t.contrast {
        t.on_accent
    } else {
        t.text
    };
    c.fill(r, 8., bg);
    c.outline(
        r,
        8.,
        if selected { t.accent } else { t.border },
        if selected { 2. } else { 1. },
    );
    let offset = if state.pressed { 1. } else { 0. };
    if !t.contrast {
        art::pack(
            c,
            &pack.name,
            r.2 / 2.,
            if compact { 5. } else { 12. } + offset,
        );
    }
    let y = if t.contrast {
        (r.3 - 22.) / 2.
    } else {
        r.3 - if compact { 26. } else { 32. }
    };
    c.text(
        Rect(3., y + offset, r.2 - 6., 22.),
        name,
        if selected { Font::Strong } else { Font::Body },
        CENTER,
        ink,
    );
    if selected {
        let x = r.2 - 15.;
        let (fill, mark) = if t.contrast {
            (t.on_accent, t.accent)
        } else {
            (t.accent, t.on_accent)
        };
        c.dot(x, 15., 15., fill);
        c.line((x - 3.5, 15.), (x - 1., 17.5), mark, 1.45);
        c.line((x - 1., 17.5), (x + 3.5, 12.5), mark, 1.45);
    }
}

#[derive(Clone, Copy)]
struct State {
    hover: bool,
    pressed: bool,
    checked: bool,
    focus: bool,
}

fn button(c: &Canvas, t: Theme, r: Rect, id: u32, s: &str, state: State) {
    let (mut fill, ink) = match id {
        HIDE => (t.accent, t.on_accent),
        ABOUT | BACK => (t.base, if t.contrast { t.text } else { t.accent }),
        _ => (t.control, t.text),
    };
    if state.pressed || state.hover {
        fill = if t.contrast {
            fill
        } else if id == HIDE {
            mix(fill, t.base, if state.pressed { 20 } else { 10 })
        } else if state.pressed {
            mix(t.control_hot, t.text, 5)
        } else {
            t.control_hot
        };
    }
    if !matches!(id, ABOUT | BACK) || state.hover || state.pressed || t.contrast {
        c.fill(r, 4., fill);
        if id != HIDE {
            c.outline(r, 4., t.border, 1.);
        }
    }
    if matches!(id, ABOUT | BACK | PREVIEW) {
        let symbol = match id {
            ABOUT => "\u{e946}",
            BACK => "\u{e72b}",
            _ => "\u{e768}",
        };
        let latin = s.is_ascii();
        let x = if matches!(id, ABOUT | BACK) {
            if latin { 10. } else { 14. }
        } else if latin {
            13.
        } else {
            24.
        };
        c.text(Rect(x, 0., 16., r.3), symbol, Font::Tiny, CENTER, ink);
        c.text(
            Rect(x + 24., 0., r.2 - x - 24., r.3),
            s,
            Font::Body,
            LEFT,
            ink,
        );
    } else {
        c.text(r, s, Font::Body, CENTER, ink);
    }
}

impl View {
    fn paint_control(&self, app: &App, h: HWND, id: u32, dc: HDC) -> bool {
        let mut bounds = RECT::default();
        let mut label = [0u16; 160];
        let mut thumb = RECT::default();
        let is_bar = matches!(id, VOLUME | PITCH);
        let (len, state) = unsafe {
            GetClientRect(h, &mut bounds);
            let len = GetWindowTextW(h, label.as_mut_ptr(), label.len() as i32);
            if is_bar {
                SendMessageW(h, TBM_GETTHUMBRECT, 0, (&raw mut thumb) as isize);
            }
            let is_button = !is_bar && id < TITLE;
            let checked = is_button && SendMessageW(h, BM_GETCHECK, 0, 0) == BST_CHECKED as isize;
            let pressed = if is_button {
                SendMessageW(h, BM_GETSTATE, 0, 0) as u32 & BST_PUSHED != 0
            } else {
                GetCapture() == h
            };
            let focus = GetFocus() == h
                && SendMessageW(h, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS == 0;
            (
                len,
                State {
                    hover: self.hover.get() == id,
                    pressed,
                    checked,
                    focus,
                },
            )
        };
        let name = String::from_utf16_lossy(&label[..len as usize]);
        let t = self.theme.get();
        let dpi = self.dpi.get();
        let unit = 96. / dpi as f32;
        let (w, h) = (bounds.right as f32 * unit, bounds.bottom as f32 * unit);
        let r = Rect(0., 0., w, h);
        self.renderer
            .draw(dc, bounds, dpi, |c| {
                if matches!(
                    id,
                    VOLUME_LABEL | PITCH_LABEL | VOLUME_VALUE | PITCH_VALUE | VOLUME | PITCH
                ) {
                    c.clear(t.card, 1.);
                } else {
                    backdrop(c, t);
                }
                match id {
                    TITLE => c.text(r, &name, Font::Title, LEFT, t.text),
                    about::NAME..=about::NOTICES => about::draw(c, t, r, id, &name),
                    STATUS => {
                        let (_, active) = self.status.get();
                        let color = if active {
                            t.success
                        } else if t.contrast {
                            t.text
                        } else if t.dark {
                            0xfce100
                        } else {
                            0x9d5d00
                        };
                        c.dot(5., h / 2., 7., color);
                        c.text(
                            Rect(16., 0., w - 16., h),
                            &name,
                            Font::Small,
                            LEFT,
                            t.secondary,
                        );
                    }
                    SCHEMES => c.text(r, &name, Font::Strong, LEFT, t.text),
                    VOLUME_LABEL | PITCH_LABEL => {
                        let symbol = if id == VOLUME_LABEL {
                            "\u{e767}"
                        } else {
                            "\u{e9e9}"
                        };
                        c.text(Rect(0., 0., 22., h), symbol, Font::Symbol, CENTER, t.text);
                        c.text(Rect(38., 0., w - 38., h), &name, Font::Body, LEFT, t.text);
                    }
                    VOLUME_VALUE | PITCH_VALUE => c.text(r, &name, Font::Body, RIGHT, t.text),
                    VOLUME | PITCH => slider(
                        c,
                        t,
                        r,
                        (thumb.left + thumb.right) as f32 * unit / 2.,
                        state.hover,
                        state.pressed,
                    ),
                    STARTUP | PAUSE => {
                        let pos = self.switch_position(id, state.checked);
                        let right = if id == STARTUP { w - 16. } else { w - 8. };
                        if id == STARTUP {
                            panel(c, r, t, if state.hover { t.card_hot } else { t.card });
                            c.text(
                                Rect(16., 0., 22., h),
                                "\u{e7e8}",
                                Font::Symbol,
                                CENTER,
                                t.text,
                            );
                            c.text(Rect(54., 0., w - 196., h), &name, Font::Body, LEFT, t.text);
                        }
                        let text = if state.checked {
                            app.lang.t("开", "On")
                        } else {
                            app.lang.t("关", "Off")
                        };
                        c.text(
                            Rect(right - 104., 0., 52., h),
                            text,
                            Font::Body,
                            RIGHT,
                            t.text,
                        );
                        toggle(c, t, (right - 20., h / 2.), pos, state.hover, state.pressed);
                    }
                    i if (PACK..PACK + app.schemes.len() as u32).contains(&i) => {
                        scheme(c, t, r, &app.schemes[(i - PACK) as usize], &name, state);
                    }
                    _ => button(c, t, r, id, &name, state),
                }
                if state.focus {
                    let edge = if id == HIDE || (t.contrast && state.checked && id >= PACK) {
                        t.on_accent
                    } else {
                        t.text
                    };
                    c.outline(r.inset(3.), 4., edge, 1.75);
                }
            })
            .is_ok()
    }
}

// Preserve the original control procedures for hit-testing, keyboard input,
// capture, accessibility and range semantics. Only replace surface painting.
unsafe extern "system" fn child_proc(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    sub: usize,
    _data: usize,
) -> isize {
    unsafe {
        if msg == WM_NCDESTROY {
            RemoveWindowSubclass(hwnd, Some(child_proc), sub);
            return DefSubclassProc(hwnd, msg, wp, lp);
        }
        // The parent's boxed App outlives all of its child HWNDs.
        let ptr = GetWindowLongPtrW(GetParent(hwnd), GWLP_USERDATA) as *const App;
        let Some(app) = ptr.as_ref() else {
            return DefSubclassProc(hwnd, msg, wp, lp);
        };
        let view = &app.view;
        let id = sub as u32;
        match msg {
            // STATIC can paint directly in WM_SETTEXT before WM_PAINT, which
            // flashes the system brush during status and slider updates. Keep
            // the native window text and let the normal paint path render it.
            WM_SETTEXT if matches!(id, STATUS | VOLUME_VALUE | PITCH_VALUE) => {
                let result = DefWindowProcW(hwnd, msg, wp, lp);
                InvalidateRect(hwnd, null(), 0);
                return result;
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                if !view.paint_control(app, hwnd, id, dc) {
                    DefSubclassProc(hwnd, WM_PRINTCLIENT, dc as usize, PRF_CLIENT as isize);
                }
                EndPaint(hwnd, &ps);
                return 0;
            }
            WM_PRINTCLIENT if wp != 0 => {
                if view.paint_control(app, hwnd, id, wp as HDC) {
                    return 0;
                }
            }
            WM_ERASEBKGND => return 1,
            WM_MOUSEMOVE if id < TITLE && view.hover.get() != id => {
                let old = view.hover.replace(id);
                if old != 0 {
                    view.invalidate(old);
                }
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
                view.invalidate(id);
            }
            WM_MOUSELEAVE if view.hover.get() == id => {
                view.hover.set(0);
                view.invalidate(id);
            }
            _ => {}
        }
        // Windows' stock thumb is narrower and sits higher than the round
        // Fluent thumb. Treat a press anywhere on the visible circle as a
        // native thumb press. The trackbar still handles capture and dragging.
        let mut lp = lp;
        if msg == WM_LBUTTONDOWN && matches!(id, VOLUME | PITCH) {
            let mut knob = RECT::default();
            let mut area = RECT::default();
            SendMessageW(hwnd, TBM_GETTHUMBRECT, 0, (&raw mut knob) as isize);
            GetClientRect(hwnd, &mut area);
            let x = i32::from(lp as i16);
            let y = i32::from((lp >> 16) as i16);
            let center = (knob.left + knob.right) / 2;
            let radius = px(12, view.dpi.get());
            if (x - center).abs() <= radius && (y - area.bottom / 2).abs() <= radius {
                lp = (center | (((knob.top + knob.bottom) / 2) << 16)) as isize;
            }
        }
        let result = DefSubclassProc(hwnd, msg, wp, lp);
        if matches!(
            msg,
            WM_SETFOCUS
                | WM_KILLFOCUS
                | WM_CAPTURECHANGED
                | BM_SETSTATE
                | WM_UPDATEUISTATE
                | WM_LBUTTONDOWN
                | WM_LBUTTONUP
        ) && IsWindow(hwnd) != 0
        {
            InvalidateRect(hwnd, null(), 0);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vertical_navigation_skips_empty_cells_and_wraps() {
        assert_eq!(Layout::adjacent_row(2, 8, true), 6);
        assert_eq!(Layout::adjacent_row(1, 9, false), 5);
        for count in 1..=12 {
            for index in 0..count {
                let next = Layout::adjacent_row(index, count, true);
                assert!(next < count);
                assert_eq!(next % 4, index % 4);
                assert_eq!(Layout::adjacent_row(next, count, false), index);
            }
        }
    }

    #[test]
    fn both_sizes_fit_the_grid_above_the_mixer() {
        for compact in [false, true] {
            for count in 1..=12 {
                let layout = Layout::new(count, compact);
                for index in 0..count {
                    let (x, y, w, h) = layout.tile(index as i32);
                    assert!(x >= 24 && x + w <= WIDTH - 24 && y + h < layout.levels_top);
                }
                assert!(layout.login_top + layout.row < layout.footer);
                assert!(layout.height - layout.footer >= 52);
            }
        }
    }
}
