use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct GamePlaytime {
    pub game_id: String,
    pub title: String,
    pub platform: String,
    pub exe_name: String,
    pub playtime_secs: u64,
    pub last_played_unix: u64,
    pub sessions: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct UserProfilePersist {
    pub account_created: bool,
    pub display_name: String,
    pub handle: String,
    pub bio: String,
    pub avatar_data_url: String,
    pub banner_theme: String,
    pub created_unix: u64,
    pub playtime: HashMap<String, GamePlaytime>,
}

impl Default for UserProfilePersist {
    fn default() -> Self {
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "Player".to_string());
        let handle = format!(
            "@{}",
            user.to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect::<String>()
        );
        Self {
            account_created: false,
            display_name: user,
            handle,
            bio: "Gamer no GG-OPT · Performance nativa e conquistas sincronizadas.".to_string(),
            avatar_data_url: String::new(),
            banner_theme: "violet".to_string(),
            created_unix: now_unix(),
            playtime: HashMap::new(),
        }
    }
}

impl UserProfilePersist {
    pub fn path() -> PathBuf {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("GG-OPT").join("user_profile.json")
    }

    pub fn load() -> Self {
        match fs::read_to_string(Self::path()) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    pub fn save(&self) {
        let p = Self::path();
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let tmp = p.with_extension("json.tmp");
            if fs::write(&tmp, &json).is_ok() && fs::rename(&tmp, &p).is_ok() {
                return;
            }
            let _ = fs::remove_file(&tmp);
            let _ = fs::write(&p, json);
        }
    }
}

pub struct ProfileService {
    inner: Arc<Mutex<UserProfilePersist>>,
}

impl ProfileService {
    pub fn load() -> Self {
        Self {
            inner: Arc::new(Mutex::new(UserProfilePersist::load())),
        }
    }

    pub fn clone_arc(&self) -> Arc<Mutex<UserProfilePersist>> {
        Arc::clone(&self.inner)
    }

    pub fn snapshot(&self) -> UserProfilePersist {
        self.inner
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn update_profile(
        &self,
        display_name: &str,
        handle: &str,
        bio: &str,
        avatar_data_url: Option<&str>,
        banner_theme: &str,
    ) -> Result<UserProfilePersist, String> {
        let name = display_name.trim();
        if name.len() < 2 {
            return Err("Informe um nome de exibição com pelo menos 2 caracteres.".to_string());
        }
        if name.len() > 32 {
            return Err("Nome de exibição muito longo (máx. 32 caracteres).".to_string());
        }
        let clean_handle = {
            let raw: String = handle
                .trim()
                .trim_start_matches('@')
                .to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.')
                .take(24)
                .collect();
            if raw.is_empty() {
                format!(
                    "@{}",
                    name.to_ascii_lowercase()
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .take(18)
                        .collect::<String>()
                )
            } else {
                format!("@{raw}")
            }
        };
        let clean_bio: String = bio.trim().chars().take(180).collect();
        let valid_theme = match banner_theme.trim() {
            "violet" | "crimson" | "gold" | "emerald" | "cyber" => banner_theme.trim().to_string(),
            _ => "violet".to_string(),
        };

        let updated = if let Ok(mut g) = self.inner.lock() {
            g.account_created = true;
            g.display_name = name.to_string();
            g.handle = clean_handle;
            g.bio = clean_bio;
            g.banner_theme = valid_theme;
            if let Some(av) = avatar_data_url {
                if av.is_empty() || (av.starts_with("data:image/") && av.len() <= 600_000) {
                    g.avatar_data_url = av.to_string();
                }
            }
            if g.created_unix == 0 {
                g.created_unix = now_unix();
            }
            g.save();
            g.clone()
        } else {
            return Err("Erro interno ao salvar perfil.".to_string());
        };
        Ok(updated)
    }

    pub fn record_launch(&self, game_id: &str, title: &str, platform: &str, exe_name: Option<&str>) {
        if let Ok(mut g) = self.inner.lock() {
            let entry = g
                .playtime
                .entry(game_id.to_string())
                .or_insert_with(|| GamePlaytime {
                    game_id: game_id.to_string(),
                    title: title.to_string(),
                    platform: platform.to_string(),
                    exe_name: exe_name.unwrap_or("").to_string(),
                    playtime_secs: 0,
                    last_played_unix: 0,
                    sessions: 0,
                });
            entry.title = title.to_string();
            entry.platform = platform.to_string();
            if let Some(ex) = exe_name.filter(|s| !s.is_empty()) {
                entry.exe_name = ex.to_string();
            }
            entry.last_played_unix = now_unix();
            entry.sessions = entry.sessions.saturating_add(1);
            g.save();
        }
    }

    pub fn playtime_for(&self, game_id: &str) -> (u64, u64) {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.playtime.get(game_id).map(|p| (p.playtime_secs, p.last_played_unix)))
            .unwrap_or((0, 0))
    }
}

pub fn tick_running_games_playtime(
    profile_arc: &Arc<Mutex<UserProfilePersist>>,
    known_games: &[(String, String, String, String)], // (game_id, title, platform, exe_name_lower)
    interval_secs: u64,
) -> bool {
    if known_games.is_empty() {
        return false;
    }
    let running: HashSet<String> = gg_opt_win32::process::list_processes()
        .into_iter()
        .map(|p| p.name.to_ascii_lowercase())
        .collect();
    if running.is_empty() {
        return false;
    }

    let mut changed = false;
    let now = now_unix();
    let to_save = if let Ok(mut g) = profile_arc.lock() {
        for (gid, title, platform, exe_low) in known_games {
            if exe_low.is_empty() || !running.contains(exe_low) {
                continue;
            }
            let entry = g
                .playtime
                .entry(gid.clone())
                .or_insert_with(|| GamePlaytime {
                    game_id: gid.clone(),
                    title: title.clone(),
                    platform: platform.clone(),
                    exe_name: exe_low.clone(),
                    playtime_secs: 0,
                    last_played_unix: now,
                    sessions: 1,
                });
            entry.title = title.clone();
            entry.platform = platform.clone();
            entry.playtime_secs = entry.playtime_secs.saturating_add(interval_secs);
            entry.last_played_unix = now;
            changed = true;
        }
        if changed {
            Some(g.clone())
        } else {
            None
        }
    } else {
        None
    };
    if let Some(snapshot) = to_save {
        snapshot.save();
    }
    changed
}

pub fn format_playtime(secs: u64) -> String {
    if secs == 0 {
        return String::new();
    }
    if secs < 60 {
        return "< 1 min".to_string();
    }
    if secs < 3600 {
        return format!("{} min", secs / 60);
    }
    let hours = secs as f64 / 3600.0;
    if hours >= 100.0 {
        format!("{:.0}h", hours)
    } else {
        format!("{:.1}h", hours)
    }
}

pub fn compute_gamer_level(total_playtime_secs: u64, unlocked_achievements: usize) -> (u32, u32, u32) {
    let xp_time = (total_playtime_secs / 900) as u32 * 10; // 10 XP per 15 min
    let xp_ach = (unlocked_achievements as u32).saturating_mul(50);
    let total_xp = xp_time.saturating_add(xp_ach);
    const XP_PER_LEVEL: u32 = 250;
    let level = 1 + (total_xp / XP_PER_LEVEL);
    let xp_in_level = total_xp % XP_PER_LEVEL;
    (level, xp_in_level, XP_PER_LEVEL)
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
