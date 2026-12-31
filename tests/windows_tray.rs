//! Opt-in end-to-end test. The actual EXE runs in the tray. Press four
//! separated keys in the foreground test window. Only counts and audio timing
//! are reported. No key values, typed characters or recordings are saved.
#![cfg(windows)]

#[path = "support/loopback.rs"]
mod loopback;
use loopback::{Loopback, Result, qpc_100ns};
use std::{
    fs,
    process::{Child, Command},
    ptr::{null, null_mut},
    thread::sleep,
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::{HINSTANCE, HWND},
        Graphics::Gdi::{GetStockObject, UpdateWindow, WHITE_BRUSH},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::*,
    },
    core::w,
};

const EXE: &str = env!("CARGO_BIN_EXE_tickeys-redux");
fn tray_window() -> HWND {
    unsafe { FindWindowW(w!("TickeysRedux.Settings"), null()) }
}

fn owns_window(child: &Child) -> bool {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(tray_window(), &mut pid);
    }
    pid == child.id()
}

struct Window(HWND);
impl Drop for Window {
    fn drop(&mut self) {
        unsafe {
            if IsWindow(self.0) != 0 {
                DestroyWindow(self.0);
            }
        }
    }
}
impl Window {
    fn open() -> Result<Self> {
        unsafe {
            let module: HINSTANCE = GetModuleHandleW(null());
            let class = w!("TickeysRedux.Probe");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW),
                hInstance: module,
                lpszClassName: class,
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: GetStockObject(WHITE_BRUSH),
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let win = Self(CreateWindowExW(
                WS_EX_APPWINDOW,
                class,
                w!("Tickeys Redux - Input check"),
                WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                500,
                144,
                null_mut(),
                null_mut(),
                module,
                null(),
            ));
            if win.0.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            CreateWindowExW(
                0,
                w!("Static"),
                w!("Press A, Space, Backspace and Enter, one second apart."),
                WS_CHILD | WS_VISIBLE | 1,
                8,
                22,
                465,
                72,
                win.0,
                null_mut(),
                module,
                null(),
            );
            ShowWindow(win.0, SW_SHOW);
            UpdateWindow(win.0);
            Ok(win)
        }
    }
}

fn check_keys(child: &mut Child, profile: &std::path::Path) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !owns_window(child) {
        if Instant::now() >= deadline || child.try_wait()?.is_some() {
            return Err("No tray window for the test instance".into());
        }
        sleep(Duration::from_millis(25));
    }
    let second = Command::new(EXE)
        .arg("--tray")
        .env("LOCALAPPDATA", profile)
        .status()?;
    if !second.success()
        || child.try_wait()?.is_some()
        || unsafe { IsWindowVisible(tray_window()) } != 0
    {
        return Err("Expected a single, hidden Tickeys instance".into());
    }
    let probe = Loopback::open()?;
    let win = Window::open()?;
    let mut msg = MSG::default();
    let mut matched = 0;
    let mut pending = None;
    let mut last = Instant::now() - Duration::from_secs(1);
    let deadline = Instant::now() + Duration::from_secs(90);
    // The prompt window has no edit control. Measure from delivery to this
    // independent foreground window, not physical keyboard switch closure.
    while Instant::now() < deadline && unsafe { IsWindow(win.0) } != 0 {
        while unsafe { PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if msg.hwnd == win.0 && msg.message == WM_KEYDOWN && msg.lParam & (1 << 30) == 0 {
                if last.elapsed() < Duration::from_millis(600) {
                    return Err("Leave one second between test keys".into());
                }
                last = Instant::now();
                pending = Some(qpc_100ns());
            }
            unsafe {
                DispatchMessageW(&msg);
            }
        }
        let (peak, stamp) = probe.peak()?;
        if let Some(start) = pending {
            if last.elapsed() >= Duration::from_millis(450) {
                return Err("No output following the foreground key".into());
            }
            if let Some(t) = stamp.filter(|&t| peak > 8 && t >= start) {
                matched += 1;
                pending = None;
                println!(
                    "Sound {matched}/4: {:.2} ms, PCM16 peak {peak}",
                    (t - start) as f64 / 10000.
                );
                let title: Vec<_> = format!("Tickeys Redux - Input check  ({matched}/4)\0")
                    .encode_utf16()
                    .collect();
                unsafe {
                    SetWindowTextW(win.0, title.as_ptr());
                }
                if matched == 4 {
                    sleep(Duration::from_millis(300));
                    return Ok(());
                }
            }
        }
        sleep(Duration::from_millis(1));
    }
    Err("Input check closed or timed out".into())
}

fn stop(child: &mut Child) -> Result<()> {
    if child.try_wait()?.is_none() && owns_window(child) {
        Command::new(EXE).arg("--quit").status()?;
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while child.try_wait()?.is_none() {
        if Instant::now() > deadline {
            child.kill()?;
            child.wait()?;
            return Err("Test instance failed to exit".into());
        }
        sleep(Duration::from_millis(20));
    }
    if !child.wait()?.success() {
        return Err("Test instance exited abnormally".into());
    }
    Ok(())
}

#[test]
#[ignore = "Interactive Windows 11 test with four foreground key presses and process loopback"]
fn tray_input() -> Result<()> {
    if !tray_window().is_null() {
        return Err("Quit the existing Tickeys instance first".into());
    }
    let dir = std::env::temp_dir().join(format!("tickeys-live-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let prefs = dir.join("Tickeys Redux");
    let settings = prefs.join("settings.json");
    let result = (|| {
        fs::create_dir(&prefs)?;
        fs::write(
            &settings,
            r#"{"scheme":"Cherry_G80_3494","volume_percent":10}"#,
        )?;
        let mut child = Command::new(EXE)
            .env("LOCALAPPDATA", &dir)
            .arg("--tray")
            .spawn()?;
        let result = check_keys(&mut child, &dir);
        stop(&mut child)?;
        result
    })();
    if settings.exists() {
        fs::remove_file(settings)?;
    }
    if prefs.exists() {
        fs::remove_dir(prefs)?;
    }
    fs::remove_dir(dir)?;
    result
}
