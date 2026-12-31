//! Raw Input receives make events in the background. It never translates
//! characters or intercepts the application's own keyboard messages.
use std::mem::size_of;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Input::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{RI_KEY_BREAK, RI_KEY_E0};

pub fn listen(hwnd: HWND, enabled: bool) -> std::io::Result<()> {
    let device = RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: 6, // Generic Desktop / Keyboard
        dwFlags: if enabled {
            RIDEV_INPUTSINK
        } else {
            RIDEV_REMOVE
        },
        hwndTarget: if enabled { hwnd } else { null_mut() },
    };
    if unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

pub fn keydown(handle: HRAWINPUT) -> Option<u8> {
    // A single keyboard packet fits on the stack. Ignore other HID input.
    let mut packet = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let read = unsafe {
        GetRawInputData(
            handle,
            RID_INPUT,
            (&raw mut packet).cast(),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    if read == u32::MAX
        || (read as usize) < size_of::<RAWINPUTHEADER>() + size_of::<RAWKEYBOARD>()
        || packet.header.dwType != RIM_TYPEKEYBOARD
    {
        return None;
    }
    // SAFETY: The header and size above identify an initialized keyboard union member.
    map_key(unsafe { packet.data.keyboard })
}

fn map_key(key: RAWKEYBOARD) -> Option<u8> {
    if key.Flags & RI_KEY_BREAK as u16 != 0 || key.MakeCode == 0xff {
        return None;
    }
    match key.VKey {
        // CoreGraphics reports modifier-only transitions separately from key-down.
        0 | 0xff | VK_PACKET | VK_PROCESSKEY | VK_SHIFT | VK_CONTROL | VK_MENU | VK_LWIN
        | VK_RWIN | VK_CAPITAL | VK_LSHIFT | VK_RSHIFT | VK_LCONTROL | VK_RCONTROL | VK_LMENU
        | VK_RMENU => return None,
        VK_RETURN => return Some(36), // Includes keypad Enter.
        VK_SPACE => return Some(49),
        VK_BACK => return Some(51),
        _ => {}
    }
    // Existing packs use Apple physical key numbers even for ordinary keys
    // (keycode % non_unique_count). Preserve ANSI positions across layouts.
    // Reserve 128..255 for unmapped keys. Never pass through VK_HOME/1/3,
    // whose Windows numbers collide with Return, Space and Backspace.
    let fallback = 128 | (key.VKey as u8 & 127);
    if key.Flags & RI_KEY_E0 as u16 != 0 {
        return Some(match key.VKey {
            VK_LEFT => 123,
            VK_RIGHT => 124,
            VK_UP => 126,
            VK_DOWN => 125,
            VK_HOME => 115,
            VK_END => 119,
            VK_PRIOR => 116,
            VK_NEXT => 121,
            VK_DELETE => 117,
            VK_INSERT => 114,
            VK_DIVIDE => 75,
            _ => fallback,
        });
    }
    let code = match key.MakeCode {
        0x01 => 53,
        0x02..=0x0d => [18, 19, 20, 21, 23, 22, 26, 28, 25, 29, 27, 24][key.MakeCode as usize - 2],
        0x0f => 48,
        0x10..=0x1b => {
            [12, 13, 14, 15, 17, 16, 32, 34, 31, 35, 33, 30][key.MakeCode as usize - 0x10]
        }
        0x1e..=0x29 => [0, 1, 2, 3, 5, 4, 38, 40, 37, 41, 39, 50][key.MakeCode as usize - 0x1e],
        0x2b => 42,
        0x2c..=0x35 => [6, 7, 8, 9, 11, 45, 46, 43, 47, 44][key.MakeCode as usize - 0x2c],
        0x37 => 67,
        0x3b..=0x44 => [122, 120, 99, 118, 96, 97, 98, 100, 101, 109][key.MakeCode as usize - 0x3b],
        0x47..=0x53 => {
            [89, 91, 92, 78, 86, 87, 88, 69, 83, 84, 85, 82, 65][key.MakeCode as usize - 0x47]
        }
        0x57 => 103,
        0x58 => 111,
        _ => fallback,
    };
    Some(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mapped(vk: u16, scan: u16, flags: u16) -> Option<u8> {
        map_key(RAWKEYBOARD {
            VKey: vk,
            MakeCode: scan,
            Flags: flags,
            ..Default::default()
        })
    }

    #[test]
    fn ordinary_keys_do_not_alias_special_samples() {
        for vk in 0..=255 {
            for scan in 0..=0x58 {
                for flags in [0, RI_KEY_E0 as u16] {
                    let code = mapped(vk, scan, flags);
                    assert_eq!(code == Some(36), vk == VK_RETURN);
                    assert_eq!(code == Some(49), vk == VK_SPACE);
                    assert_eq!(code == Some(51), vk == VK_BACK);
                }
            }
        }
        assert_eq!(mapped(VK_A, 0x1e, 0), Some(0));
        assert_eq!(mapped(VK_1, 2, 0), Some(18));
        assert_eq!(mapped(VK_HOME, 0x47, 2), Some(115));
    }

    #[test]
    fn breaks_overruns_and_modifiers_are_silent() {
        assert_eq!(mapped(VK_RETURN, 28, 1), None);
        assert_eq!(mapped(VK_RETURN, 0xff, 0), None);
        for vk in [VK_SHIFT, VK_LCONTROL, VK_MENU, VK_RWIN, 0xff] {
            assert_eq!(mapped(vk, 0, 0), None);
        }
    }
}
