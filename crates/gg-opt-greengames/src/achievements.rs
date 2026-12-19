use crate::{clean_title_for_cover_search, slugify_id};
use gg_opt_win32::speake::winhttp_download_bytes;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AchievementDef {
    pub api_name: String,
    pub display_name: String,
    pub description: String,
    pub icon_url: String,
    pub global_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameAchievementSchema {
    pub game_id: String,
    pub app_id: u64,
    pub title: String,
    pub achievements: Vec<AchievementDef>,
    pub fetched_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnlockedAchievement {
    pub api_name: String,
    pub unlocked_unix: u64,
    pub source_file: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AchievementUnlockToast {
    pub game_id: String,
    pub game_title: String,
    pub api_name: String,
    pub display_name: String,
    pub description: String,
    pub icon_url: String,
    pub global_pct: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AchievementViewItem {
    pub api_name: String,
    pub display_name: String,
    pub description: String,
    pub icon_url: String,
    pub global_pct: f32,
    pub unlocked: bool,
    pub unlocked_unix: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameAchievementsSnapshot {
    pub game_id: String,
    pub app_id: Option<u64>,
    pub loading: bool,
    pub total: usize,
    pub unlocked_count: usize,
    pub pct: f32,
    pub save_paths_found: Vec<String>,
    pub items: Vec<AchievementViewItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct AchievementsPersist {
    schemas: HashMap<String, GameAchievementSchema>,
    unlocked: HashMap<String, HashMap<String, UnlockedAchievement>>,
}

impl AchievementsPersist {
    fn path() -> PathBuf {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("GG-OPT").join("green_achievements.json")
    }

    fn load() -> Self {
        match fs::read_to_string(Self::path()) {
            Ok(raw) => serde_json::from_str(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        }
    }

    fn save(&self) {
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

struct AchievementsShared {
    persist: AchievementsPersist,
    in_flight: HashSet<String>,
    failed: HashSet<String>,
    save_paths: HashMap<String, Vec<String>>,
    file_mtimes: HashMap<PathBuf, (u64, u64)>,
    pending_toasts: VecDeque<AchievementUnlockToast>,
}

pub struct AchievementsManager {
    shared: Arc<Mutex<AchievementsShared>>,
}

impl AchievementsManager {
    pub fn new() -> Self {
        let persist = AchievementsPersist::load();
        Self {
            shared: Arc::new(Mutex::new(AchievementsShared {
                persist,
                in_flight: HashSet::new(),
                failed: HashSet::new(),
                save_paths: HashMap::new(),
                file_mtimes: HashMap::new(),
                pending_toasts: VecDeque::new(),
            })),
        }
    }

    /// Ensures the Steam achievement schema for `game_id` is fetched asynchronously by game title.
    pub fn ensure_schema_async(&self, game_id: &str, title: &str, install_dir: Option<String>) {
        let should_fetch = if let Ok(mut g) = self.shared.lock() {
            if g.persist.schemas.contains_key(game_id)
                || g.in_flight.contains(game_id)
                || g.failed.contains(game_id)
                || g.in_flight.len() >= 3
            {
                false
            } else {
                g.in_flight.insert(game_id.to_string());
                true
            }
        } else {
            false
        };

        if !should_fetch {
            return;
        }

        let shared = Arc::clone(&self.shared);
        let gid = game_id.to_string();
        let title_owned = title.to_string();
        std::thread::spawn(move || {
            let fetched = fetch_steam_achievements_for_title(&gid, &title_owned);
            let mut to_save = None;
            if let Ok(mut g) = shared.lock() {
                g.in_flight.remove(&gid);
                match fetched {
                    Some(schema) => {
                        let app_id = schema.app_id;
                        g.persist.schemas.insert(gid.clone(), schema);
                        // Immediately sync local save files once schema is known
                        sync_game_saves_locked(
                            &mut g,
                            &gid,
                            app_id,
                            &title_owned,
                            install_dir.as_deref(),
                            false,
                        );
                        to_save = Some(g.persist.clone());
                    }
                    None => {
                        g.failed.insert(gid);
                    }
                }
            }
            if let Some(p) = to_save {
                p.save();
            }
        });
    }

    /// Scans local save/achievement files for a game and unlocks any newly earned achievements.
    pub fn sync_game_saves(
        &self,
        game_id: &str,
        title: &str,
        install_dir: Option<&str>,
        emit_toasts: bool,
    ) -> usize {
        let mut to_save = None;
        let newly_unlocked = if let Ok(mut g) = self.shared.lock() {
            let app_id = g
                .persist
                .schemas
                .get(game_id)
                .map(|s| s.app_id)
                .unwrap_or(0);
            let count = sync_game_saves_locked(
                &mut g,
                game_id,
                app_id,
                title,
                install_dir,
                emit_toasts,
            );
            if count > 0 {
                to_save = Some(g.persist.clone());
            }
            count
        } else {
            0
        };
        if let Some(p) = to_save {
            p.save();
        }
        newly_unlocked
    }

    pub fn snapshot_for_game(&self, game_id: &str) -> GameAchievementsSnapshot {
        if let Ok(g) = self.shared.lock() {
            let loading = g.in_flight.contains(game_id);
            let save_paths_found = g.save_paths.get(game_id).cloned().unwrap_or_default();
            if let Some(schema) = g.persist.schemas.get(game_id) {
                let unlocked_map = g.persist.unlocked.get(game_id);
                let mut items: Vec<AchievementViewItem> = schema
                    .achievements
                    .iter()
                    .map(|a| {
                        let u = unlocked_map.and_then(|m| {
                            m.get(&a.api_name)
                                .or_else(|| m.get(&a.api_name.to_ascii_lowercase()))
                        });
                        AchievementViewItem {
                            api_name: a.api_name.clone(),
                            display_name: a.display_name.clone(),
                            description: a.description.clone(),
                            icon_url: a.icon_url.clone(),
                            global_pct: a.global_pct,
                            unlocked: u.is_some(),
                            unlocked_unix: u.map(|x| x.unlocked_unix).unwrap_or(0),
                        }
                    })
                    .collect();
                // Sort unlocked first, then by highest global completion %
                items.sort_by(|a, b| {
                    b.unlocked
                        .cmp(&a.unlocked)
                        .then_with(|| b.global_pct.total_cmp(&a.global_pct))
                });
                let total = items.len();
                let unlocked_count = items.iter().filter(|i| i.unlocked).count();
                let pct = if total > 0 {
                    (unlocked_count as f32 / total as f32) * 100.0
                } else {
                    0.0
                };
                return GameAchievementsSnapshot {
                    game_id: game_id.to_string(),
                    app_id: Some(schema.app_id),
                    loading,
                    total,
                    unlocked_count,
                    pct,
                    save_paths_found,
                    items,
                };
            }
            return GameAchievementsSnapshot {
                game_id: game_id.to_string(),
                app_id: None,
                loading,
                total: 0,
                unlocked_count: 0,
                pct: 0.0,
                save_paths_found,
                items: Vec::new(),
            };
        }
        GameAchievementsSnapshot {
            game_id: game_id.to_string(),
            app_id: None,
            loading: false,
            total: 0,
            unlocked_count: 0,
            pct: 0.0,
            save_paths_found: Vec::new(),
            items: Vec::new(),
        }
    }

    pub fn summary_counts(&self) -> HashMap<String, (usize, usize)> {
        let mut out = HashMap::new();
        if let Ok(g) = self.shared.lock() {
            for (gid, schema) in &g.persist.schemas {
                let total = schema.achievements.len();
                let unlocked = g
                    .persist
                    .unlocked
                    .get(gid)
                    .map(|m| m.len().min(total))
                    .unwrap_or(0);
                out.insert(gid.clone(), (unlocked, total));
            }
        }
        out
    }

    pub fn drain_unlock_toasts(&self) -> Vec<AchievementUnlockToast> {
        if let Ok(mut g) = self.shared.lock() {
            g.pending_toasts.drain(..).collect()
        } else {
            Vec::new()
        }
    }

    pub fn export_unlocked_records(&self) -> Vec<(String, String, u64, String)> {
        let mut out = Vec::new();
        if let Ok(g) = self.shared.lock() {
            for (gid, map) in &g.persist.unlocked {
                for u in map.values() {
                    out.push((
                        gid.clone(),
                        u.api_name.clone(),
                        u.unlocked_unix,
                        u.source_file.clone(),
                    ));
                }
            }
        }
        out
    }

    pub fn merge_cloud_unlocked(&self, records: Vec<(String, String, u64, String)>) -> usize {
        let mut added = 0usize;
        if let Ok(mut g) = self.shared.lock() {
            for (gid, api_name, unlocked_unix, source_file) in records {
                let entry = g.persist.unlocked.entry(gid).or_default();
                let key = api_name.to_ascii_lowercase();
                if !entry.contains_key(&key) {
                    entry.insert(
                        key,
                        UnlockedAchievement {
                            api_name,
                            unlocked_unix,
                            source_file: if source_file.is_empty() {
                                "supabase_cloud".to_string()
                            } else {
                                source_file
                            },
                        },
                    );
                    added += 1;
                }
            }
            if added > 0 {
                g.persist.save();
            }
        }
        added
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sync_game_saves_locked(
    g: &mut AchievementsShared,
    game_id: &str,
    app_id: u64,
    title: &str,
    install_dir: Option<&str>,
    emit_toasts: bool,
) -> usize {
    let candidates = discover_achievement_save_files(app_id, title, install_dir);
    g.save_paths.insert(
        game_id.to_string(),
        candidates
            .iter()
            .map(|p| p.to_string_lossy().into_owned())
            .collect(),
    );

    let mut found_unlocks: Vec<(String, u64, String)> = Vec::new();
    for path in candidates {
        // Skip reading & parsing if file metadata (mtime + size) has not changed since last check
        if let Ok(meta) = fs::metadata(&path) {
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let stamp = (mtime, meta.len());
            if g.file_mtimes.get(&path).copied() == Some(stamp) {
                continue;
            }
            g.file_mtimes.insert(path.clone(), stamp);
        }
        if let Ok(content) = fs::read_to_string(&path) {
            let src = path.to_string_lossy().into_owned();
            let parsed = if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("json"))
                .unwrap_or(false)
            {
                parse_achievements_json(&content)
            } else {
                parse_achievements_ini(&content)
            };
            for (api, ts) in parsed {
                found_unlocks.push((api, ts, src.clone()));
            }
        }
    }

    if found_unlocks.is_empty() {
        return 0;
    }

    let schema_opt = g.persist.schemas.get(game_id).cloned();
    let entry = g
        .persist
        .unlocked
        .entry(game_id.to_string())
        .or_default();

    let mut newly_added = 0usize;
    for (api_name, ts, src) in found_unlocks {
        let key_low = api_name.to_ascii_lowercase();
        let already = entry.contains_key(&api_name)
            || entry.keys().any(|k| k.eq_ignore_ascii_case(&key_low));
        if already {
            continue;
        }
        let unlocked_unix = if ts > 0 { ts } else { now_unix() };
        entry.insert(
            api_name.clone(),
            UnlockedAchievement {
                api_name: api_name.clone(),
                unlocked_unix,
                source_file: src,
            },
        );
        newly_added += 1;

        if emit_toasts {
            let def = schema_opt.as_ref().and_then(|s| {
                s.achievements
                    .iter()
                    .find(|a| a.api_name.eq_ignore_ascii_case(&api_name))
            });
            g.pending_toasts.push_back(AchievementUnlockToast {
                game_id: game_id.to_string(),
                game_title: title.to_string(),
                api_name: api_name.clone(),
                display_name: def
                    .map(|d| d.display_name.clone())
                    .unwrap_or_else(|| prettify_api_name(&api_name)),
                description: def.map(|d| d.description.clone()).unwrap_or_default(),
                icon_url: def.map(|d| d.icon_url.clone()).unwrap_or_default(),
                global_pct: def.map(|d| d.global_pct).unwrap_or(0.0),
            });
            if g.pending_toasts.len() > 20 {
                g.pending_toasts.pop_front();
            }
        }
    }
    newly_added
}

/// Discovers standard Steam/GOG/standalone achievement & save files on Windows.
pub fn discover_achievement_save_files(
    app_id: u64,
    title: &str,
    install_dir: Option<&str>,
) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    let mut push_if_file = |p: PathBuf| {
        if p.is_file() && !paths.contains(&p) {
            paths.push(p);
        }
    };

    if app_id > 0 {
        let id_str = app_id.to_string();
        if let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) {
            let ap = PathBuf::from(appdata);
            push_if_file(ap.join("Goldberg SteamEmu Saves").join(&id_str).join("achievements.json"));
            push_if_file(ap.join("GSE Saves").join(&id_str).join("achievements.json"));
            push_if_file(ap.join("Steam").join("CODEX").join(&id_str).join("achievements.ini"));
            push_if_file(ap.join("EMPRESS").join(&id_str).join("remote").join("achievements.json"));
        }
        if let Some(pub_dir) = std::env::var_os("PUBLIC").filter(|v| !v.is_empty()) {
            let pd = PathBuf::from(pub_dir).join("Documents").join("Steam");
            push_if_file(pd.join("CODEX").join(&id_str).join("achievements.ini"));
            push_if_file(pd.join("RUNE").join(&id_str).join("achievements.ini"));
        }
        if let Some(prog_data) = std::env::var_os("ProgramData").filter(|v| !v.is_empty()) {
            let pr = PathBuf::from(prog_data).join("Steam");
            push_if_file(pr.join("RLD!").join(&id_str).join("achievements.ini"));
            push_if_file(pr.join("CODEX").join(&id_str).join("achievements.ini"));
        }
    }

    if let Some(dir) = install_dir.filter(|s| !s.trim().is_empty()) {
        let base = Path::new(dir);
        push_if_file(base.join("achievements.json"));
        push_if_file(base.join("achievements.ini"));
        push_if_file(base.join("steam_settings").join("achievements.json"));
        push_if_file(base.join("Profile").join("achievements.ini"));
    }

    let clean = clean_title_for_cover_search(title);
    let slug = slugify_id(&clean);
    if let Some(profile) = std::env::var_os("USERPROFILE").filter(|v| !v.is_empty()) {
        let docs = PathBuf::from(profile).join("Documents");
        for sub in [&clean, &slug] {
            push_if_file(docs.join("My Games").join(sub).join("achievements.json"));
            push_if_file(docs.join("My Games").join(sub).join("achievements.ini"));
            push_if_file(docs.join(sub).join("achievements.json"));
        }
    }

    paths
}

/// Parses Goldberg / GSE / generic JSON achievement files.
pub fn parse_achievements_json(raw: &str) -> Vec<(String, u64)> {
    let cleaned = raw.trim().trim_start_matches('\u{FEFF}');
    let Ok(val) = serde_json::from_str::<serde_json::Value>(cleaned) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(map) = val.as_object() {
        for (k, v) in map {
            let earned = v
                .get("earned")
                .and_then(|x| x.as_bool())
                .or_else(|| v.get("achieved").and_then(|x| x.as_bool()))
                .or_else(|| v.get("achieved").and_then(|x| x.as_u64()).map(|n| n > 0))
                .or_else(|| v.as_bool())
                .unwrap_or(false);
            if earned {
                let ts = v
                    .get("earned_time")
                    .or_else(|| v.get("unlock_time"))
                    .or_else(|| v.get("unlocktime"))
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0);
                out.push((k.clone(), ts));
            }
        }
    } else if let Some(arr) = val.as_array() {
        for item in arr {
            let name = item
                .get("name")
                .or_else(|| item.get("id"))
                .or_else(|| item.get("api_name"))
                .and_then(|x| x.as_str());
            let earned = item
                .get("earned")
                .and_then(|x| x.as_bool())
                .or_else(|| item.get("achieved").and_then(|x| x.as_bool()))
                .or_else(|| item.get("achieved").and_then(|x| x.as_u64()).map(|n| n > 0))
                .unwrap_or(false);
            if let (Some(n), true) = (name, earned) {
                let ts = item
                    .get("earned_time")
                    .or_else(|| item.get("unlock_time"))
                    .and_then(|x| x.as_u64())
                    .unwrap_or(0);
                out.push((n.to_string(), ts));
            }
        }
    }
    out
}

/// Parses CODEX / RUNE / RLD! INI achievement files.
pub fn parse_achievements_ini(raw: &str) -> Vec<(String, u64)> {
    let mut out = Vec::new();
    let mut current_section = String::new();
    let mut achieved = false;
    let mut unlock_time = 0u64;

    let flush = |sec: &str, ach: bool, ts: u64, dest: &mut Vec<(String, u64)>| {
        if ach && !sec.is_empty() && !sec.eq_ignore_ascii_case("SteamAchievements") {
            dest.push((sec.to_string(), ts));
        }
    };

    for line in raw.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with(';') || t.starts_with('#') {
            continue;
        }
        if t.starts_with('[') && t.ends_with(']') {
            flush(&current_section, achieved, unlock_time, &mut out);
            current_section = t[1..t.len() - 1].trim().to_string();
            achieved = false;
            unlock_time = 0;
            continue;
        }
        if let Some((k, v)) = t.split_once('=') {
            let kl = k.trim().to_ascii_lowercase();
            let vt = v.trim();
            if kl == "achieved" || kl == "unlocked" {
                if vt == "1" || vt.eq_ignore_ascii_case("true") {
                    achieved = true;
                } else if kl == "unlocked" && vt.contains(',') {
                    for part in vt.split(',') {
                        let p = part.trim();
                        if !p.is_empty() {
                            out.push((p.to_string(), 0));
                        }
                    }
                }
            } else if kl == "unlocktime" || kl == "curprogress_time" || kl == "earned_time" {
                unlock_time = vt.parse::<u64>().unwrap_or(0);
            }
        }
    }
    flush(&current_section, achieved, unlock_time, &mut out);
    out
}

pub fn prettify_api_name(api: &str) -> String {
    let trimmed = api
        .trim()
        .trim_start_matches("ACH_")
        .trim_start_matches("ACHIEVEMENT_")
        .trim_start_matches("NEW_ACHIEVEMENT_");
    let words: Vec<String> = trimmed
        .split(['_', '-', '.'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => {
                    let mut s = first.to_uppercase().to_string();
                    s.push_str(&chars.as_str().to_ascii_lowercase());
                    s
                }
                None => String::new(),
            }
        })
        .collect();
    if words.is_empty() {
        api.to_string()
    } else {
        words.join(" ")
    }
}

#[derive(Deserialize)]
struct SteamGlobalPctResp {
    achievementpercentages: Option<SteamGlobalPctInner>,
}

#[derive(Deserialize)]
struct SteamGlobalPctInner {
    #[serde(default)]
    achievements: Vec<SteamGlobalPctRow>,
}

#[derive(Deserialize)]
struct SteamGlobalPctRow {
    name: String,
    #[serde(default)]
    percent: f64,
}

fn fetch_steam_achievements_for_title(
    game_id: &str,
    title: &str,
) -> Option<GameAchievementSchema> {
    let app_id = crate::lookup_steam_app_id(title)?;
    let url = format!(
        "https://api.steampowered.com/ISteamUserStats/GetGlobalAchievementPercentagesForApp/v2/?gameid={app_id}"
    );
    let (status, bytes) = winhttp_download_bytes(&url, "Accept: application/json,*/*\r\n").ok()?;
    if !(200..=299).contains(&status) {
        return None;
    }
    let parsed: SteamGlobalPctResp = serde_json::from_slice(&bytes).ok()?;
    let rows = parsed.achievementpercentages?.achievements;
    if rows.is_empty() {
        return None;
    }

    let achievements: Vec<AchievementDef> = rows
        .into_iter()
        .map(|r| AchievementDef {
            display_name: prettify_api_name(&r.name),
            api_name: r.name,
            description: String::new(),
            icon_url: String::new(),
            global_pct: (r.percent as f32).clamp(0.0, 100.0),
        })
        .collect();

    Some(GameAchievementSchema {
        game_id: game_id.to_string(),
        app_id,
        title: title.to_string(),
        achievements,
        fetched_unix: now_unix(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_goldberg_json_and_codex_ini_unlocks() {
        let json = r#"{
            "ACH_FIRST_BLOOD": { "earned": true, "earned_time": 1712345678 },
            "ACH_LOCKED": { "earned": false, "earned_time": 0 }
        }"#;
        let res = parse_achievements_json(json);
        assert_eq!(res.len(), 1);
        assert_eq!(res[0].0, "ACH_FIRST_BLOOD");
        assert_eq!(res[0].1, 1712345678);

        let ini = r#"
[SteamAchievements]
Count=2

[ACH_BOSS_1]
Achieved=1
UnlockTime=1712000000

[ACH_SECRET]
Achieved=0
"#;
        let res2 = parse_achievements_ini(ini);
        assert_eq!(res2.len(), 1);
        assert_eq!(res2[0].0, "ACH_BOSS_1");
        assert_eq!(res2[0].1, 1712000000);
    }

    #[test]
    fn prettify_api_name_formats_readable_title() {
        assert_eq!(prettify_api_name("ACH_FIRST_VICTORY"), "First Victory");
        assert_eq!(prettify_api_name("beat_chapter_one"), "Beat Chapter One");
    }
}
