use serde::{Deserialize, Serialize};
use std::{
    env, fs, io,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use tickeys_lib::{AudioScheme, normalize_pitch, normalize_volume_percent};
use windows_sys::Win32::{Foundation::*, System::Registry::*};
use windows_sys::core::w;

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(default)]
pub struct Preferences {
    pub scheme: String,
    pub volume_percent: f32,
    pub pitch: f32,
    pub paused: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            scheme: "bubble".into(),
            volume_percent: 50.0,
            pitch: 1.0,
            paused: false,
        }
    }
}

pub fn path() -> io::Result<PathBuf> {
    let dir = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "%LOCALAPPDATA%"))?;
    Ok(dir.join("Tickeys Redux").join("settings.json"))
}

impl Preferences {
    pub fn read(path: &Path, schemes: &[AudioScheme]) -> Self {
        let mut prefs: Self = fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if !schemes.iter().any(|s| s.name == prefs.scheme) {
            prefs.scheme.clone_from(&schemes[0].name);
        }
        prefs.volume_percent = normalize_volume_percent(prefs.volume_percent);
        prefs.pitch = normalize_pitch(prefs.pitch);
        prefs
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        use std::io::Write;
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let bytes = serde_json::to_vec_pretty(self)?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&temp)?;
        let result = file.write_all(&bytes).and_then(|_| file.sync_all());
        drop(file);
        let result = result.and_then(|_| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}

const RUN: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const VALUE: *const u16 = w!("Tickeys Redux");

fn startup_command() -> io::Result<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let mut command = vec![b'"' as u16];
    command.extend(env::current_exe()?.as_os_str().encode_wide());
    command.extend("\" --tray\0".encode_utf16());
    Ok(command)
}

// The check box reflects this copy, not an arbitrary nonempty Run value.
pub fn at_login() -> bool {
    let Ok(expected) = startup_command() else {
        return false;
    };
    let mut buf = vec![0u16; expected.len()];
    let mut bytes = (2 * buf.len()) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            VALUE,
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    result == ERROR_SUCCESS && buf == expected
}

pub fn set_at_login(enabled: bool) -> io::Result<()> {
    let result = if enabled {
        let command = startup_command()?;
        if command.len() > 260 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Startup path exceeds 260 characters",
            ));
        }
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                RUN,
                VALUE,
                REG_SZ,
                command.as_ptr().cast(),
                (command.len() * 2) as u32,
            )
        }
    } else if at_login() {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, VALUE) }
    } else {
        return Ok(());
    };
    if result != ERROR_SUCCESS && !(result == ERROR_FILE_NOT_FOUND && !enabled) {
        return Err(io::Error::from_raw_os_error(result as i32));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_round_trip_and_repair() {
        let file = env::temp_dir().join(format!("tickeys-test-{}.json", std::process::id()));
        let packs = super::super::schemes().unwrap();
        let pref = Preferences {
            scheme: "drum".into(),
            volume_percent: 0.25,
            pitch: 1.75,
            paused: true,
        };
        pref.save(&file).unwrap();
        assert_eq!(Preferences::read(&file, &packs), pref);
        let updated = Preferences {
            scheme: "bad".into(),
            volume_percent: 101.,
            pitch: 0.,
            paused: false,
        };
        updated.save(&file).unwrap();
        let actual = Preferences::read(&file, &packs);
        assert_eq!(actual.scheme, packs[0].name);
        assert_eq!((actual.volume_percent, actual.pitch), (100., 0.25));
        fs::write(&file, b"{").unwrap();
        assert_eq!(Preferences::read(&file, &packs), Preferences::default());
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn startup_quotes_executable_and_selects_tray() {
        let command = String::from_utf16(&startup_command().unwrap()).unwrap();
        assert!(command.starts_with('"') && command.ends_with("\" --tray\0"));
    }
}
