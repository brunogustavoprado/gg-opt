use crate::registry::{read_value, RegHive, RegValue};
use crate::{from_wide_slice, to_wide_null, Result, Win32Error};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum GamePlatform {
    Steam,
    Epic,
    Xbox,
    Riot,
    Gog,
    Ubisoft,
    Custom,
}

impl GamePlatform {
    pub fn label(self) -> &'static str {
        match self {
            GamePlatform::Steam => "STEAM",
            GamePlatform::Epic => "EPIC GAMES",
            GamePlatform::Xbox => "XBOX / PASS",
            GamePlatform::Riot => "RIOT GAMES",
            GamePlatform::Gog => "GOG GALAXY",
            GamePlatform::Ubisoft => "UBISOFT",
            GamePlatform::Custom => "CUSTOM",
        }
    }

    pub fn color_rgb(self) -> (u8, u8, u8) {
        match self {
            GamePlatform::Steam => (94, 114, 255),   // Cobalt
            GamePlatform::Epic => (220, 224, 232),   // Silver-White
            GamePlatform::Xbox => (45, 212, 160),    // Mint Emerald
            GamePlatform::Riot => (255, 90, 95),     // Coral Red
            GamePlatform::Gog => (168, 108, 255),    // Purple
            GamePlatform::Ubisoft => (92, 168, 255), // Sky Blue
            GamePlatform::Custom => (245, 176, 65),  // Amber
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedGame {
    pub id: String,
    pub title: String,
    pub platform: GamePlatform,
    pub install_dir: String,
    pub exe_name: Option<String>,
    pub launch_uri: String,
    pub cover_path: Option<String>,
    pub size_bytes: u64,
}

pub fn format_game_size(bytes: u64) -> String {
    if bytes == 0 {
        return "Tamanho n/d".to_string();
    }
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1.0 {
        format!("{gb:.1} GB")
    } else {
        let mb = bytes as f64 / (1024.0 * 1024.0);
        format!("{mb:.0} MB")
    }
}

pub fn custom_games_path() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("GG-OPT").join("custom_games.json")
}

pub fn load_custom_games() -> Vec<DetectedGame> {
    let path = custom_games_path();
    match std::fs::read_to_string(path) {
        Ok(s) => serde_json::from_str(&s).unwrap_or_default(),
        Err(_) => Vec::new(),
    }
}

pub fn save_custom_games(games: &[DetectedGame]) -> std::io::Result<()> {
    let path = custom_games_path();
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p)?;
    }
    let json = serde_json::to_string_pretty(games)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    std::fs::write(path, json)
}

pub fn add_custom_game(title: &str, exe_path: &str) -> std::io::Result<Vec<DetectedGame>> {
    let clean_title = title.trim();
    let clean_exe = exe_path.trim().trim_matches('"');
    let p = Path::new(clean_exe);
    let exe_name = p.file_name().and_then(|n| n.to_str()).map(String::from);
    let install_dir = p
        .parent()
        .map(|d| d.to_string_lossy().to_string())
        .unwrap_or_default();

    let mut list = load_custom_games();
    let resolved_title = if clean_title.is_empty() {
        exe_name.clone().unwrap_or_else(|| "Custom Game".into())
    } else {
        clean_title.to_string()
    };
    let entry = DetectedGame {
        id: format!("custom:{}", resolved_title.to_lowercase()),
        title: resolved_title,
        platform: GamePlatform::Custom,
        install_dir,
        exe_name,
        launch_uri: clean_exe.to_string(),
        cover_path: None,
        size_bytes: 0,
    };
    list.retain(|g| g.id != entry.id);
    list.push(entry);
    save_custom_games(&list)?;
    Ok(list)
}

pub fn scan_installed_games() -> Vec<DetectedGame> {
    let mut found = Vec::new();
    found.extend(scan_steam_games());
    found.extend(scan_epic_games());
    found.extend(scan_xbox_games());
    found.extend(scan_riot_games());
    found.extend(scan_gog_games());
    found.extend(scan_ubisoft_games());
    found.extend(load_custom_games());

    let mut seen: HashSet<(GamePlatform, String)> = HashSet::new();
    found.retain(|g| {
        let key = (g.platform, g.title.trim().to_lowercase());
        !g.title.trim().is_empty() && seen.insert(key)
    });
    found.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    found
}

// ---------------------------------------------------------------------------
// Steam
// ---------------------------------------------------------------------------

pub fn parse_steam_library_paths(vdf_content: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for line in vdf_content.lines() {
        let tokens = extract_quoted_tokens(line);
        if tokens.len() >= 2 && tokens[0].eq_ignore_ascii_case("path") {
            let unescaped = tokens[1].replace("\\\\", "\\");
            if !unescaped.trim().is_empty() {
                paths.push(PathBuf::from(unescaped));
            }
        }
    }
    paths
}

pub fn parse_steam_acf(
    acf_content: &str,
    steamapps_dir: &Path,
    root_steam_dir: &Path,
) -> Option<DetectedGame> {
    let mut appid: Option<String> = None;
    let mut name: Option<String> = None;
    let mut installdir: Option<String> = None;
    let mut size_bytes: u64 = 0;

    for line in acf_content.lines() {
        let tokens = extract_quoted_tokens(line);
        if tokens.len() >= 2 {
            let k = tokens[0].as_str();
            let v = &tokens[1];
            if k.eq_ignore_ascii_case("appid") {
                appid = Some(v.clone());
            } else if k.eq_ignore_ascii_case("name") {
                name = Some(v.clone());
            } else if k.eq_ignore_ascii_case("installdir") {
                installdir = Some(v.clone());
            } else if k.eq_ignore_ascii_case("SizeOnDisk") {
                size_bytes = v.parse::<u64>().unwrap_or(0);
            }
        }
    }

    let appid = appid?;
    let title = name?.trim().to_string();
    // Skip Steamworks Common Redistributables & empty names
    if appid == "228980" || title.is_empty() {
        return None;
    }

    let install_path = installdir
        .map(|d| steamapps_dir.join("common").join(d))
        .unwrap_or_default();
    let exe_name = if install_path.exists() {
        find_primary_exe(&install_path)
    } else {
        None
    };

    let cover_path = find_steam_cover(root_steam_dir, &appid);

    Some(DetectedGame {
        id: format!("steam:{appid}"),
        title,
        platform: GamePlatform::Steam,
        install_dir: install_path.to_string_lossy().to_string(),
        exe_name,
        launch_uri: format!("steam://rungameid/{appid}"),
        cover_path,
        size_bytes,
    })
}

fn find_steam_cover(root_steam: &Path, appid: &str) -> Option<String> {
    let cache = root_steam.join("appcache").join("librarycache");
    let candidates = [
        cache.join(format!("{appid}_library_600x900.jpg")),
        cache.join(appid).join("library_600x900.jpg"),
        cache.join(format!("{appid}_library_capsule.jpg")),
        cache.join(appid).join("library_capsule.jpg"),
        cache.join(format!("{appid}_header.jpg")),
        cache.join(appid).join("header.jpg"),
    ];
    for p in candidates {
        if p.exists() {
            return Some(p.to_string_lossy().to_string());
        }
    }
    None
}

fn scan_steam_games() -> Vec<DetectedGame> {
    let steam_root = read_value(RegHive::Hkcu, r"Software\Valve\Steam", "SteamPath")
        .ok()
        .flatten()
        .or_else(|| {
            read_value(
                RegHive::Hklm,
                r"SOFTWARE\WOW6432Node\Valve\Steam",
                "InstallPath",
            )
            .ok()
            .flatten()
        });

    let Some(RegValue::Sz(root_str)) = steam_root else {
        return Vec::new();
    };
    let root_path = PathBuf::from(root_str.replace('/', "\\"));
    let mut libs = vec![root_path.clone()];

    let vdf_path = root_path.join("steamapps").join("libraryfolders.vdf");
    if let Ok(vdf) = std::fs::read_to_string(&vdf_path) {
        for p in parse_steam_library_paths(&vdf) {
            if !libs.contains(&p) {
                libs.push(p);
            }
        }
    }

    let mut out = Vec::new();
    for lib in libs {
        let steamapps = lib.join("steamapps");
        if let Ok(entries) = std::fs::read_dir(&steamapps) {
            for ent in entries.flatten() {
                let path = ent.path();
                let fname = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_lowercase();
                if fname.starts_with("appmanifest_") && fname.ends_with(".acf") {
                    if let Ok(content) = std::fs::read_to_string(&path) {
                        if let Some(g) = parse_steam_acf(&content, &steamapps, &root_path) {
                            out.push(g);
                        }
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Epic Games
// ---------------------------------------------------------------------------

pub fn parse_epic_item(json_str: &str) -> Option<DetectedGame> {
    let val: serde_json::Value = serde_json::from_str(json_str).ok()?;
    if val
        .get("bIsIncompleteInstall")
        .and_then(|v| v.as_bool())
        == Some(true)
    {
        return None;
    }
    let title = val.get("DisplayName")?.as_str()?.trim().to_string();
    let install_dir = val
        .get("InstallLocation")
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let app_name = val
        .get("AppName")
        .and_then(|v| v.as_str())
        .unwrap_or(&title);
    if let Some(main_app) = val.get("MainGameAppName").and_then(|v| v.as_str()) {
        if !main_app.trim().is_empty() && !main_app.eq_ignore_ascii_case(app_name) {
            return None;
        }
    }
    let raw_launch = val
        .get("LaunchExecutable")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim();
    if raw_launch.is_empty() {
        return None;
    }
    let ns = val
        .get("CatalogNamespace")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let item_id = val
        .get("CatalogItemId")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    let launch_exe = Path::new(raw_launch)
        .file_name()
        .and_then(|n| n.to_str())
        .map(String::from);
    let size_bytes = val.get("InstallSize").and_then(|v| v.as_u64()).unwrap_or(0);

    let launch_uri = if !ns.is_empty() && !item_id.is_empty() {
        format!("com.epicgames.launcher://apps/{ns}%3A{item_id}%3A{app_name}?action=launch&silent=true")
    } else {
        format!("com.epicgames.launcher://apps/{app_name}?action=launch&silent=true")
    };

    Some(DetectedGame {
        id: format!("epic:{app_name}"),
        title,
        platform: GamePlatform::Epic,
        install_dir,
        exe_name: launch_exe,
        launch_uri,
        cover_path: None,
        size_bytes,
    })
}

fn scan_epic_games() -> Vec<DetectedGame> {
    let manifests = Path::new(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests");
    let Ok(entries) = std::fs::read_dir(manifests) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for ent in entries.flatten() {
        let p = ent.path();
        if p.extension().and_then(|e| e.to_str()) == Some("item") {
            if let Ok(text) = std::fs::read_to_string(&p) {
                if let Some(g) = parse_epic_item(&text) {
                    out.push(g);
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Xbox / Game Pass
// ---------------------------------------------------------------------------

pub fn parse_xbox_config(xml_str: &str, content_dir: &Path) -> Option<DetectedGame> {
    let title = extract_xml_attr(xml_str, "DefaultDisplayName")
        .or_else(|| extract_xml_attr(xml_str, "DisplayName"))?;
    let clean_title = title.trim().to_string();
    if clean_title.is_empty() || clean_title.starts_with("ms-resource:") {
        return None;
    }

    let exe_rel = extract_xml_tag_attr(xml_str, "Executable", "Name");
    let exe_name = exe_rel
        .as_deref()
        .and_then(|r| Path::new(r).file_name())
        .and_then(|n| n.to_str())
        .map(String::from);

    let logo_rel = extract_xml_attr(xml_str, "Square480x480Logo")
        .or_else(|| extract_xml_attr(xml_str, "SplashScreenImage"))
        .or_else(|| extract_xml_attr(xml_str, "Square150x150Logo"));
    let cover_path = logo_rel.and_then(|rel| {
        let p = content_dir.join(rel.replace('/', "\\"));
        if p.exists() {
            Some(p.to_string_lossy().to_string())
        } else {
            None
        }
    });

    let launch_uri = exe_rel
        .as_deref()
        .map(|rel| content_dir.join(rel).to_string_lossy().to_string())
        .unwrap_or_else(|| content_dir.to_string_lossy().to_string());

    Some(DetectedGame {
        id: format!("xbox:{}", clean_title.to_lowercase()),
        title: clean_title,
        platform: GamePlatform::Xbox,
        install_dir: content_dir.to_string_lossy().to_string(),
        exe_name,
        launch_uri,
        cover_path,
        size_bytes: 0,
    })
}

fn scan_xbox_games() -> Vec<DetectedGame> {
    let mut out = Vec::new();
    for drive in ["C", "D", "E", "F"] {
        let root = PathBuf::from(format!(r"{drive}:\XboxGames"));
        let Ok(dirs) = std::fs::read_dir(&root) else {
            continue;
        };
        for dir in dirs.flatten() {
            let content = dir.path().join("Content");
            let cfg = content.join("MicrosoftGame.config");
            if cfg.exists() {
                if let Ok(xml) = std::fs::read_to_string(&cfg) {
                    if let Some(g) = parse_xbox_config(&xml, &content) {
                        out.push(g);
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Riot, GOG & Ubisoft
// ---------------------------------------------------------------------------

fn scan_riot_games() -> Vec<DetectedGame> {
    let mut out = Vec::new();
    let riot_json = Path::new(r"C:\ProgramData\Riot Games\RiotClientInstalls.json");
    let client_exe = std::fs::read_to_string(riot_json)
        .ok()
        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        .and_then(|v| {
            v.get("rc_live")
                .or_else(|| v.get("rc_default"))
                .and_then(|x| x.as_str())
                .map(String::from)
        });

    let candidates = [
        ("VALORANT", "valorant", "VALORANT-Win64-Shipping.exe"),
        ("League of Legends", "league_of_legends", "League of Legends.exe"),
    ];
    for drive in ["C", "D", "E"] {
        for (folder, product, exe_name) in candidates {
            let install = PathBuf::from(format!(r"{drive}:\Riot Games\{folder}"));
            if install.exists() {
                let launch = if let Some(ref rc) = client_exe {
                    format!("\"{rc}\" --launch-product={product} --launch-patchline=live")
                } else {
                    install.join(exe_name).to_string_lossy().to_string()
                };
                out.push(DetectedGame {
                    id: format!("riot:{product}"),
                    title: folder.to_string(),
                    platform: GamePlatform::Riot,
                    install_dir: install.to_string_lossy().to_string(),
                    exe_name: Some(exe_name.to_string()),
                    launch_uri: launch,
                    cover_path: None,
                    size_bytes: 0,
                });
            }
        }
    }
    out
}

fn scan_gog_games() -> Vec<DetectedGame> {
    let mut out = Vec::new();
    for key in list_reg_subkeys(RegHive::Hklm, r"SOFTWARE\WOW6432Node\GOG.com\Games") {
        let sub = format!(r"SOFTWARE\WOW6432Node\GOG.com\Games\{key}");
        let name = match read_value(RegHive::Hklm, &sub, "gameName") {
            Ok(Some(RegValue::Sz(s))) if !s.trim().is_empty() => s,
            _ => continue,
        };
        let path = match read_value(RegHive::Hklm, &sub, "path") {
            Ok(Some(RegValue::Sz(s))) => s,
            _ => String::new(),
        };
        let exe_path = match read_value(RegHive::Hklm, &sub, "exe") {
            Ok(Some(RegValue::Sz(s))) => s,
            _ => String::new(),
        };
        let exe_name = Path::new(&exe_path)
            .file_name()
            .and_then(|n| n.to_str())
            .map(String::from);
        out.push(DetectedGame {
            id: format!("gog:{key}"),
            title: name,
            platform: GamePlatform::Gog,
            install_dir: path,
            exe_name,
            launch_uri: exe_path,
            cover_path: None,
            size_bytes: 0,
        });
    }
    out
}

fn scan_ubisoft_games() -> Vec<DetectedGame> {
    let mut out = Vec::new();
    for key in list_reg_subkeys(RegHive::Hklm, r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs") {
        let sub = format!(r"SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs\{key}");
        let dir = match read_value(RegHive::Hklm, &sub, "InstallDir") {
            Ok(Some(RegValue::Sz(s))) if !s.trim().is_empty() => s,
            _ => continue,
        };
        let p = Path::new(dir.trim_end_matches(['\\', '/']));
        let title = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&key)
            .to_string();
        let exe_name = if p.exists() { find_primary_exe(p) } else { None };
        out.push(DetectedGame {
            id: format!("uplay:{key}"),
            title,
            platform: GamePlatform::Ubisoft,
            install_dir: dir,
            exe_name,
            launch_uri: format!("uplay://launch/{key}/0"),
            cover_path: None,
            size_bytes: 0,
        });
    }
    out
}

// ---------------------------------------------------------------------------
// Launch & OS Helpers
// ---------------------------------------------------------------------------

pub fn launch_game(game: &DetectedGame) -> Result<()> {
    #[cfg(windows)]
    {
        use std::process::Command;

        let uri = game.launch_uri.trim();
        if uri.starts_with("steam://")
            || uri.starts_with("com.epicgames.launcher://")
            || uri.starts_with("uplay://")
        {
            use std::ffi::c_void;
            use std::sync::OnceLock;
            use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
            type ShellExecFn = unsafe extern "system" fn(
                *mut c_void,
                *const u16,
                *const u16,
                *const u16,
                *const u16,
                i32,
            ) -> isize;
            static SHELL_EXEC: OnceLock<Option<ShellExecFn>> = OnceLock::new();
            let exec_fn = unsafe {
                *SHELL_EXEC.get_or_init(|| {
                    let dll = crate::to_wide_null("shell32.dll");
                    let h = LoadLibraryW(dll.as_ptr());
                    if h.is_null() {
                        None
                    } else {
                        GetProcAddress(h, b"ShellExecuteW\0".as_ptr())
                            .map(|p| std::mem::transmute_copy(&p))
                    }
                })
            };
            if let Some(shell_exec) = exec_fn {
                let verb = crate::to_wide_null("open");
                let file = crate::to_wide_null(uri);
                let rc = unsafe {
                    shell_exec(
                        std::ptr::null_mut(),
                        verb.as_ptr(),
                        file.as_ptr(),
                        std::ptr::null(),
                        std::ptr::null(),
                        1,
                    )
                };
                if rc <= 32 {
                    return Err(Win32Error::Command {
                        program: "ShellExecuteW".into(),
                        message: format!("Falha ao abrir URI do launcher (código {rc})."),
                    });
                }
                return Ok(());
            }
            return Err(Win32Error::Command {
                program: "ShellExecuteW".into(),
                message: "shell32.dll!ShellExecuteW indisponível".into(),
            });
        }

        if uri.starts_with('"') && uri.contains("--launch-product=") {
            // Riot Client invocation
            if let Some(end_q) = uri[1..].find('"') {
                let prog = &uri[1..=end_q];
                let rest: Vec<&str> = uri[end_q + 2..].split_whitespace().collect();
                Command::new(prog)
                    .args(rest)
                    .spawn()
                    .map_err(|e| Win32Error::Command {
                        program: prog.into(),
                        message: e.to_string(),
                    })?;
                return Ok(());
            }
        }

        let target = if !uri.is_empty() && Path::new(uri).is_file() {
            PathBuf::from(uri)
        } else if let Some(ref exe) = game.exe_name {
            Path::new(&game.install_dir).join(exe)
        } else {
            return Err(Win32Error::InvalidInput(format!(
                "Executável não encontrado para {}",
                game.title
            )));
        };

        let mut cmd = Command::new(&target);
        if !game.install_dir.is_empty() && Path::new(&game.install_dir).exists() {
            cmd.current_dir(&game.install_dir);
        }
        cmd.spawn().map_err(|e| Win32Error::Command {
            program: target.to_string_lossy().to_string(),
            message: e.to_string(),
        })?;
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = game;
        Ok(())
    }
}

pub fn open_install_folder(path: &str) {
    #[cfg(windows)]
    {
        if !path.is_empty() {
            let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
    }
}

// ---------------------------------------------------------------------------
// Native Windows Cover Image Decoder (GDI+ gdiplus.dll, zero external crates)
// ---------------------------------------------------------------------------

pub fn decode_cover_rgba(path: &str, max_w: u32, max_h: u32) -> Option<(usize, usize, Vec<u8>)> {
    #[cfg(windows)]
    unsafe {
        use std::ffi::c_void;
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

        #[repr(C)]
        struct GdiplusStartupInput {
            version: u32,
            debug_callback: usize,
            suppress_bg_thread: i32,
            suppress_external_codecs: i32,
        }

        #[repr(C)]
        struct RectI {
            x: i32,
            y: i32,
            width: i32,
            height: i32,
        }

        #[repr(C)]
        struct BitmapData {
            width: u32,
            height: u32,
            stride: i32,
            pixel_format: i32,
            scan0: *mut u8,
            reserved: usize,
        }

        let wide_dll = to_wide_null("gdiplus.dll");
        let hmod = LoadLibraryW(wide_dll.as_ptr());
        if hmod.is_null() {
            return None;
        }

        macro_rules! load_fn {
            ($name:expr, $ty:ty) => {{
                match GetProcAddress(hmod, $name.as_ptr()) {
                    Some(p) => Some(std::mem::transmute_copy::<_, $ty>(&p)),
                    None => None,
                }
            }};
        }

        let startup: unsafe extern "system" fn(*mut usize, *const GdiplusStartupInput, *mut c_void) -> i32 =
            match load_fn!(b"GdiplusStartup\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };
        let shutdown: unsafe extern "system" fn(usize) = match load_fn!(b"GdiplusShutdown\0", _) {
            Some(f) => f,
            None => {
                FreeLibrary(hmod);
                return None;
            }
        };
        let create_from_file: unsafe extern "system" fn(*const u16, *mut *mut c_void) -> i32 =
            match load_fn!(b"GdipCreateBitmapFromFile\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };
        let get_width: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
            match load_fn!(b"GdipGetImageWidth\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };
        let get_height: unsafe extern "system" fn(*mut c_void, *mut u32) -> i32 =
            match load_fn!(b"GdipGetImageHeight\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };
        let create_scan0: unsafe extern "system" fn(i32, i32, i32, i32, *mut u8, *mut *mut c_void) -> i32 =
            match load_fn!(b"GdipCreateBitmapFromScan0\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };
        let get_gfx: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32 =
            match load_fn!(b"GdipGetImageGraphicsContext\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };
        let draw_rect_i: unsafe extern "system" fn(*mut c_void, *mut c_void, i32, i32, i32, i32) -> i32 =
            match load_fn!(b"GdipDrawImageRectI\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };
        let set_interp: Option<unsafe extern "system" fn(*mut c_void, i32) -> i32> =
            load_fn!(b"GdipSetInterpolationMode\0", _);
        let lock_bits: unsafe extern "system" fn(*mut c_void, *const RectI, u32, i32, *mut BitmapData) -> i32 =
            match load_fn!(b"GdipBitmapLockBits\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };
        let unlock_bits: unsafe extern "system" fn(*mut c_void, *mut BitmapData) -> i32 =
            match load_fn!(b"GdipBitmapUnlockBits\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };
        let delete_gfx: unsafe extern "system" fn(*mut c_void) -> i32 =
            match load_fn!(b"GdipDeleteGraphics\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };
        let dispose_img: unsafe extern "system" fn(*mut c_void) -> i32 =
            match load_fn!(b"GdipDisposeImage\0", _) {
                Some(f) => f,
                None => {
                    FreeLibrary(hmod);
                    return None;
                }
            };

        let mut token = 0usize;
        let input = GdiplusStartupInput {
            version: 1,
            debug_callback: 0,
            suppress_bg_thread: 0,
            suppress_external_codecs: 0,
        };
        if startup(&mut token, &input, std::ptr::null_mut()) != 0 {
            FreeLibrary(hmod);
            return None;
        }

        let wide_file = to_wide_null(path);
        let mut src_img: *mut c_void = std::ptr::null_mut();
        let mut result: Option<(usize, usize, Vec<u8>)> = None;

        if create_from_file(wide_file.as_ptr(), &mut src_img) == 0 && !src_img.is_null() {
            let (mut sw, mut sh) = (0u32, 0u32);
            if get_width(src_img, &mut sw) == 0 && get_height(src_img, &mut sh) == 0 && sw > 0 && sh > 0 {
                let scale = (max_w as f32 / sw as f32).min(max_h as f32 / sh as f32).min(1.0);
                let dw = ((sw as f32 * scale).round() as u32).max(1);
                let dh = ((sh as f32 * scale).round() as u32).max(1);

                const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;
                let mut dst_img: *mut c_void = std::ptr::null_mut();
                if create_scan0(
                    dw as i32,
                    dh as i32,
                    0,
                    PIXEL_FORMAT_32BPP_ARGB,
                    std::ptr::null_mut(),
                    &mut dst_img,
                ) == 0
                    && !dst_img.is_null()
                {
                    let mut gfx: *mut c_void = std::ptr::null_mut();
                    if get_gfx(dst_img, &mut gfx) == 0 && !gfx.is_null() {
                        if let Some(f) = set_interp {
                            let _ = f(gfx, 7); // HighQualityBicubic
                        }
                        if draw_rect_i(gfx, src_img, 0, 0, dw as i32, dh as i32) == 0 {
                            let r = RectI {
                                x: 0,
                                y: 0,
                                width: dw as i32,
                                height: dh as i32,
                            };
                            let mut bd = BitmapData {
                                width: 0,
                                height: 0,
                                stride: 0,
                                pixel_format: 0,
                                scan0: std::ptr::null_mut(),
                                reserved: 0,
                            };
                            if lock_bits(dst_img, &r, 1, PIXEL_FORMAT_32BPP_ARGB, &mut bd) == 0
                                && !bd.scan0.is_null()
                            {
                                let w = dw as usize;
                                let h = dh as usize;
                                let mut rgba = vec![0u8; w * h * 4];
                                for y in 0..h {
                                    let row_ptr = bd.scan0.offset(y as isize * bd.stride as isize);
                                    for x in 0..w {
                                        let px = row_ptr.add(x * 4);
                                        let b = *px;
                                        let g = *px.add(1);
                                        let r_ch = *px.add(2);
                                        let a = *px.add(3);
                                        let dst_i = (y * w + x) * 4;
                                        rgba[dst_i] = r_ch;
                                        rgba[dst_i + 1] = g;
                                        rgba[dst_i + 2] = b;
                                        rgba[dst_i + 3] = a;
                                    }
                                }
                                result = Some((w, h, rgba));
                                unlock_bits(dst_img, &mut bd);
                            }
                        }
                        delete_gfx(gfx);
                    }
                    dispose_img(dst_img);
                }
            }
            dispose_img(src_img);
        }

        shutdown(token);
        FreeLibrary(hmod);
        result
    }
    #[cfg(not(windows))]
    {
        let _ = (path, max_w, max_h);
        None
    }
}

// ---------------------------------------------------------------------------
// Text / Registry Utilities
// ---------------------------------------------------------------------------

fn extract_quoted_tokens(line: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut escape = false;

    for ch in line.chars() {
        if escape {
            cur.push(ch);
            escape = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            cur.push(ch);
            escape = true;
            continue;
        }
        if ch == '"' {
            if in_quotes {
                tokens.push(std::mem::take(&mut cur));
                in_quotes = false;
            } else {
                in_quotes = true;
            }
        } else if in_quotes {
            cur.push(ch);
        }
    }
    tokens
}

fn extract_xml_attr(xml: &str, attr: &str) -> Option<String> {
    let pat = format!("{attr}=\"");
    let idx = xml.find(&pat)?;
    let start = idx + pat.len();
    let end = xml[start..].find('"')?;
    Some(xml[start..start + end].to_string())
}

fn extract_xml_tag_attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let tag_pat = format!("<{tag} ");
    let t_idx = xml.find(&tag_pat)?;
    let tag_end = xml[t_idx..].find('>')?;
    extract_xml_attr(&xml[t_idx..t_idx + tag_end], attr)
}

fn find_primary_exe(dir: &Path) -> Option<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return None;
    };
    let mut candidates: Vec<(u64, String)> = Vec::new();
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_file() {
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                let low = name.to_lowercase();
                if low.ends_with(".exe")
                    && !low.contains("unins")
                    && !low.contains("crash")
                    && !low.contains("setup")
                    && !low.contains("redist")
                    && !low.contains("launcher")
                {
                    let size = ent.metadata().map(|m| m.len()).unwrap_or(0);
                    candidates.push((size, name.to_string()));
                }
            }
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0));
    candidates.into_iter().next().map(|(_, n)| n)
}

fn list_reg_subkeys(hive: RegHive, path: &str) -> Vec<String> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER,
            HKEY_LOCAL_MACHINE, KEY_ENUMERATE_SUB_KEYS, KEY_WOW64_64KEY,
        };
        let hroot = match hive {
            RegHive::Hklm => HKEY_LOCAL_MACHINE,
            RegHive::Hkcu => HKEY_CURRENT_USER,
            RegHive::Hkcr => HKEY_CLASSES_ROOT,
        };
        let sub_w = to_wide_null(path);
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(
            hroot,
            sub_w.as_ptr(),
            0,
            KEY_ENUMERATE_SUB_KEYS | KEY_WOW64_64KEY,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut idx = 0u32;
        loop {
            let mut buf = [0u16; 260];
            let mut len = buf.len() as u32;
            let rc = RegEnumKeyExW(
                hkey,
                idx,
                buf.as_mut_ptr(),
                &mut len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if rc != ERROR_SUCCESS {
                break;
            }
            out.push(from_wide_slice(&buf[..len as usize]));
            idx += 1;
        }
        RegCloseKey(hkey);
        out
    }
    #[cfg(not(windows))]
    {
        let _ = (hive, path);
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_steam_vdf_and_acf_manifest() {
        let vdf = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
	}
}
"#;
        let libs = parse_steam_library_paths(vdf);
        assert_eq!(libs.len(), 2);
        assert_eq!(libs[1], PathBuf::from(r"D:\SteamLibrary"));

        let acf = r#"
"AppState"
{
	"appid"		"730"
	"name"		"Counter-Strike 2"
	"installdir"		"Counter-Strike Global Offensive"
	"SizeOnDisk"		"38654705664"
}
"#;
        let game = parse_steam_acf(acf, Path::new(r"D:\SteamLibrary\steamapps"), Path::new(r"C:\Steam"))
            .expect("steam game");
        assert_eq!(game.id, "steam:730");
        assert_eq!(game.title, "Counter-Strike 2");
        assert_eq!(game.launch_uri, "steam://rungameid/730");
        assert_eq!(game.size_bytes, 38654705664);

        let redist = r#"
"AppState"
{
	"appid"		"228980"
	"name"		"Steamworks Common Redistributables"
}
"#;
        assert!(parse_steam_acf(redist, Path::new(r"D:\Steam\steamapps"), Path::new(r"D:\Steam")).is_none());
    }

    #[test]
    fn parse_epic_item_manifest() {
        let json = r#"{
            "DisplayName": "Fortnite",
            "InstallLocation": "C:\\Games\\Fortnite",
            "LaunchExecutable": "FortniteGame/Binaries/Win64/FortniteClient-Win64-Shipping.exe",
            "AppName": "Fortnite",
            "CatalogNamespace": "fn",
            "CatalogItemId": "4fe75bbc5a674f4f9b356b5c9036703f",
            "InstallSize": 64424509440
        }"#;
        let game = parse_epic_item(json).expect("epic game");
        assert_eq!(game.title, "Fortnite");
        assert_eq!(game.platform, GamePlatform::Epic);
        assert_eq!(
            game.exe_name.as_deref(),
            Some("FortniteClient-Win64-Shipping.exe")
        );
        assert!(game.launch_uri.contains("com.epicgames.launcher://apps/fn%3A"));
        assert_eq!(game.size_bytes, 64424509440);
    }

    #[test]
    fn parse_xbox_microsoft_game_config() {
        let xml = r#"<Game configVersion="1">
  <ShellVisuals DefaultDisplayName="Forza Horizon 5" Square480x480Logo="Assets\Logo480.png" />
  <ExecutableList>
    <Executable Name="ForzaHorizon5.exe" Id="Game" />
  </ExecutableList>
</Game>"#;
        let game = parse_xbox_config(xml, Path::new(r"C:\XboxGames\FH5\Content")).expect("xbox game");
        assert_eq!(game.title, "Forza Horizon 5");
        assert_eq!(game.platform, GamePlatform::Xbox);
        assert_eq!(game.exe_name.as_deref(), Some("ForzaHorizon5.exe"));
    }
}
