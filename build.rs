use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

fn main() {
    match env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {
            // SMAppService is resolved dynamically. Keep the framework even
            // though no C symbol is referenced or ld may dead-strip it.
            println!("cargo:rustc-link-arg=-Wl,-needed_framework,ServiceManagement");
        }
        Ok("windows") => {
            let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
            bundle_audio(&out);
            windows_resources(&out);
        }
        _ => {}
    }
}

// Generate a static lookup so the portable EXE needs no working directory,
// installer, temporary WAVs or network access.
fn bundle_audio(out: &Path) {
    println!("cargo:rerun-if-changed=assets/data");
    let mut sounds = Vec::new();
    for dir in fs::read_dir("assets/data").unwrap() {
        let dir = dir.unwrap();
        if !dir.file_type().unwrap().is_dir() {
            continue;
        }
        for file in fs::read_dir(dir.path()).unwrap() {
            let file = file.unwrap();
            if file.file_type().unwrap().is_file()
                && file.path().extension().is_some_and(|ext| ext == "wav")
            {
                let scheme = dir.file_name().into_string().unwrap();
                let name = file.file_name().into_string().unwrap();
                let path = format!("/assets/data/{scheme}/{name}");
                sounds.push(format!(
                    "({scheme:?}, {name:?}) => Some(include_bytes!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {path:?}))),"
                ));
            }
        }
    }
    assert!(!sounds.is_empty(), "missing WAVs");
    sounds.sort();
    let arms = sounds.join("\n");
    fs::write(
        out.join("bundled_audio.rs"),
        format!(
            "fn bundled_wav(scheme: &str, name: &str) -> Option<&'static [u8]> {{\n\
         match (scheme, name) {{\n{arms}\n_ => None,\n}}\n}}\n"
        ),
    )
    .unwrap();
}

// Reuse the lossless PNG entries in the existing app icon, without an image
// converter or a second set of artwork to maintain.
fn write_icon(out: &Path) {
    let source = fs::read("assets/tickeys_redux.icns").unwrap();
    let mut pngs = std::collections::BTreeMap::new();
    let mut chunks = &source[8..];
    while !chunks.is_empty() {
        let size = u32::from_be_bytes(chunks[4..8].try_into().unwrap()) as usize;
        let data = &chunks[8..size];
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            let width = u32::from_be_bytes(data[16..20].try_into().unwrap());
            if width <= 256 {
                pngs.insert(width, data);
            }
        }
        chunks = &chunks[size..];
    }
    assert!(!pngs.is_empty(), "missing icon PNGs");
    let mut ico = vec![0, 0, 1, 0, pngs.len() as u8, 0];
    let mut offset = 6 + 16 * pngs.len() as u32;
    for (&width, data) in &pngs {
        ico.extend([width as u8, width as u8, 0, 0, 1, 0, 32, 0]);
        ico.extend((data.len() as u32).to_le_bytes());
        ico.extend(offset.to_le_bytes());
        offset += data.len() as u32;
    }
    for data in pngs.values() {
        ico.extend_from_slice(data);
    }
    fs::write(out.join("tickeys.ico"), ico).unwrap();
}

fn windows_resources(out: &Path) {
    for file in ["tickeys_redux.icns", "windows.rc", "windows.manifest"] {
        println!("cargo:rerun-if-changed=assets/{file}");
    }
    println!("cargo:rerun-if-env-changed=RC");
    println!("cargo:rerun-if-env-changed=TICKEYS_RC_PREPROCESSOR");
    write_icon(out);
    fs::copy("assets/windows.manifest", out.join("windows.manifest")).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let rc = fs::read_to_string("assets/windows.rc")
        .unwrap()
        .replace("@VERSION@", version)
        .replace("@NUMERIC@", &version.replace('.', ","));
    fs::write(out.join("windows.rc"), rc).unwrap();
    let msvc = env::var("CARGO_CFG_TARGET_ENV").unwrap() == "msvc";
    let tool = env::var_os("RC").map(PathBuf::from).unwrap_or_else(|| {
        if msvc {
            windows_sdk_rc()
        } else {
            "windres".into()
        }
    });
    let mut compiler = Command::new(&tool);
    compiler.current_dir(out);
    let artifact = if msvc {
        compiler.args(["/nologo", "/fotickeys.res", "windows.rc"]);
        println!("cargo:rustc-link-arg-bin=tickeys-redux=/MANIFEST:NO");
        "tickeys.res"
    } else {
        if let Ok(cpp) = env::var("TICKEYS_RC_PREPROCESSOR") {
            compiler.arg(format!("--preprocessor={cpp}"));
        }
        compiler.args(["-i", "windows.rc", "-O", "coff", "-o", "tickeys.o"]);
        "tickeys.o"
    };
    let status = compiler
        .status()
        .unwrap_or_else(|e| panic!("Run {tool:?} (set RC to the resource compiler path): {e}"));
    assert!(status.success(), "Windows resource compilation failed");
    println!(
        "cargo:rustc-link-arg-bin=tickeys-redux={}",
        out.join(artifact).display()
    );
}

fn windows_sdk_rc() -> PathBuf {
    if let Some(base) = env::var_os("ProgramFiles(x86)") {
        let kits = PathBuf::from(base).join("Windows Kits/10/bin");
        if let Ok(dirs) = kits.read_dir() {
            if let Some(rc) = dirs
                .flatten()
                .map(|d| d.path().join("x64/rc.exe"))
                .filter(|p| p.is_file())
                .max()
            {
                return rc;
            }
        }
    }
    "rc.exe".into()
}
