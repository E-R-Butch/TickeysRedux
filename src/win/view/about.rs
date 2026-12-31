//! The About page shares the settings window, native focus order and footer.
use super::*;

pub(super) const NAME: u32 = 508;
const VERSION: u32 = 509;
const AUTHOR: u32 = 510;
const MAINTAINER: u32 = 511;
const PRIVACY: u32 = 512;
const TRAY_HELP: u32 = 513;
pub(super) const NOTICES: u32 = 514;

impl View {
    pub(super) fn create_about(&self, l: Language, button: u32) -> Result<(), String> {
        for (id, text) in [
            (NAME, "Tickeys Redux"),
            (
                VERSION,
                l.t(
                    concat!("版本 ", env!("CARGO_PKG_VERSION")),
                    concat!("Version ", env!("CARGO_PKG_VERSION")),
                ),
            ),
            (
                AUTHOR,
                l.t(
                    "原作　应元东 · yingDev",
                    "Original by Ying Yuandong · yingDev",
                ),
            ),
            (
                MAINTAINER,
                l.t("维护　Sinclair Liu", "Maintained by Sinclair Liu"),
            ),
            (
                PRIVACY,
                l.t(
                    "音效在本机播放，不记录输入内容。",
                    "Sounds play locally. Typed text is never stored.",
                ),
            ),
            (
                TRAY_HELP,
                l.t(
                    "关闭窗口后保留在托盘，右键点击托盘图标即可退出。",
                    "Close to tray. Right-click the tray icon to quit.",
                ),
            ),
            (
                NOTICES,
                l.t(
                    "许可证与音效来源见随附的 Notices 文件夹。",
                    "See the Notices folder for licenses and audio credits.",
                ),
            ),
            (BACK, l.t("返回", "Back")),
        ] {
            let h = self.add(id, text, if id == BACK { button } else { 0 })?;
            unsafe {
                ShowWindow(h, SW_HIDE);
            }
        }
        Ok(())
    }

    pub(crate) fn set_page(&self, about: bool) {
        if self.about.replace(about) == about {
            return;
        }
        self.finish_motion();
        self.hover.set(0);
        unsafe {
            let mut h = GetWindow(self.hwnd, GW_CHILD);
            while !h.is_null() {
                let id = GetDlgCtrlID(h) as u32;
                let visible = !self.pack_id(id)
                    && (matches!(id, HIDE | QUIT) || matches!(id, BACK | NAME..=NOTICES) == about);
                ShowWindow(h, if visible { SW_SHOWNA } else { SW_HIDE });
                h = GetWindow(h, GW_HWNDNEXT);
            }
            SetFocus(self.control(if about { BACK } else { ABOUT }));
        }
        self.repaint();
    }

    pub(super) fn place_about(&self, a: Layout, footer_y: i32) {
        let rows = rows_top(a);
        self.place(NAME, (24, rows - 79, INNER, 38));
        self.place(VERSION, (24, rows - 37, INNER, 20));
        for id in AUTHOR..=NOTICES {
            self.place(
                id,
                (24, rows + (id - AUTHOR) as i32 * (a.row + 5), INNER, a.row),
            );
        }
        self.place(BACK, (24, footer_y, 94, 34));
    }

    pub(super) fn draw_logo(&self, dc: HDC, a: Layout) {
        let dpi = self.dpi.get();
        let y = rows_top(a) - 79;
        let side = (y - 16).clamp(0, 80);
        if side > 0 {
            let left = px((WIDTH - side) / 2, dpi);
            let top = px((y - side) / 2, dpi);
            let size = px(side, dpi);
            // The source artwork has a white square behind its rounded edges.
            // Clip the large mark without altering the embedded application icon.
            unsafe {
                let saved = SaveDC(dc);
                let cut = (size / 40).max(1);
                let clip = CreateRoundRectRgn(
                    left + cut,
                    top + cut,
                    left + size - cut + 1,
                    top + size - cut + 1,
                    size / 2,
                    size / 2,
                );
                if !clip.is_null() {
                    if saved != 0 {
                        ExtSelectClipRgn(dc, clip, RGN_AND);
                    }
                    DeleteObject(clip);
                }
                DrawIconEx(
                    dc,
                    left,
                    top,
                    icon(side, self.hwnd),
                    size,
                    size,
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
                if saved != 0 {
                    RestoreDC(dc, saved);
                }
            }
        }
    }
}

fn rows_top(a: Layout) -> i32 {
    a.footer - 5 * (a.row + 5) - 12
}

pub(super) fn draw(c: &Canvas, t: Theme, r: Rect, id: u32, label: &str) {
    let symbol = match id {
        NAME => return c.text(r, label, Font::Title, CENTER, t.text),
        VERSION => return c.text(r, label, Font::Small, CENTER, t.secondary),
        AUTHOR => "\u{e77b}",
        MAINTAINER => "\u{e943}",
        PRIVACY => "\u{e72e}",
        TRAY_HELP => "\u{e8a7}",
        _ => "\u{e8b7}",
    };
    panel(c, r, t, t.card);
    c.text(
        Rect(16., 0., 22., r.3),
        symbol,
        Font::Symbol,
        CENTER,
        t.text,
    );
    c.text(
        Rect(54., 0., r.2 - 68., r.3),
        label,
        Font::Body,
        LEFT,
        t.text,
    );
}
