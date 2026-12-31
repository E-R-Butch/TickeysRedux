//! System theme snapshot for the Win32 UI. Palette entries are 0xRRGGBB.
use std::cell::Cell;
use windows::{
    UI::ViewManagement::{UIColorType, UISettings},
    Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize},
};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::{Dwm::*, Gdi::*},
    UI::{
        Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
        Controls::MARGINS,
        WindowsAndMessaging::{
            SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST, SystemParametersInfoW,
        },
    },
};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Theme {
    pub dark: bool,
    pub contrast: bool,
    pub motion: bool,
    pub mica: bool,
    pub accent: u32,
    pub on_accent: u32,
    pub base: u32,
    pub card: u32,
    pub card_hot: u32,
    pub text: u32,
    pub secondary: u32,
    pub border: u32,
    pub control: u32,
    pub control_hot: u32,
    pub track: u32,
    pub thumb: u32,
    pub success: u32,
}

impl Theme {
    pub(super) fn read(hwnd: HWND) -> Self {
        // DWM and COM can dispatch window messages synchronously. A nested
        // refresh must neither initialize WinRT again nor change the frame.
        thread_local! {
            static READING: Cell<bool> = const { Cell::new(false) };
            static LAST: Cell<Option<Theme>> = const { Cell::new(None) };
        }
        if READING.replace(true) {
            return LAST.get().unwrap_or_else(Self::system);
        }
        let mut high = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        let contrast = unsafe {
            SystemParametersInfoW(SPI_GETHIGHCONTRAST, high.cbSize, (&raw mut high).cast(), 0) != 0
                && high.dwFlags & HCF_HIGHCONTRASTON != 0
        };
        let (mut theme, effects) = if contrast {
            (Self::system(), false)
        } else {
            Self::personalized().unwrap_or_else(|| {
                let dark = luminance(system_color(COLOR_WINDOW)) < 0.18;
                (Self::palette(dark, system_color(COLOR_HIGHLIGHT)), false)
            })
        };
        theme.mica = frame(hwnd, theme.dark && !contrast, effects);
        LAST.set(Some(theme));
        READING.set(false);
        theme
    }

    fn personalized() -> Option<(Self, bool)> {
        // Balance every successful RoInitialize (including S_FALSE). The
        // UISettings interface drops before the thread's apartment reference.
        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                unsafe { RoUninitialize() }
            }
        }
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED).ok()? };
        let _apartment = Apartment;
        let settings = UISettings::new().ok()?;
        let color = |kind| {
            settings
                .GetColorValue(kind)
                .ok()
                .map(|c| u32::from_be_bytes([0, c.R, c.G, c.B]))
        };
        let dark = luminance(color(UIColorType::Foreground)?) > 0.5;
        let shade = if dark {
            UIColorType::AccentLight2
        } else {
            UIColorType::AccentDark1
        };
        let accent = color(shade).or_else(|| color(UIColorType::Accent))?;
        let mut theme = Self::palette(dark, accent);
        theme.motion = settings.AnimationsEnabled().unwrap_or(theme.motion);
        Some((theme, settings.AdvancedEffectsEnabled().unwrap_or(false)))
    }

    fn system() -> Self {
        // Respect the user's foreground/background pairs in contrast themes.
        let base = system_color(COLOR_WINDOW);
        let text = system_color(COLOR_WINDOWTEXT);
        Self {
            dark: luminance(base) < luminance(text),
            contrast: true,
            motion: false,
            mica: false,
            accent: system_color(COLOR_HIGHLIGHT),
            on_accent: system_color(COLOR_HIGHLIGHTTEXT),
            base,
            card: base,
            card_hot: base,
            text,
            secondary: text,
            border: text,
            control: base,
            control_hot: base,
            track: text,
            thumb: base,
            success: text,
        }
    }

    fn palette(dark: bool, accent: u32) -> Self {
        let pick = |light, night| if dark { night } else { light };
        let mut animate = 0i32;
        unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animate).cast(), 0);
        }
        let control_hot = pick(0xf1f1f1, 0x404040);
        Self {
            dark,
            contrast: false,
            motion: animate != 0,
            mica: false,
            accent: readable(accent, control_hot, dark),
            on_accent: pick(0xffffff, 0x000000),
            base: pick(0xf3f3f3, 0x202020),
            card: pick(0xfbfbfb, 0x2d2d2d),
            card_hot: pick(0xf6f6f6, 0x343434),
            text: pick(0x1b1b1b, 0xffffff),
            secondary: pick(0x5d5d5d, 0xcecece),
            border: pick(0xe2e2e2, 0x414141),
            control: pick(0xffffff, 0x383838),
            control_hot,
            track: pick(0x858585, 0xaaaaaa),
            thumb: pick(0xffffff, 0x454545),
            success: pick(0x0f7b0f, 0x6ccb5f),
        }
    }
}

fn system_color(index: SYS_COLOR_INDEX) -> u32 {
    let [r, g, b, _] = unsafe { GetSysColor(index) }.to_le_bytes();
    u32::from_be_bytes([0, r, g, b])
}

fn luminance(color: u32) -> f64 {
    let [_, r, g, b] = color.to_be_bytes();
    let linear = |value| {
        let s = f64::from(value) / 255.0;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

// Accents are used both as button fills and as text on a neutral surface.
// Only move a system shade toward black/white if it falls below 4.5:1.
fn readable(accent: u32, surface: u32, dark: bool) -> u32 {
    let bg = luminance(surface) + 0.05;
    let [_, r, g, b] = accent.to_be_bytes();
    let end = if dark { 255 } else { 0 };
    for step in 0..16 {
        let mix = |v| ((u32::from(v) * (16 - step) + end * step) / 16) as u8;
        let color = u32::from_be_bytes([0, mix(r), mix(g), mix(b)]);
        let fg = luminance(color) + 0.05;
        if (if dark { fg / bg } else { bg / fg }) >= 4.5 {
            return color;
        }
    }
    if dark { 0xffffff } else { 0 }
}

fn frame(hwnd: HWND, dark: bool, effects: bool) -> bool {
    let set = |attr: DWMWINDOWATTRIBUTE, value: i32| unsafe {
        DwmSetWindowAttribute(
            hwnd,
            attr as u32,
            (&raw const value).cast(),
            size_of::<i32>() as u32,
        ) >= 0
    };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark));
    set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
    // Probe the documented backdrop API (Windows 11 22H2 onwards). Reset
    // both the material and margins when transparency is later disabled.
    if effects && set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW) {
        let glass = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        if unsafe { DwmExtendFrameIntoClientArea(hwnd, &glass) } >= 0 {
            return true;
        }
    }
    set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_NONE);
    unsafe {
        DwmExtendFrameIntoClientArea(hwnd, &MARGINS::default());
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_accents_remain_readable_in_both_modes() {
        for dark in [false, true] {
            for input in [0, 0xffffff, 0x808080, 0xffe100, 0x0067c0, 0x003504] {
                let t = Theme::palette(dark, input);
                let a = luminance(t.accent) + 0.05;
                for color in [
                    t.on_accent,
                    t.base,
                    t.card,
                    t.card_hot,
                    t.control,
                    t.control_hot,
                ] {
                    let b = luminance(color) + 0.05;
                    assert!(a.max(b) / a.min(b) >= 4.5);
                }
            }
        }
    }
}
