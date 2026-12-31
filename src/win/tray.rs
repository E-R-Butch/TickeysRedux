use super::*;
use windows_sys::Win32::UI::Shell::*;

fn data(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}

fn icon(app: &App) -> NOTIFYICONDATAW {
    let mut data = data(app.hwnd);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
    data.uCallbackMessage = TRAY;
    data.hIcon = view::icon(16, app.hwnd);
    let label = if app.model.borrow().prefs.paused {
        app.lang.t("已暂停", "Paused").to_owned()
    } else {
        app.lang.pack(&app.schemes[app.selected()])
    };
    for (dst, ch) in data
        .szTip
        .iter_mut()
        .take(127)
        .zip(format!("Tickeys Redux · {label}").encode_utf16())
    {
        *dst = ch;
    }
    data
}

pub(super) fn install(app: &App) -> bool {
    let mut data = icon(app);
    unsafe {
        if Shell_NotifyIconW(NIM_ADD, &data) == 0 && Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
            return false;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        Shell_NotifyIconW(NIM_SETVERSION, &data);
    }
    true
}

pub(super) fn update(app: &App) {
    if unsafe { Shell_NotifyIconW(NIM_MODIFY, &icon(app)) } == 0 {
        app.install_icon();
    }
}

pub(super) fn remove(hwnd: HWND) {
    unsafe {
        Shell_NotifyIconW(NIM_DELETE, &data(hwnd));
    }
}

struct Menu(HMENU);

impl Menu {
    fn new() -> Self {
        Self(unsafe { CreatePopupMenu() })
    }
    fn item(&self, id: u32, name: &str, checked: bool) {
        let flags = if checked { MF_CHECKED } else { MF_STRING };
        unsafe {
            AppendMenuW(self.0, flags, id as usize, wide(name).as_ptr());
        }
    }
    fn separator(&self) {
        unsafe {
            AppendMenuW(self.0, MF_SEPARATOR, 0, null());
        }
    }
    fn sub(&self, name: &str, menu: Self) {
        if unsafe { AppendMenuW(self.0, MF_POPUP, menu.0 as usize, wide(name).as_ptr()) } != 0 {
            // Ownership is transferred to the parent menu.
            std::mem::forget(menu);
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.0);
        }
    }
}

fn sound_menu(app: &App) -> Menu {
    let menu = Menu::new();
    let selected = app.selected();
    for (i, pack) in app.schemes.iter().enumerate() {
        menu.item(PACK + i as u32, &app.lang.pack(pack), i == selected);
    }
    menu
}

fn menu(app: &App) -> Menu {
    let l = app.lang;
    let model = app.model.borrow();
    let prefs = &model.prefs;
    let main = Menu::new();
    main.item(SHOW, l.t("打开设置", "Open settings"), false);
    main.item(PAUSE, app.pause_label(), false);
    main.separator();
    main.sub(l.t("音效方案", "Sound scheme"), sound_menu(app));
    let volume = Menu::new();
    for (i, &gain) in GAINS.iter().enumerate() {
        volume.item(
            GAIN + i as u32,
            &format!("{gain}%"),
            prefs.volume_percent == gain as f32,
        );
    }
    main.sub(l.t("音量", "Volume"), volume);
    let pitch = Menu::new();
    for (i, &speed) in SPEEDS.iter().enumerate() {
        let value = speed as f32 / 100.;
        pitch.item(
            SPEED + i as u32,
            &format!("{value:.2}×"),
            prefs.pitch == value,
        );
    }
    main.sub(l.t("音调", "Pitch"), pitch);
    main.item(PREVIEW, l.t("试听", "Test sound"), false);
    main.item(RECONNECT, l.t("重新连接音频设备", "Reconnect audio"), false);
    main.separator();
    main.item(
        STARTUP,
        l.t("登录时启动", "Start at login"),
        preferences::at_login(),
    );
    main.item(
        ABOUT,
        l.t("关于 Tickeys Redux", "About Tickeys Redux"),
        false,
    );
    main.item(QUIT, l.t("退出", "Quit"), false);
    main
}

pub(super) fn event(app: &App, wp: usize, lp: isize) {
    let event = lp as u32 & 0xffff;
    let modern = (lp as u32) >> 16 != 0;
    if event == NIN_SELECT || event == NIN_SELECT + 1 || (!modern && event == WM_LBUTTONUP) {
        app.show();
    } else if event == WM_CONTEXTMENU || (!modern && event == WM_RBUTTONUP) {
        let menu = menu(app);
        let mut pos = POINT {
            x: wp as i16 as i32,
            y: (wp >> 16) as i16 as i32,
        };
        let id = unsafe {
            if !modern || (pos.x == -1 && pos.y == -1) {
                GetCursorPos(&mut pos);
            }
            SetForegroundWindow(app.hwnd);
            let id = TrackPopupMenu(
                menu.0,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pos.x,
                pos.y,
                0,
                app.hwnd,
                null(),
            );
            PostMessageW(app.hwnd, WM_NULL, 0, 0);
            id
        };
        if id != 0 {
            app.command(id as u32);
        }
    }
}
