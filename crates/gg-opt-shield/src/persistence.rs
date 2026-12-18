use crate::analyzer::check_authenticode;
use crate::types::{PersistenceEntry, PersistenceKind};
use gg_opt_win32::registry::{delete_value, enum_subkeys, read_value, write_value, RegHive, RegValue};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const RUN_LOCATIONS: &[(RegHive, &str)] = &[
    (
        RegHive::Hkcu,
        r"Software\Microsoft\Windows\CurrentVersion\Run",
    ),
    (
        RegHive::Hkcu,
        r"Software\Microsoft\Windows\CurrentVersion\RunOnce",
    ),
    (
        RegHive::Hkcu,
        r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer\Run",
    ),
    (
        RegHive::Hklm,
        r"Software\Microsoft\Windows\CurrentVersion\Run",
    ),
    (
        RegHive::Hklm,
        r"Software\Microsoft\Windows\CurrentVersion\RunOnce",
    ),
    (
        RegHive::Hklm,
        r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer\Run",
    ),
    (
        RegHive::Hklm,
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run",
    ),
    (
        RegHive::Hklm,
        r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\RunOnce",
    ),
];

const WINLOGON_PATH: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon";
const IFEO_PATH: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";
const SERVICES_PATH: &str = r"SYSTEM\CurrentControlSet\Services";

const EXECUTABLE_EXTENSIONS: &[&str] = &[
    ".exe", ".dll", ".sys", ".bat", ".cmd", ".ps1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh",
    ".msi", ".scr", ".com", ".hta", ".cpl",
];

fn lookup_env_var(name: &str) -> Option<String> {
    if let Ok(val) = std::env::var(name) {
        if !val.is_empty() {
            return Some(val);
        }
    }
    let upper = name.to_ascii_uppercase();
    for (k, v) in std::env::vars() {
        if k.eq_ignore_ascii_case(&upper) && !v.is_empty() {
            return Some(v);
        }
    }
    match upper.as_str() {
        "SYSTEMROOT" => std::env::var("WINDIR")
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| Some(String::from(r"C:\Windows"))),
        "WINDIR" => std::env::var("SYSTEMROOT")
            .ok()
            .filter(|v| !v.is_empty())
            .or_else(|| Some(String::from(r"C:\Windows"))),
        "PROGRAMDATA" => Some(String::from(r"C:\ProgramData")),
        _ => None,
    }
}

fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if let Some(rel_end) = input[i + 1..].find('%') {
                let var_name = &input[i + 1..i + 1 + rel_end];
                if !var_name.is_empty()
                    && !var_name.contains([' ', '\t', '\\', '/', '"'])
                {
                    if let Some(val) = lookup_env_var(var_name) {
                        out.push_str(&val);
                        i += rel_end + 2;
                        continue;
                    }
                }
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn normalize_system_prefix(path: &str) -> String {
    let trimmed = path.trim();
    let without_nt = trimmed.strip_prefix(r"\??\").unwrap_or(trimmed);
    let lower = without_nt.to_ascii_lowercase();
    let sys_root = lookup_env_var("SYSTEMROOT").unwrap_or_else(|| String::from(r"C:\Windows"));
    if lower.starts_with(r"\systemroot\") {
        format!("{sys_root}\\{}", &without_nt[r"\systemroot\".len()..])
    } else if lower.starts_with(r"system32\") {
        format!("{sys_root}\\{without_nt}")
    } else if lower.starts_with(r"\windows\") {
        if let Some(drive) = sys_root.get(..2) {
            format!("{drive}{without_nt}")
        } else {
            without_nt.to_string()
        }
    } else {
        without_nt.to_string()
    }
}

/// Extracts the primary binary or script path from a Windows command line,
/// handling quoted paths, unquoted paths with arguments, NT path prefixes,
/// and `%ENV_VAR%` expansion.
pub fn extract_binary_from_command(cmd: &str) -> Option<String> {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return None;
    }

    if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"').unwrap_or(rest.len());
        let expanded = expand_env_vars(&rest[..end]);
        let normalized = normalize_system_prefix(&expanded);
        return (!normalized.is_empty()).then_some(normalized);
    }

    if let Some(rest) = trimmed.strip_prefix('\'') {
        let end = rest.find('\'').unwrap_or(rest.len());
        let expanded = expand_env_vars(&rest[..end]);
        let normalized = normalize_system_prefix(&expanded);
        return (!normalized.is_empty()).then_some(normalized);
    }

    let expanded = normalize_system_prefix(&expand_env_vars(trimmed));
    let lower = expanded.to_ascii_lowercase();

    let mut best_end: Option<usize> = None;
    for ext in EXECUTABLE_EXTENSIONS {
        let mut search_from = 0;
        while let Some(pos) = lower[search_from..].find(ext) {
            let candidate_end = search_from + pos + ext.len();
            let boundary_ok = match expanded[candidate_end..].chars().next() {
                None => true,
                Some(c) if c.is_whitespace() || matches!(c, ',' | ';' | '"' | '\'' | '/') => true,
                Some(_) => false,
            };
            if boundary_ok {
                best_end = Some(match best_end {
                    Some(prev) => prev.min(candidate_end),
                    None => candidate_end,
                });
                break;
            }
            search_from = candidate_end;
        }
    }

    let raw = match best_end {
        Some(end) => expanded[..end].trim(),
        None => expanded.split_whitespace().next().unwrap_or("").trim(),
    };
    let clean = raw.trim_matches(|c| c == '"' || c == '\'').trim();
    (!clean.is_empty()).then(|| clean.to_string())
}

fn resolve_existing_binary_for_trust(bin: &str) -> PathBuf {
    let p = PathBuf::from(bin);
    if p.exists() {
        return p;
    }
    if !bin.contains('\\') && !bin.contains('/') {
        let sys_root = lookup_env_var("SYSTEMROOT").unwrap_or_else(|| String::from(r"C:\Windows"));
        let sys32 = PathBuf::from(sys_root).join("System32").join(bin);
        if sys32.exists() {
            return sys32;
        }
    }
    p
}

/// Computes a risk score (`0..=100`) and PT-BR explanation for a persistence entry.
pub fn evaluate_persistence_risk(
    kind: PersistenceKind,
    command: &str,
    binary_path: Option<&str>,
    signed: bool,
) -> (u8, String) {
    let cmd_lower = command.to_ascii_lowercase();
    let bin_lower = binary_path.unwrap_or("").to_ascii_lowercase();

    let mut score: i32 = 0;
    let mut reasons: Vec<&'static str> = Vec::new();
    let mut has_lolbin_or_hijack = false;

    match kind {
        PersistenceKind::WinlogonHijack => {
            score += 45;
            has_lolbin_or_hijack = true;
            reasons.push("Modificação crítica de Winlogon (Shell/Userinit)");
        }
        PersistenceKind::IfeoHijack => {
            score += 45;
            has_lolbin_or_hijack = true;
            reasons.push("Sequestro de execução via IFEO Debugger");
        }
        PersistenceKind::WmiSubscription => {
            score += 40;
            has_lolbin_or_hijack = true;
            reasons.push("Persistência WMI Fileless");
        }
        PersistenceKind::SuspiciousService => {
            score += 20;
            reasons.push("Serviço auto-start fora de diretórios padrão");
        }
        PersistenceKind::ScheduledTask => {
            score += 15;
        }
        PersistenceKind::RegistryRun | PersistenceKind::StartupFile => {
            score += 5;
        }
    }

    let lolbin_tokens = [
        "powershell",
        "pwsh",
        "cmd.exe",
        "cmd /c",
        "cmd /k",
        "mshta",
        "wscript",
        "cscript",
        "rundll32",
        "regsvr32",
        "certutil",
        "bitsadmin",
        "wmic",
    ];
    if lolbin_tokens.iter().any(|t| cmd_lower.contains(t)) {
        score += 30;
        has_lolbin_or_hijack = true;
        reasons.push("Execução via interpretador/script suspeito (PowerShell/CMD/Script)");
    }

    let obfuscation_tokens = [
        "-enc",
        "-encodedcommand",
        "-w hidden",
        "-windowstyle hidden",
        "executionpolicy bypass",
        "downloadstring",
        "frombase64string",
        "invoke-expression",
        "iex ",
        "iex(",
    ];
    if obfuscation_tokens.iter().any(|t| cmd_lower.contains(t)) {
        score += 15;
        has_lolbin_or_hijack = true;
        reasons.push("Parâmetros típicos de ofuscação ou download remoto");
    }

    let writable_path_tokens = [
        r"\appdata\",
        "%appdata%",
        "%localappdata%",
        r"\local\temp\",
        r"\temp\",
        "%temp%",
        r"\tmp\",
        r"\users\public\",
        r"\public\",
        r"\programdata\",
        r"\downloads\",
    ];
    if writable_path_tokens
        .iter()
        .any(|t| bin_lower.contains(t) || cmd_lower.contains(t))
    {
        score += 30;
        reasons.push("Executável ou alvo em pasta gravável de usuário/temporária (AppData/Temp/Public)");
    }

    if !signed {
        score += 25;
        reasons.push("Sem assinatura digital confiável (Authenticode)");
    } else if !has_lolbin_or_hijack {
        score -= 15;
    }

    let clamped = score.clamp(0, 100) as u8;
    let reason = if reasons.is_empty() {
        if signed {
            String::from("Assinado digitalmente (baixo risco)")
        } else {
            String::from("Entrada padrão de inicialização")
        }
    } else {
        reasons.join("; ")
    };

    (clamped, reason)
}

fn build_entry(
    id: String,
    kind: PersistenceKind,
    name: String,
    location: String,
    command: String,
    binary_override: Option<String>,
) -> PersistenceEntry {
    let binary_path = binary_override.or_else(|| extract_binary_from_command(&command));
    let signed = binary_path
        .as_deref()
        .map(|bin| {
            let resolved = resolve_existing_binary_for_trust(bin);
            check_authenticode(&resolved).is_trusted()
        })
        .unwrap_or(false);
    let (risk_score, risk_reason) =
        evaluate_persistence_risk(kind, &command, binary_path.as_deref(), signed);

    PersistenceEntry {
        id,
        kind,
        name,
        location,
        command,
        binary_path,
        risk_score,
        risk_reason,
        signed,
    }
}

fn reg_value_as_string(val: &RegValue) -> Option<String> {
    match val {
        RegValue::Sz(s) | RegValue::ExpandSz(s) => Some(s.clone()),
        _ => None,
    }
}

#[cfg(windows)]
fn enum_registry_string_values(hive: RegHive, path: &str) -> Vec<(String, String)> {
    use gg_opt_win32::{from_wide_slice, to_wide_null};
    use windows_sys::Win32::Foundation::{
        ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, ERROR_SUCCESS,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumValueW, RegOpenKeyExW, HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER,
        HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, REG_EXPAND_SZ, REG_SZ,
    };

    let root = match hive {
        RegHive::Hklm => HKEY_LOCAL_MACHINE,
        RegHive::Hkcu => HKEY_CURRENT_USER,
        RegHive::Hkcr => HKEY_CLASSES_ROOT,
    };

    unsafe {
        let subkey_w = to_wide_null(path);
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(root, subkey_w.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut hkey)
            != ERROR_SUCCESS
        {
            return Vec::new();
        }

        let mut entries = Vec::new();
        let mut index = 0u32;
        loop {
            let mut name_buf = vec![0u16; 512];
            let mut name_len = name_buf.len() as u32;
            let mut reg_type = 0u32;
            let mut data_buf = vec![0u8; 4096];
            let mut data_len = data_buf.len() as u32;

            let mut status = RegEnumValueW(
                hkey,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                std::ptr::null(),
                &mut reg_type,
                data_buf.as_mut_ptr(),
                &mut data_len,
            );

            if status == ERROR_MORE_DATA {
                name_buf.resize(name_buf.len() * 2, 0);
                name_len = name_buf.len() as u32;
                data_buf.resize((data_len as usize).max(data_buf.len()) + 2, 0);
                data_len = data_buf.len() as u32;
                status = RegEnumValueW(
                    hkey,
                    index,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null(),
                    &mut reg_type,
                    data_buf.as_mut_ptr(),
                    &mut data_len,
                );
            }

            if status == ERROR_NO_MORE_ITEMS {
                break;
            }
            if status != ERROR_SUCCESS {
                index += 1;
                continue;
            }

            if reg_type == REG_SZ || reg_type == REG_EXPAND_SZ {
                let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
                let data_slice = &data_buf[..(data_len as usize).min(data_buf.len())];
                let u16s: Vec<u16> = data_slice
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .collect();
                let value = from_wide_slice(&u16s);
                if !name.is_empty() && !value.trim().is_empty() {
                    entries.push((name, value));
                }
            }
            index += 1;
        }

        RegCloseKey(hkey);
        entries
    }
}

#[cfg(not(windows))]
fn enum_registry_string_values(_hive: RegHive, _path: &str) -> Vec<(String, String)> {
    Vec::new()
}

fn scan_registry_run(out: &mut Vec<PersistenceEntry>) {
    for &(hive, path) in RUN_LOCATIONS {
        for (name, command) in enum_registry_string_values(hive, path) {
            let location = format!("{hive}\\{path}");
            let id = format!("reg:{location}:{name}");
            out.push(build_entry(
                id,
                PersistenceKind::RegistryRun,
                name,
                location,
                command,
                None,
            ));
        }
    }
}

fn scan_winlogon(out: &mut Vec<PersistenceEntry>) {
    if let Ok(Some(val)) = read_value(RegHive::Hklm, WINLOGON_PATH, "Shell") {
        if let Some(shell) = reg_value_as_string(&val) {
            let norm = shell.trim().trim_end_matches(',').trim();
            let lower = norm.to_ascii_lowercase();
            if !norm.is_empty()
                && lower != "explorer.exe"
                && lower != r"c:\windows\explorer.exe"
            {
                let location = format!("HKLM\\{WINLOGON_PATH}");
                out.push(build_entry(
                    String::from("winlogon:Shell"),
                    PersistenceKind::WinlogonHijack,
                    String::from("Shell"),
                    location,
                    shell,
                    None,
                ));
            }
        }
    }

    if let Ok(Some(val)) = read_value(RegHive::Hklm, WINLOGON_PATH, "Userinit") {
        if let Some(userinit) = reg_value_as_string(&val) {
            let parts: Vec<&str> = userinit
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .collect();
            let sys_root = lookup_env_var("SYSTEMROOT")
                .or_else(|| lookup_env_var("WINDIR"))
                .unwrap_or_else(|| String::from(r"C:\Windows"))
                .replace('/', "\\")
                .trim_end_matches('\\')
                .to_ascii_lowercase();
            let expected_userinit = format!(r"{sys_root}\system32\userinit.exe");
            let normal = parts.len() == 1 && {
                let p = parts[0].to_ascii_lowercase();
                p == "userinit.exe" || p == expected_userinit
            };
            if !parts.is_empty() && !normal {
                let location = format!("HKLM\\{WINLOGON_PATH}");
                out.push(build_entry(
                    String::from("winlogon:Userinit"),
                    PersistenceKind::WinlogonHijack,
                    String::from("Userinit"),
                    location,
                    userinit,
                    None,
                ));
            }
        }
    }
}

fn scan_ifeo(out: &mut Vec<PersistenceEntry>) {
    let Ok(subkeys) = enum_subkeys(RegHive::Hklm, IFEO_PATH) else {
        return;
    };
    for subkey in subkeys {
        let full_subkey = format!("{IFEO_PATH}\\{subkey}");
        let Ok(Some(val)) = read_value(RegHive::Hklm, &full_subkey, "Debugger") else {
            continue;
        };
        let Some(debugger) = reg_value_as_string(&val) else {
            continue;
        };
        let dbg_trimmed = debugger.trim();
        if dbg_trimmed.is_empty() {
            continue;
        }
        let dbg_lower = dbg_trimmed.to_ascii_lowercase();
        if dbg_lower.contains("systray.exe")
            || dbg_lower.contains("gg-opt")
            || dbg_lower.contains("vsjitdebugger.exe")
        {
            continue;
        }

        let location = format!("HKLM\\{full_subkey}");
        out.push(build_entry(
            format!("ifeo:{subkey}"),
            PersistenceKind::IfeoHijack,
            subkey,
            location,
            debugger,
            None,
        ));
    }
}

fn scan_startup_folders(out: &mut Vec<PersistenceEntry>) {
    let mut dirs = Vec::new();
    if let Some(appdata) = lookup_env_var("APPDATA") {
        dirs.push(
            PathBuf::from(appdata)
                .join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
        );
    }
    let program_data = lookup_env_var("PROGRAMDATA").unwrap_or_else(|| String::from(r"C:\ProgramData"));
    dirs.push(
        PathBuf::from(program_data)
            .join(r"Microsoft\Windows\Start Menu\Programs\Startup"),
    );

    for dir in dirs {
        let Ok(read_dir) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in read_dir.flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().to_string();
            if file_name.eq_ignore_ascii_case("desktop.ini") {
                continue;
            }
            let full_path = path.to_string_lossy().to_string();
            let binary_override = Some(full_path.clone());

            out.push(build_entry(
                format!("startup:{full_path}"),
                PersistenceKind::StartupFile,
                file_name,
                full_path.clone(),
                full_path,
                binary_override,
            ));
        }
    }
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == ',' {
            fields.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
    }
    fields.push(cur);
    fields
}

fn run_hidden_command(program: &str, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd
        .output()
        .map_err(|e| format!("Falha ao executar {program}: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();

    if !output.status.success() {
        return Err(if stderr.is_empty() { stdout } else { stderr });
    }
    Ok(stdout)
}

fn scan_scheduled_tasks(out: &mut Vec<PersistenceEntry>) {
    let Ok(csv_output) = run_hidden_command("schtasks.exe", &["/query", "/fo", "CSV", "/v"]) else {
        return;
    };

    let mut lines = csv_output.lines().filter(|l| !l.trim().is_empty());
    let Some(header_line) = lines.next() else {
        return;
    };
    let headers = parse_csv_line(header_line);
    if headers.len() < 9 {
        return;
    }

    let find_col = |candidates: &[&str], fallback: usize| -> usize {
        headers
            .iter()
            .position(|h| {
                let low = h.trim().to_ascii_lowercase();
                candidates.iter().any(|c| low == *c)
            })
            .unwrap_or(fallback)
    };

    let task_name_col = find_col(&["taskname", "nome da tarefa"], 1);
    let author_col = find_col(&["author", "autor"], 7);
    let action_col = find_col(&["task to run", "tarefa a ser executada"], 8);

    const SUSPICIOUS_TASK_PATTERNS: &[&str] = &[
        "powershell",
        "pwsh",
        "cmd.exe",
        "mshta",
        "wscript",
        "cscript",
        "rundll32",
        r"\temp\",
        r"\appdata\",
        r"\public\",
    ];

    let mut seen = std::collections::HashSet::new();

    for line in lines {
        let cols = parse_csv_line(line);
        let Some(task_name) = cols.get(task_name_col).map(|s| s.trim()) else {
            continue;
        };
        if !task_name.starts_with('\\') {
            continue;
        }
        if task_name.to_ascii_lowercase().starts_with(r"\microsoft\") {
            continue;
        }
        let author = cols
            .get(author_col)
            .map(|s| s.trim().to_ascii_lowercase())
            .unwrap_or_default();
        if author.contains("microsoft corporation") {
            continue;
        }
        let Some(action) = cols.get(action_col).map(|s| s.trim()) else {
            continue;
        };
        if action.is_empty() || action.eq_ignore_ascii_case("N/A") {
            continue;
        }
        let action_lower = action.to_ascii_lowercase();
        if !SUSPICIOUS_TASK_PATTERNS
            .iter()
            .any(|pat| action_lower.contains(pat))
        {
            continue;
        }
        if !seen.insert(task_name.to_string()) {
            continue;
        }

        let short_name = task_name
            .rsplit('\\')
            .next()
            .filter(|s| !s.is_empty())
            .unwrap_or(task_name)
            .to_string();

        out.push(build_entry(
            format!("task:{task_name}"),
            PersistenceKind::ScheduledTask,
            short_name,
            task_name.to_string(),
            action.to_string(),
            None,
        ));
    }
}

fn is_standard_windows_or_program_path(bin_path: &str) -> bool {
    let lower = bin_path.to_ascii_lowercase();
    lower.contains(r"\windows\")
        || lower.contains(r"\program files\")
        || lower.contains(r"\program files (x86)\")
}

fn scan_suspicious_services(out: &mut Vec<PersistenceEntry>) {
    let Ok(services) = enum_subkeys(RegHive::Hklm, SERVICES_PATH) else {
        return;
    };

    for svc in services {
        let svc_path = format!("{SERVICES_PATH}\\{svc}");
        let Ok(Some(RegValue::Dword(start))) = read_value(RegHive::Hklm, &svc_path, "Start") else {
            continue;
        };
        if start != 2 {
            continue;
        }

        let Ok(Some(img_val)) = read_value(RegHive::Hklm, &svc_path, "ImagePath") else {
            continue;
        };
        let Some(image_path) = reg_value_as_string(&img_val) else {
            continue;
        };
        let Some(bin) = extract_binary_from_command(&image_path) else {
            continue;
        };
        if is_standard_windows_or_program_path(&bin) {
            continue;
        }

        let location = format!("HKLM\\{svc_path}");
        out.push(build_entry(
            format!("svc:{svc}"),
            PersistenceKind::SuspiciousService,
            svc,
            location,
            image_path,
            Some(bin),
        ));
    }
}

/// Scans all Windows persistence mechanisms and returns entries sorted by
/// `risk_score` descending.
pub fn scan_persistence() -> Vec<PersistenceEntry> {
    let mut entries = Vec::new();
    scan_registry_run(&mut entries);
    scan_winlogon(&mut entries);
    scan_ifeo(&mut entries);
    scan_startup_folders(&mut entries);
    scan_scheduled_tasks(&mut entries);
    scan_suspicious_services(&mut entries);

    entries.sort_by(|a, b| {
        b.risk_score
            .cmp(&a.risk_score)
            .then_with(|| a.name.cmp(&b.name))
    });
    entries
}

fn parse_registry_location(location: &str) -> Result<(RegHive, &str), String> {
    if let Some(sub) = location
        .strip_prefix(r"HKLM\")
        .or_else(|| location.strip_prefix(r"HKEY_LOCAL_MACHINE\"))
    {
        Ok((RegHive::Hklm, sub))
    } else if let Some(sub) = location
        .strip_prefix(r"HKCU\")
        .or_else(|| location.strip_prefix(r"HKEY_CURRENT_USER\"))
    {
        Ok((RegHive::Hkcu, sub))
    } else if let Some(sub) = location
        .strip_prefix(r"HKCR\")
        .or_else(|| location.strip_prefix(r"HKEY_CLASSES_ROOT\"))
    {
        Ok((RegHive::Hkcr, sub))
    } else {
        Err(format!("Caminho de registro inválido: {location}"))
    }
}

/// Removes or disables a discovered persistence entry.
pub fn remove_persistence(entry: &PersistenceEntry) -> Result<String, String> {
    match entry.kind {
        PersistenceKind::RegistryRun => {
            let (hive, subkey) = parse_registry_location(&entry.location)?;
            delete_value(hive, subkey, &entry.name).map_err(|e| e.to_string())?;
            Ok(format!(
                "Valor de inicialização removido: {}\\{}",
                entry.location, entry.name
            ))
        }
        PersistenceKind::IfeoHijack => {
            let (hive, subkey) = parse_registry_location(&entry.location)?;
            delete_value(hive, subkey, "Debugger").map_err(|e| e.to_string())?;
            Ok(format!("Sequestro IFEO removido: {}", entry.location))
        }
        PersistenceKind::WinlogonHijack => {
            if entry.name.eq_ignore_ascii_case("Shell") {
                write_value(
                    RegHive::Hklm,
                    WINLOGON_PATH,
                    "Shell",
                    &RegValue::Sz(String::from("explorer.exe")),
                )
                .map_err(|e| e.to_string())?;
                Ok(String::from("Winlogon Shell restaurado para explorer.exe"))
            } else if entry.name.eq_ignore_ascii_case("Userinit") {
                write_value(
                    RegHive::Hklm,
                    WINLOGON_PATH,
                    "Userinit",
                    &RegValue::Sz(String::from(r"C:\Windows\system32\userinit.exe,")),
                )
                .map_err(|e| e.to_string())?;
                Ok(String::from(
                    r"Winlogon Userinit restaurado para C:\Windows\system32\userinit.exe,",
                ))
            } else {
                Err(format!("Valor Winlogon desconhecido: {}", entry.name))
            }
        }
        PersistenceKind::StartupFile => {
            let path = Path::new(&entry.location);
            if path.exists() {
                std::fs::remove_file(path)
                    .map_err(|e| format!("Falha ao remover arquivo {}: {e}", entry.location))?;
            }
            Ok(format!(
                "Arquivo da pasta Inicializar removido: {}",
                entry.location
            ))
        }
        PersistenceKind::ScheduledTask => {
            let task_name = if entry.location.starts_with('\\') {
                entry.location.as_str()
            } else {
                entry.name.as_str()
            };
            run_hidden_command("schtasks.exe", &["/delete", "/tn", task_name, "/f"])?;
            Ok(format!("Tarefa agendada removida: {task_name}"))
        }
        PersistenceKind::SuspiciousService => {
            let svc_name = entry.name.as_str();
            let _ = run_hidden_command("sc.exe", &["stop", svc_name]);
            run_hidden_command("sc.exe", &["config", svc_name, "start=", "disabled"])?;
            Ok(format!("Serviço parado e desativado: {svc_name}"))
        }
        PersistenceKind::WmiSubscription => Err(String::from(
            "Remoção automática de subscrição WMI não suportada neste módulo.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_binary_handles_quotes_and_args() {
        assert_eq!(
            extract_binary_from_command(r#""C:\foo bar\app.exe" --arg --flag="1""#),
            Some(String::from(r"C:\foo bar\app.exe"))
        );
        assert_eq!(
            extract_binary_from_command(r"C:\foo\app.exe /silent"),
            Some(String::from(r"C:\foo\app.exe"))
        );
        assert_eq!(
            extract_binary_from_command(r"C:\Program Files\Vendor\svc.exe -k netsvcs"),
            Some(String::from(r"C:\Program Files\Vendor\svc.exe"))
        );
        assert_eq!(
            extract_binary_from_command(r"%SYSTEMROOT%\System32\cmd.exe /c echo ok"),
            Some(format!(
                "{}\\System32\\cmd.exe",
                lookup_env_var("SYSTEMROOT").unwrap()
            ))
        );
        assert_eq!(extract_binary_from_command("   "), None);
    }

    #[test]
    fn persistence_risk_flags_appdata_unsigned_and_powershell() {
        let (high_score, reason) = evaluate_persistence_risk(
            PersistenceKind::RegistryRun,
            r"powershell.exe -WindowStyle Hidden -ExecutionPolicy Bypass -File %APPDATA%\evil\payload.ps1",
            Some(r"C:\Users\gamer\AppData\Roaming\evil\payload.ps1"),
            false,
        );
        assert!(high_score >= 85, "expected high score, got {high_score}: {reason}");
        assert!(reason.contains("PowerShell"));
        assert!(reason.contains("AppData"));
        assert!(reason.contains("Authenticode"));

        let (low_score, _) = evaluate_persistence_risk(
            PersistenceKind::RegistryRun,
            r#""C:\Program Files\Vendor\Updater.exe" --minimized"#,
            Some(r"C:\Program Files\Vendor\Updater.exe"),
            true,
        );
        assert!(low_score <= 15, "expected low score for signed standard app, got {low_score}");
    }
}
