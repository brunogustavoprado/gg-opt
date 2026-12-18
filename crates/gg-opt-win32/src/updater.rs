use serde::Deserialize;

pub const LOCAL_GIT_SHA: &str = env!("GG_OPT_GIT_SHA");
pub const LOCAL_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO_URL: &str = "https://github.com/brunogustavoprado/gg-opt";
const GITHUB_RELEASES_LATEST_API: &str =
    "https://api.github.com/repos/brunogustavoprado/gg-opt/releases/latest";
const GITHUB_COMMIT_MAIN_API: &str =
    "https://api.github.com/repos/brunogustavoprado/gg-opt/commits/main";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckResult {
    UpToDate {
        local_version: String,
        remote_version: String,
        summary: String,
    },
    UpdateAvailable {
        local_version: String,
        remote_version: String,
        summary: String,
        html_url: String,
        download_url: Option<String>,
    },
    Error(String),
}

#[derive(Deserialize)]
struct GitHubReleasePayload {
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GitHubReleaseAsset>,
}

#[derive(Deserialize)]
struct GitHubReleaseAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
}

#[derive(Deserialize)]
struct GitHubCommitPayload {
    sha: String,
    #[serde(default)]
    html_url: String,
    commit: GitHubCommitMeta,
}

#[derive(Deserialize)]
struct GitHubCommitMeta {
    #[serde(default)]
    message: String,
}

pub fn parse_semver_tuple(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let core = clean.split(['-', '+']).next()?.trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts
        .next()
        .map(|s| s.parse::<u32>())
        .transpose()
        .ok()?
        .unwrap_or(0);
    let patch = parts
        .next()
        .map(|s| s.parse::<u32>())
        .transpose()
        .ok()?
        .unwrap_or(0);
    Some((major, minor, patch))
}

pub fn parse_github_release_json(json: &str, local_version: &str) -> UpdateCheckResult {
    let parsed: GitHubReleasePayload = match serde_json::from_str(json) {
        Ok(p) => p,
        Err(e) => return UpdateCheckResult::Error(format!("Resposta inválida do GitHub: {e}")),
    };

    let remote_tag = parsed.tag_name.trim().to_string();
    if remote_tag.is_empty() {
        return UpdateCheckResult::Error("Tag da Release não encontrada no GitHub.".into());
    }

    let local_clean = local_version.trim().trim_start_matches(['v', 'V']);
    let local_display = format!("v{local_clean}");

    let summary = if parsed.name.trim().is_empty() {
        format!("Release {remote_tag}")
    } else {
        parsed.name.trim().chars().take(88).collect()
    };

    let html_url = if parsed.html_url.trim().is_empty() {
        format!("{GITHUB_REPO_URL}/releases/latest")
    } else {
        parsed.html_url.trim().to_string()
    };

    let download_url = parsed
        .assets
        .iter()
        .find(|a| {
            a.name.trim().to_ascii_lowercase().ends_with(".exe")
                && !a.browser_download_url.trim().is_empty()
        })
        .map(|a| a.browser_download_url.trim().to_string());

    let is_up_to_date = match (parse_semver_tuple(&remote_tag), parse_semver_tuple(local_clean)) {
        (Some(r), Some(l)) => r <= l,
        _ => remote_tag
            .trim_start_matches(['v', 'V'])
            .eq_ignore_ascii_case(local_clean),
    };

    if is_up_to_date {
        UpdateCheckResult::UpToDate {
            local_version: local_display,
            remote_version: remote_tag,
            summary,
        }
    } else {
        UpdateCheckResult::UpdateAvailable {
            local_version: local_display,
            remote_version: remote_tag,
            summary,
            html_url,
            download_url,
        }
    }
}

pub fn parse_github_commit_json(json: &str, local_sha: &str) -> UpdateCheckResult {
    let parsed: GitHubCommitPayload = match serde_json::from_str(json) {
        Ok(p) => p,
        Err(e) => return UpdateCheckResult::Error(format!("Resposta inválida do GitHub: {e}")),
    };

    let remote_short: String = parsed
        .sha
        .trim()
        .chars()
        .take(7)
        .collect::<String>()
        .to_ascii_lowercase();
    if remote_short.is_empty() {
        return UpdateCheckResult::Error("SHA do commit não encontrado na resposta.".into());
    }

    let local_short: String = local_sha
        .trim()
        .chars()
        .take(7)
        .collect::<String>()
        .to_ascii_lowercase();

    let commit_message = parsed
        .commit
        .message
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(88)
        .collect::<String>();

    let html_url = if parsed.html_url.trim().is_empty() {
        GITHUB_REPO_URL.to_string()
    } else {
        parsed.html_url.trim().to_string()
    };

    if local_short.len() >= 7 && remote_short == local_short {
        UpdateCheckResult::UpToDate {
            local_version: local_short,
            remote_version: remote_short,
            summary: commit_message,
        }
    } else {
        UpdateCheckResult::UpdateAvailable {
            local_version: if local_short.is_empty() {
                "unknown".into()
            } else {
                local_short
            },
            remote_version: remote_short,
            summary: commit_message,
            html_url,
            download_url: None,
        }
    }
}

pub fn check_github_update() -> UpdateCheckResult {
    let headers = "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n";
    match crate::speake::winhttp_request("GET", GITHUB_RELEASES_LATEST_API, headers, None) {
        Ok((200..=299, body)) => parse_github_release_json(&body, LOCAL_VERSION),
        Ok((404, _)) => {
            // Repository has no published Release yet — fall back to branch commit comparison
            match crate::speake::winhttp_request("GET", GITHUB_COMMIT_MAIN_API, headers, None) {
                Ok((200..=299, body)) => parse_github_commit_json(&body, LOCAL_GIT_SHA),
                Ok((403, _)) => UpdateCheckResult::Error(
                    "Limite da API do GitHub atingido (HTTP 403). Tente novamente em instantes."
                        .into(),
                ),
                Ok((code, _)) => {
                    UpdateCheckResult::Error(format!("Erro ao consultar GitHub (HTTP {code})."))
                }
                Err(e) => UpdateCheckResult::Error(format!("Falha de conexão: {e}")),
            }
        }
        Ok((403, _)) => UpdateCheckResult::Error(
            "Limite da API do GitHub atingido (HTTP 403). Tente novamente em instantes.".into(),
        ),
        Ok((code, _)) => {
            UpdateCheckResult::Error(format!("Erro ao consultar GitHub (HTTP {code})."))
        }
        Err(e) => UpdateCheckResult::Error(format!("Falha de conexão: {e}")),
    }
}

#[cfg(windows)]
fn base64_encode_utf16le(text: &str) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut raw = Vec::with_capacity(text.len() * 2);
    for unit in text.encode_utf16() {
        raw.extend_from_slice(&unit.to_le_bytes());
    }
    let mut out = String::with_capacity((raw.len() + 2) / 3 * 4);
    for chunk in raw.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

pub fn download_and_apply_update(download_url: &str) -> Result<(), String> {
    if !download_url.starts_with("https://") {
        return Err("URL de atualização inválida (HTTPS obrigatório).".into());
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

        let (code, bytes) = crate::speake::winhttp_download_bytes(
            download_url,
            "Accept: application/octet-stream\r\n",
        )?;
        if !(200..=299).contains(&code) {
            return Err(format!("Falha ao baixar atualização (HTTP {code})."));
        }
        if bytes.len() < 512_000 || &bytes[..2] != b"MZ" {
            return Err(
                "O executável da nova versão ainda está sendo compilado no GitHub. Tente novamente em 1 minuto."
                    .into(),
            );
        }

        let cur_exe = std::env::current_exe()
            .map_err(|e| format!("Falha ao localizar executável atual: {e}"))?;
        let parent = cur_exe
            .parent()
            .ok_or_else(|| "Diretório do executável inválido.".to_string())?;
        let new_exe = parent.join("gg-opt.new.exe");

        std::fs::write(&new_exe, &bytes)
            .map_err(|e| format!("Falha ao salvar gg-opt.new.exe (sem permissão?): {e}"))?;

        let new_esc = new_exe.to_string_lossy().replace('\'', "''");
        let cur_esc = cur_exe.to_string_lossy().replace('\'', "''");
        let pid = std::process::id();
        let ps_script = format!(
            "$ErrorActionPreference='SilentlyContinue'; \
             Wait-Process -Id {pid} -Timeout 25; \
             Start-Sleep -Milliseconds 350; \
             for ($i=0; $i -lt 15; $i++) {{ \
               try {{ Move-Item -LiteralPath '{new_esc}' -Destination '{cur_esc}' -Force -ErrorAction Stop; break }} catch {{ Start-Sleep -Milliseconds 400 }} \
             }}; \
             if (Test-Path -LiteralPath '{cur_esc}') {{ Start-Process -FilePath '{cur_esc}' }}"
        );
        let encoded = base64_encode_utf16le(&ps_script);

        std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-EncodedCommand",
                &encoded,
            ])
            .creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP)
            .spawn()
            .map_err(|e| format!("Falha ao iniciar atualizador: {e}"))?;

        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = download_url;
        Err("Auto-update disponível apenas no Windows".into())
    }
}

pub fn open_url_in_browser(url: &str) {
    let trimmed = url.trim();
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return;
    }
    #[cfg(windows)]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }
        const SW_SHOWNORMAL: i32 = 1;

        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            );
        }
    }
    #[cfg(not(windows))]
    {
        let _ = trimmed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_semver_handles_v_prefix_and_missing_patch() {
        assert_eq!(parse_semver_tuple("v4.5.0"), Some((4, 5, 0)));
        assert_eq!(parse_semver_tuple("4.5.12"), Some((4, 5, 12)));
        assert_eq!(parse_semver_tuple("v4.6-beta.1"), Some((4, 6, 0)));
        assert_eq!(parse_semver_tuple("invalid"), None);
    }

    #[test]
    fn parse_github_release_detects_up_to_date_and_update() {
        let same = r#"{
            "tag_name": "v4.5.0",
            "name": "GG-OPT v4.5.0 — Speake & HUD",
            "html_url": "https://github.com/brunogustavoprado/gg-opt/releases/tag/v4.5.0",
            "assets": [{
                "name": "gg-opt.exe",
                "browser_download_url": "https://github.com/brunogustavoprado/gg-opt/releases/download/v4.5.0/gg-opt.exe"
            }]
        }"#;
        assert_eq!(
            parse_github_release_json(same, "4.5.0"),
            UpdateCheckResult::UpToDate {
                local_version: "v4.5.0".into(),
                remote_version: "v4.5.0".into(),
                summary: "GG-OPT v4.5.0 — Speake & HUD".into(),
            }
        );

        let newer = r#"{
            "tag_name": "v4.6.0",
            "name": "GG-OPT v4.6.0",
            "html_url": "https://github.com/brunogustavoprado/gg-opt/releases/tag/v4.6.0",
            "assets": [{
                "name": "gg-opt.exe",
                "browser_download_url": "https://github.com/brunogustavoprado/gg-opt/releases/download/v4.6.0/gg-opt.exe"
            }]
        }"#;
        assert_eq!(
            parse_github_release_json(newer, "4.5.0"),
            UpdateCheckResult::UpdateAvailable {
                local_version: "v4.5.0".into(),
                remote_version: "v4.6.0".into(),
                summary: "GG-OPT v4.6.0".into(),
                html_url: "https://github.com/brunogustavoprado/gg-opt/releases/tag/v4.6.0".into(),
                download_url: Some(
                    "https://github.com/brunogustavoprado/gg-opt/releases/download/v4.6.0/gg-opt.exe"
                        .into()
                ),
            }
        );
    }

    #[test]
    fn parse_github_commit_fallback_detects_up_to_date_and_update() {
        let sample = r#"{
            "sha": "3fc5bda99887766554433221100aabbccddeeff0",
            "html_url": "https://github.com/brunogustavoprado/gg-opt/commit/3fc5bda",
            "commit": { "message": "feat(speake): bind tag to PC HWID" }
        }"#;
        assert_eq!(
            parse_github_commit_json(sample, "3fc5bda"),
            UpdateCheckResult::UpToDate {
                local_version: "3fc5bda".into(),
                remote_version: "3fc5bda".into(),
                summary: "feat(speake): bind tag to PC HWID".into(),
            }
        );
        assert!(matches!(
            parse_github_commit_json(sample, "0000000"),
            UpdateCheckResult::UpdateAvailable {
                download_url: None,
                ..
            }
        ));
    }
}
