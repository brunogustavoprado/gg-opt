use serde::Deserialize;

pub const LOCAL_GIT_SHA: &str = env!("GG_OPT_GIT_SHA");
pub const LOCAL_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO_URL: &str = "https://github.com/brunogustavoprado/gg-opt";
const GITHUB_API_COMMIT_URL: &str =
    "https://api.github.com/repos/brunogustavoprado/gg-opt/commits/main";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateCheckResult {
    UpToDate {
        local_sha: String,
        remote_sha: String,
        commit_message: String,
    },
    UpdateAvailable {
        local_sha: String,
        remote_sha: String,
        commit_message: String,
        html_url: String,
    },
    Error(String),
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
            local_sha: local_short,
            remote_sha: remote_short,
            commit_message,
        }
    } else {
        UpdateCheckResult::UpdateAvailable {
            local_sha: if local_short.is_empty() {
                "unknown".into()
            } else {
                local_short
            },
            remote_sha: remote_short,
            commit_message,
            html_url,
        }
    }
}

pub fn check_github_update() -> UpdateCheckResult {
    let headers = "Accept: application/vnd.github+json\r\nX-GitHub-Api-Version: 2022-11-28\r\n";
    match crate::speake::winhttp_request("GET", GITHUB_API_COMMIT_URL, headers, None) {
        Ok((200..=299, body)) => parse_github_commit_json(&body, LOCAL_GIT_SHA),
        Ok((403, _)) => UpdateCheckResult::Error(
            "Limite da API do GitHub atingido (HTTP 403). Tente novamente em instantes.".into(),
        ),
        Ok((code, _)) => {
            UpdateCheckResult::Error(format!("Erro ao consultar GitHub (HTTP {code})."))
        }
        Err(e) => UpdateCheckResult::Error(format!("Falha de conexão: {e}")),
    }
}

pub fn open_url_in_browser(url: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = url;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_github_commit_detects_up_to_date() {
        let sample = r#"{
            "sha": "3fc5bda99887766554433221100aabbccddeeff0",
            "html_url": "https://github.com/brunogustavoprado/gg-opt/commit/3fc5bda",
            "commit": {
                "message": "feat(speake): bind tag to PC HWID\n\ndetails here"
            }
        }"#;
        assert_eq!(
            parse_github_commit_json(sample, "3fc5bda"),
            UpdateCheckResult::UpToDate {
                local_sha: "3fc5bda".into(),
                remote_sha: "3fc5bda".into(),
                commit_message: "feat(speake): bind tag to PC HWID".into(),
            }
        );
    }

    #[test]
    fn parse_github_commit_detects_update_available() {
        let sample = r#"{
            "sha": "abcdef1234567890",
            "html_url": "https://github.com/brunogustavoprado/gg-opt/commit/abcdef1",
            "commit": {
                "message": "feat(ui): add update checker"
            }
        }"#;
        assert_eq!(
            parse_github_commit_json(sample, "3fc5bda"),
            UpdateCheckResult::UpdateAvailable {
                local_sha: "3fc5bda".into(),
                remote_sha: "abcdef1".into(),
                commit_message: "feat(ui): add update checker".into(),
                html_url: "https://github.com/brunogustavoprado/gg-opt/commit/abcdef1".into(),
            }
        );
    }
}
