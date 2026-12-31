//! Native Windows desktop entry point. Only the message-loop thread touches
//! the view or settings. Raw key events are never converted into text.
mod art;
mod draw;
mod endpoints;
mod input;
mod preferences;
mod theme;
mod tray;
mod view;

use preferences::Preferences;
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    ptr::{null, null_mut},
};
use tickeys_lib::{AudioScheme, OutputStatus, SchemeStatus, Tickeys, spawn_audio_worker};
use windows_sys::{
    Win32::{
        Foundation::*,
        Globalization::GetUserDefaultUILanguage,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Controls::*, WindowsAndMessaging::*},
    },
    core::w,
};

const CLASS: *const u16 = w!("TickeysRedux.Settings");
const TRAY: u32 = WM_APP + 1;
const REOPEN: u32 = WM_APP + 2;
const ROUTE_CHANGED: u32 = WM_APP + 3;
const REFRESH: usize = 1;
const SAVE: usize = 2;
const ROUTE: usize = 3;
const RETRY_TRAY: usize = 4;
const MOTION: usize = 5;
const KEY_LIGHT: usize = 6;
const AUDITION: usize = 7;
const SHOW: u32 = 101;
const QUIT: u32 = 102;
const PAUSE: u32 = 103;
const PREVIEW: u32 = 104;
const STARTUP: u32 = 105;
const VOLUME: u32 = 106;
const PITCH: u32 = 107;
const HIDE: u32 = 108;
const ABOUT: u32 = 109;
const RECONNECT: u32 = 110;
const BACK: u32 = 111;
const PICKER: u32 = 112;
const KEYBOARD: u32 = 113;
const PACK: u32 = 200;
const GAIN: u32 = 300;
const SPEED: u32 = 400;
const GAINS: [u32; 4] = [25, 50, 75, 100];
const SPEEDS: [u32; 6] = [25, 50, 75, 100, 150, 200];

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[derive(Clone, Copy)]
struct Language(bool);

impl Language {
    fn system() -> Self {
        Self(unsafe { GetUserDefaultUILanguage() } & 0x3ff == 4)
    }
    fn t(self, zh: &'static str, en: &'static str) -> &'static str {
        if self.0 { zh } else { en }
    }
    fn pack(self, scheme: &AudioScheme) -> String {
        // These names are literal entries in the existing Apple string tables.
        let strings = self.t(
            include_str!("../../assets/lproj/zh-Hans.lproj/Localizable.strings"),
            include_str!("../../assets/lproj/Base.lproj/Localizable.strings"),
        );
        let prefix = format!("\"{}\" = \"", scheme.name);
        strings
            .lines()
            .find_map(|s| s.strip_prefix(&prefix)?.strip_suffix("\";"))
            .unwrap_or(&scheme.display_name)
            .to_owned()
    }
}

fn schemes() -> Result<Vec<AudioScheme>, String> {
    let mut list: Vec<AudioScheme> =
        serde_json::from_str(include_str!("../../assets/data/schemes.json"))
            .map_err(|e| e.to_string())?;
    // Keep the shared asset inventory and existing saved IDs stable.
    list.sort_by_key(|s| match s.name.as_str() {
        "cream" => 0,
        "scissor" => 1,
        "mechanical" => 2,
        _ => 3,
    });
    if list.is_empty() {
        Err("No sound schemes".into())
    } else {
        Ok(list)
    }
}

struct Model {
    prefs: Preferences,
    engine: Tickeys,
}

struct App {
    hwnd: HWND,
    lang: Language,
    schemes: Vec<AudioScheme>,
    model: RefCell<Model>,
    file: PathBuf,
    dirty: Cell<bool>,
    listening: Cell<bool>,
    sleeping: Cell<bool>,
    has_icon: Cell<bool>,
    taskbar_created: u32,
    watch: RefCell<Option<endpoints::Watch>>,
    view: view::View,
    preview_step: Cell<usize>,
}

impl App {
    fn selected(&self) -> usize {
        let model = self.model.borrow();
        self.schemes
            .iter()
            .position(|s| s.name == model.prefs.scheme)
            .unwrap_or(0)
    }

    fn pause_label(&self) -> &'static str {
        if self.model.borrow().prefs.paused {
            self.lang.t("恢复音效", "Resume")
        } else {
            self.lang.t("暂停音效", "Pause")
        }
    }

    fn setup(&self, hidden: bool) -> Result<(), String> {
        self.view.create(self)?;
        self.watch.replace(endpoints::Watch::new(self.hwnd).ok());
        self.update_input();
        self.install_icon();
        self.sync();
        if !hidden || !self.has_icon.get() {
            self.show();
        }
        Ok(())
    }

    fn install_icon(&self) {
        self.has_icon.set(tray::install(self));
        unsafe {
            if self.has_icon.get() {
                KillTimer(self.hwnd, RETRY_TRAY);
            } else {
                SetTimer(self.hwnd, RETRY_TRAY, 3000, None);
            }
        }
    }

    fn show(&self) {
        self.show_page(false);
    }

    fn show_page(&self, about: bool) {
        self.view.set_picker(self, false);
        if about {
            self.cancel_preview();
        }
        if !self.listening.get() && !self.model.borrow().prefs.paused {
            self.update_input();
        }
        self.sync();
        self.view.set_page(about);
        unsafe {
            ShowWindow(self.hwnd, SW_RESTORE);
            SetForegroundWindow(self.hwnd);
            SetTimer(self.hwnd, REFRESH, 500, None);
        }
    }

    fn hide(&self) {
        self.cancel_preview();
        self.view.set_picker(self, false);
        self.save();
        unsafe {
            if self.has_icon.get() {
                KillTimer(self.hwnd, REFRESH);
                ShowWindow(self.hwnd, SW_HIDE);
            } else {
                // Never orphan an invisible listener if Explorer is unavailable.
                ShowWindow(self.hwnd, SW_MINIMIZE);
            }
        }
    }

    fn update_input(&self) {
        let enabled = !self.model.borrow().prefs.paused && !self.sleeping.get();
        let result = input::listen(self.hwnd, enabled);
        self.listening.set(enabled && result.is_ok());
    }

    fn reconnect(&self) {
        if self.watch.borrow().is_none() {
            self.watch.replace(endpoints::Watch::new(self.hwnd).ok());
        }
        self.model.borrow_mut().engine.reconnect_output();
        self.view.refresh_status(self);
    }

    fn status(&self) -> (&'static str, bool) {
        let l = self.lang;
        let state = self.model.borrow();
        let audio = state.engine.audio_status();
        if matches!(audio.scheme, SchemeStatus::Failed(_)) {
            return (l.t("音效加载失败", "Unable to load this pack"), false);
        }
        if matches!(audio.output, OutputStatus::Retrying(_)) {
            return (l.t("正在重试音频输出", "Retrying audio output"), false);
        }
        if state.prefs.paused {
            return (l.t("已暂停键盘音效", "Typing sounds paused"), false);
        }
        if !self.listening.get() {
            return (l.t("键盘监听不可用", "Keyboard input unavailable"), false);
        }
        if audio.output != OutputStatus::Ready || audio.scheme != SchemeStatus::Ready {
            return (l.t("正在准备声音", "Preparing audio"), false);
        }
        if self.watch.borrow().is_none() {
            return (
                l.t("设备切换需手动重连", "Reconnect after device changes"),
                false,
            );
        }
        if state.prefs.volume_percent == 0.0 {
            return (l.t("音量为零", "Volume is zero"), false);
        }
        (
            l.t(
                "直接打字或点击键帽试听",
                "Type here or click a key to listen",
            ),
            true,
        )
    }

    fn sync(&self) {
        self.view.sync(self);
        if self.has_icon.get() {
            tray::update(self);
        }
    }

    fn change(&self, action: impl FnOnce(&mut Model)) {
        action(&mut self.model.borrow_mut());
        self.dirty.set(true);
        // Disk I/O never runs in the keyboard or slider callbacks.
        unsafe {
            SetTimer(self.hwnd, SAVE, 350, None);
        }
    }

    fn save(&self) {
        unsafe {
            KillTimer(self.hwnd, SAVE);
        }
        if self.dirty.replace(false) {
            let result = self.model.borrow().prefs.save(&self.file);
            if let Err(e) = result {
                message(
                    self.hwnd,
                    &format!(
                        "{}\n{e}",
                        self.lang.t("无法保存设置", "Could not save settings")
                    ),
                    MB_ICONWARNING,
                );
            }
        }
    }

    fn set_levels(&self, volume: Option<f32>, pitch: Option<f32>) {
        self.change(|model| {
            if let Some(v) = volume {
                model.prefs.volume_percent = v;
                model.engine.set_volume(v / 100.0);
            }
            if let Some(p) = pitch {
                model.prefs.pitch = p;
                model.engine.set_pitch(p);
            }
        });
        self.view.levels(self);
        self.view.refresh_status(self);
    }

    fn command(&self, id: u32) {
        match id {
            SHOW => self.show(),
            BACK => self.view.set_page(false),
            2 if self.view.picking.get() => self.view.set_picker(self, false),
            2 if self.view.about.get() => self.view.set_page(false),
            HIDE | 2 => self.hide(), // IDCANCEL / Escape
            QUIT => unsafe {
                DestroyWindow(self.hwnd);
            },
            PAUSE => {
                self.cancel_preview();
                self.change(|m| m.prefs.paused = !m.prefs.paused);
                self.update_input();
                self.sync();
            }
            PICKER => self.view.set_picker(self, !self.view.picking.get()),
            PREVIEW => self.start_preview(),
            KEYBOARD => self.audition(self.view.take_key()),
            RECONNECT => {
                self.update_input();
                self.reconnect();
            }
            STARTUP => {
                if let Err(e) = preferences::set_at_login(!preferences::at_login()) {
                    message(
                        self.hwnd,
                        &format!(
                            "{}\n{e}",
                            self.lang.t("无法更新登录项", "Could not update login item")
                        ),
                        MB_ICONWARNING,
                    );
                }
                self.view.startup();
            }
            ABOUT => self.show_page(true),
            i if (PACK..PACK + self.schemes.len() as u32).contains(&i) => {
                self.cancel_preview();
                self.view.set_picker(self, false);
                let pack = &self.schemes[(i - PACK) as usize];
                self.change(|m| {
                    if m.engine.load_bundled_scheme(&pack.name).is_ok() {
                        m.prefs.scheme.clone_from(&pack.name);
                    }
                });
                self.sync();
                self.audition(0);
            }
            i if (GAIN..GAIN + GAINS.len() as u32).contains(&i) => {
                self.set_levels(Some(GAINS[(i - GAIN) as usize] as f32), None)
            }
            i if (SPEED..SPEED + SPEEDS.len() as u32).contains(&i) => {
                self.set_levels(None, Some(SPEEDS[(i - SPEED) as usize] as f32 / 100.0))
            }
            _ => {}
        }
    }

    fn cancel_preview(&self) {
        unsafe {
            KillTimer(self.hwnd, AUDITION);
        }
        self.preview_step.set(0);
    }

    fn audition(&self, key: u8) {
        self.model.borrow().engine.handle_keydown(key);
        self.view.flash(key);
    }

    fn start_preview(&self) {
        self.view.set_picker(self, false);
        self.cancel_preview();
        self.preview_note();
    }

    fn preview_note(&self) {
        // A short typing sample including a space and a return.
        const TAPS: [(u8, u32); 6] = [(0, 103), (32, 88), (49, 160), (4, 93), (8, 147), (36, 0)];
        let i = self.preview_step.get();
        let (key, gap) = TAPS[i];
        self.audition(key);
        if gap == 0 || unsafe { SetTimer(self.hwnd, AUDITION, gap, None) } == 0 {
            self.cancel_preview();
        } else {
            self.preview_step.set(i + 1);
        }
    }

    fn handle(&self, msg: u32, wp: usize, lp: isize) -> Option<isize> {
        let hwnd = self.hwnd;
        match msg {
            WM_INPUT => {
                if self.listening.get() {
                    if let Some(code) = input::keydown(lp as _) {
                        self.model.borrow().engine.handle_keydown(code);
                        // Never display input sent to a different app.
                        if wp == RIM_INPUT as usize && unsafe { GetForegroundWindow() } == self.hwnd
                        {
                            self.view.flash(code);
                        }
                    }
                }
                return None; // DefWindowProc must clean up foreground input.
            }
            WM_COMMAND if wp >> 16 == BN_CLICKED as usize => self.command((wp & 0xffff) as u32),
            WM_HSCROLL if lp != 0 => self.view.slider(self, lp as HWND),
            WM_PAINT => self.view.paint(None),
            WM_PRINTCLIENT if wp != 0 => self.view.paint(Some(wp as _)),
            WM_ERASEBKGND => return Some(1),
            WM_THEMECHANGED
            | WM_SETTINGCHANGE
            | WM_SYSCOLORCHANGE
            | WM_DWMCOLORIZATIONCOLORCHANGED
            | WM_DWMCOMPOSITIONCHANGED => {
                self.view.refresh_theme();
                return None;
            }
            WM_DPICHANGED if lp != 0 => {
                // SAFETY: WM_DPICHANGED supplies the suggested monitor rectangle.
                let r = unsafe { *(lp as *const RECT) };
                self.view
                    .layout((wp & 0xffff) as u32, Some((r.left, r.top)));
            }
            WM_TIMER => match wp {
                REFRESH => self.view.refresh_status(self),
                SAVE => self.save(),
                RETRY_TRAY => self.install_icon(),
                MOTION => self.view.animate(),
                KEY_LIGHT => self.view.clear_key(),
                AUDITION if self.preview_step.get() != 0 => self.preview_note(),
                ROUTE => {
                    unsafe {
                        KillTimer(hwnd, ROUTE);
                    }
                    if !self.sleeping.get() {
                        self.reconnect();
                    }
                }
                _ => return None,
            },
            TRAY => tray::event(self, wp, lp),
            REOPEN => self.show(),
            ROUTE_CHANGED => unsafe {
                SetTimer(hwnd, ROUTE, 80, None);
            },
            WM_POWERBROADCAST => {
                match wp as u32 {
                    PBT_APMSUSPEND => {
                        self.sleeping.set(true);
                        self.update_input();
                    }
                    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND | PBT_APMRESUMECRITICAL => {
                        self.sleeping.set(false);
                        self.update_input();
                        self.reconnect();
                    }
                    _ => return None,
                }
                return Some(1);
            }
            WM_SYSCOMMAND if wp as u32 & 0xfff0 == SC_MINIMIZE && self.has_icon.get() => {
                self.hide()
            }
            WM_CLOSE => self.hide(),
            WM_QUERYENDSESSION => {
                self.save();
                return Some(1);
            }
            WM_DESTROY => {
                self.save();
                self.watch.replace(None);
                let _ = input::listen(hwnd, false);
                tray::remove(self.hwnd);
                unsafe {
                    PostQuitMessage(0);
                }
            }
            id if id != 0 && id == self.taskbar_created => self.install_icon(),
            _ => return None,
        }
        Some(0)
    }
}

fn message(hwnd: HWND, text: &str, icon: u32) {
    unsafe {
        MessageBoxW(hwnd, wide(text).as_ptr(), w!("Tickeys Redux"), MB_OK | icon);
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    // App is boxed in run_loop and outlives the HWND. Only share &App here:
    // SendMessage, modal dialogs and menus may re-enter this procedure.
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const App;
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        } else if let Some(app) = ptr.as_ref() {
            if let Some(result) = app.handle(msg, wp, lp) {
                return result;
            }
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }
}

struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn run_loop() -> Result<(), String> {
    if std::env::args_os().any(|s| s == "--quit") {
        let hwnd = unsafe { FindWindowW(CLASS, null()) };
        if !hwnd.is_null() {
            unsafe {
                PostMessageW(hwnd, WM_COMMAND, QUIT as usize, 0);
            }
        }
        return Ok(());
    }
    let hidden = std::env::args_os().any(|s| s == "--tray");
    let instance = Instance(unsafe { CreateMutexW(null(), 0, w!(r"Local\TickeysRedux.Desktop")) });
    if instance.0.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if !hidden {
            let hwnd = unsafe { FindWindowW(CLASS, null()) };
            if !hwnd.is_null() {
                unsafe {
                    PostMessageW(hwnd, REOPEN, 0, 0);
                }
            }
        }
        return Ok(());
    }

    let schemes = schemes()?;
    let file = preferences::path().map_err(|e| e.to_string())?;
    let prefs = Preferences::read(&file, &schemes);
    let (audio, worker) = spawn_audio_worker()?;
    let mut engine = Tickeys::new(schemes.clone(), audio);
    engine.set_volume(prefs.volume_percent / 100.0);
    engine.set_pitch(prefs.pitch);
    engine.load_bundled_scheme(&prefs.scheme)?;

    let hwnd = unsafe {
        let module = GetModuleHandleW(null());
        let controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_BAR_CLASSES | ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&controls);
        let class = WNDCLASSW {
            hInstance: module,
            lpfnWndProc: Some(window_proc),
            lpszClassName: CLASS,
            hIcon: LoadIconW(module, 101usize as _),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        CreateWindowExW(
            0,
            CLASS,
            w!("Tickeys Redux"),
            view::STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            500,
            460,
            null_mut(),
            null_mut(),
            module,
            null(),
        )
    };
    if hwnd.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    let lang = Language::system();
    let app = Box::new(App {
        hwnd,
        lang,
        view: view::View::new(hwnd, lang, schemes.len())?,
        schemes,
        model: RefCell::new(Model { prefs, engine }),
        file,
        dirty: Cell::new(false),
        listening: Cell::new(false),
        sleeping: Cell::new(false),
        has_icon: Cell::new(false),
        taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        watch: RefCell::new(None),
        preview_step: Cell::new(0),
    });
    unsafe {
        SetWindowLongPtrW(
            hwnd,
            GWLP_USERDATA,
            std::ptr::from_ref(app.as_ref()) as isize,
        );
    }
    let result = app.setup(hidden).and_then(|_| {
        let mut msg = MSG::default();
        unsafe {
            loop {
                match GetMessageW(&mut msg, null_mut(), 0, 0) {
                    -1 => return Err(std::io::Error::last_os_error().to_string()),
                    0 => return Ok(()),
                    _ => {}
                }
                if !app.view.navigate(&app, &msg) && IsDialogMessageW(hwnd, &msg) == 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
    });
    unsafe {
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
    }
    drop(app);
    worker
        .join()
        .map_err(|_| "Audio worker stopped unexpectedly".to_string())?;
    result
}

pub fn run() {
    if let Err(error) = run_loop() {
        message(null_mut(), &error, MB_ICONERROR);
        std::process::exit(1);
    }
}
