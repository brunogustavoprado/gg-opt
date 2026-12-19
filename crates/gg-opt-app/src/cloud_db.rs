use crate::profile::{GamePlaytime, UserProfilePersist};
use gg_opt_win32::speake::winhttp_request;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

const SUPABASE_URL: &str = "https://gzpyombzlkmmzzxpfhgd.supabase.co";
const SUPABASE_ANON_KEY: &str = "sb_publishable_ryJeFYLb4XmA50UjdV8QrA_lbKSXgOZ";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct CloudSession {
    pub user_id: String,
    pub email: String,
    pub access_token: String,
    pub refresh_token: String,
    pub expires_at_unix: u64,
}

impl CloudSession {
    fn path() -> PathBuf {
        let base = std::env::var_os("ProgramData")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        base.join("GG-OPT").join("cloud_session.json")
    }

    pub fn load() -> Option<Self> {
        let raw = fs::read_to_string(Self::path()).ok()?;
        let s: Self = serde_json::from_str(&raw).ok()?;
        if s.user_id.is_empty() || s.refresh_token.is_empty() {
            None
        } else {
            Some(s)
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

    pub fn clear_disk() {
        let _ = fs::remove_file(Self::path());
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AuthStatusDto {
    pub signed_in: bool,
    pub email: String,
    pub user_id: String,
    pub last_sync_unix: u64,
    pub sync_status: String,
}

struct CloudState {
    session: Option<CloudSession>,
    last_sync_unix: u64,
    sync_status: String,
}

#[derive(Clone)]
pub struct CloudDbService {
    inner: Arc<Mutex<CloudState>>,
}

impl CloudDbService {
    pub fn load() -> Self {
        let session = CloudSession::load();
        let sync_status = if session.is_some() {
            "Conectado ao GG-OPT Cloud".to_string()
        } else {
            "Modo offline (entre para sincronizar na nuvem)".to_string()
        };
        Self {
            inner: Arc::new(Mutex::new(CloudState {
                session,
                last_sync_unix: 0,
                sync_status,
            })),
        }
    }

    pub fn status(&self) -> AuthStatusDto {
        if let Ok(g) = self.inner.lock() {
            if let Some(ref s) = g.session {
                return AuthStatusDto {
                    signed_in: true,
                    email: s.email.clone(),
                    user_id: s.user_id.clone(),
                    last_sync_unix: g.last_sync_unix,
                    sync_status: g.sync_status.clone(),
                };
            }
            return AuthStatusDto {
                signed_in: false,
                email: String::new(),
                user_id: String::new(),
                last_sync_unix: g.last_sync_unix,
                sync_status: g.sync_status.clone(),
            };
        }
        AuthStatusDto {
            signed_in: false,
            email: String::new(),
            user_id: String::new(),
            last_sync_unix: 0,
            sync_status: "Indisponível".to_string(),
        }
    }

    pub fn is_signed_in(&self) -> bool {
        self.inner
            .lock()
            .map(|g| g.session.is_some())
            .unwrap_or(false)
    }

    fn set_status(&self, msg: &str, synced: bool) {
        if let Ok(mut g) = self.inner.lock() {
            g.sync_status = msg.to_string();
            if synced {
                g.last_sync_unix = now_unix();
            }
        }
    }

    fn auth_headers(access_token: Option<&str>, prefer_upsert: bool) -> String {
        let mut h = format!(
            "apikey: {SUPABASE_ANON_KEY}\r\nContent-Type: application/json\r\nAccept: application/json\r\n"
        );
        if let Some(tok) = access_token {
            h.push_str(&format!("Authorization: Bearer {tok}\r\n"));
        }
        if prefer_upsert {
            h.push_str("Prefer: resolution=merge-duplicates,return=minimal\r\n");
        }
        h
    }

    /// Ensures we have a fresh JWT `access_token`, refreshing via `refresh_token` if needed.
    pub fn ensure_session(&self) -> Result<CloudSession, String> {
        let cur = self
            .inner
            .lock()
            .ok()
            .and_then(|g| g.session.clone())
            .ok_or_else(|| "Usuário não está logado.".to_string())?;

        if cur.expires_at_unix > now_unix().saturating_add(90) && !cur.access_token.is_empty() {
            return Ok(cur);
        }

        let url = format!("{SUPABASE_URL}/auth/v1/token?grant_type=refresh_token");
        let body = serde_json::json!({ "refresh_token": cur.refresh_token }).to_string();
        let (code, resp) = winhttp_request("POST", &url, &Self::auth_headers(None, false), Some(&body))?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }
        let refreshed = parse_auth_session(&resp, &cur.email)?;
        refreshed.save();
        if let Ok(mut g) = self.inner.lock() {
            g.session = Some(refreshed.clone());
        }
        Ok(refreshed)
    }

    pub fn sign_up(
        &self,
        email: &str,
        password: &str,
        display_name: &str,
    ) -> Result<(Option<CloudSession>, String), String> {
        let em = email.trim().to_ascii_lowercase();
        if !em.contains('@') || em.len() < 5 {
            return Err("Informe um e-mail válido.".to_string());
        }
        if password.len() < 6 {
            return Err("A senha precisa ter pelo menos 6 caracteres.".to_string());
        }
        let url = format!("{SUPABASE_URL}/auth/v1/signup");
        let body = serde_json::json!({
            "email": em,
            "password": password,
            "data": { "display_name": display_name.trim() }
        })
        .to_string();
        let (code, resp) = winhttp_request("POST", &url, &Self::auth_headers(None, false), Some(&body))?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }

        if let Ok(sess) = parse_auth_session(&resp, &em) {
            sess.save();
            if let Ok(mut g) = self.inner.lock() {
                g.session = Some(sess.clone());
                g.sync_status = format!("Conta criada e sincronizada ({em})");
                g.last_sync_unix = now_unix();
            }
            Ok((Some(sess), "Conta criada e sincronizada na nuvem!".to_string()))
        } else {
            Ok((
                None,
                "Conta criada! Verifique seu e-mail para confirmar o cadastro e depois clique em Entrar."
                    .to_string(),
            ))
        }
    }

    pub fn sign_in(&self, email: &str, password: &str) -> Result<CloudSession, String> {
        let em = email.trim().to_ascii_lowercase();
        if !em.contains('@') || password.is_empty() {
            return Err("Informe e-mail e senha.".to_string());
        }
        let url = format!("{SUPABASE_URL}/auth/v1/token?grant_type=password");
        let body = serde_json::json!({ "email": em, "password": password }).to_string();
        let (code, resp) = winhttp_request("POST", &url, &Self::auth_headers(None, false), Some(&body))?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }
        let sess = parse_auth_session(&resp, &em)?;
        sess.save();
        if let Ok(mut g) = self.inner.lock() {
            g.session = Some(sess.clone());
            g.sync_status = format!("Conectado ({em})");
            g.last_sync_unix = now_unix();
        }
        Ok(sess)
    }

    pub fn sign_out(&self) {
        let token = if let Ok(mut g) = self.inner.lock() {
            let tok = g.session.as_ref().map(|s| s.access_token.clone());
            g.session = None;
            g.sync_status = "Desconectado (modo offline)".to_string();
            tok
        } else {
            None
        };
        CloudSession::clear_disk();
        if let Some(access_token) = token {
            std::thread::spawn(move || {
                let url = format!("{SUPABASE_URL}/auth/v1/logout");
                let _ = winhttp_request(
                    "POST",
                    &url,
                    &Self::auth_headers(Some(&access_token), false),
                    None,
                );
            });
        }
    }

    // ---------------- Cloud Tables Push & Pull ----------------

    pub fn push_profile(&self, prof: &UserProfilePersist, user_tag: &str) -> Result<(), String> {
        let sess = self.ensure_session()?;
        let url = format!("{SUPABASE_URL}/rest/v1/user_profiles?on_conflict=user_id");
        let body = serde_json::json!([{
            "user_id": sess.user_id,
            "display_name": prof.display_name,
            "handle": prof.handle,
            "user_tag": user_tag,
            "bio": prof.bio,
            "avatar_data_url": prof.avatar_data_url,
            "banner_theme": prof.banner_theme,
        }])
        .to_string();
        let (code, resp) = winhttp_request(
            "POST",
            &url,
            &Self::auth_headers(Some(&sess.access_token), true),
            Some(&body),
        )?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }
        self.set_status("Perfil sincronizado na nuvem", true);
        Ok(())
    }

    pub fn pull_profile(&self) -> Result<Option<CloudProfileRow>, String> {
        let sess = self.ensure_session()?;
        let url = format!(
            "{SUPABASE_URL}/rest/v1/user_profiles?user_id=eq.{}&select=*&limit=1",
            sess.user_id
        );
        let (code, resp) = winhttp_request(
            "GET",
            &url,
            &Self::auth_headers(Some(&sess.access_token), false),
            None,
        )?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }
        let rows: Vec<CloudProfileRow> = serde_json::from_str(&resp).unwrap_or_default();
        Ok(rows.into_iter().next())
    }

    pub fn push_playtime_batch(&self, items: &[GamePlaytime]) -> Result<(), String> {
        if items.is_empty() {
            return Ok(());
        }
        let sess = self.ensure_session()?;
        let url = format!("{SUPABASE_URL}/rest/v1/user_game_playtime?on_conflict=user_id,game_id");
        let payload: Vec<serde_json::Value> = items
            .iter()
            .map(|gp| {
                serde_json::json!({
                    "user_id": sess.user_id,
                    "game_id": gp.game_id,
                    "title": gp.title,
                    "platform": gp.platform,
                    "exe_name": gp.exe_name,
                    "playtime_secs": gp.playtime_secs,
                    "sessions": gp.sessions,
                    "last_played_unix": gp.last_played_unix,
                })
            })
            .collect();
        let body = serde_json::to_string(&payload).unwrap_or_else(|_| "[]".to_string());
        let (code, resp) = winhttp_request(
            "POST",
            &url,
            &Self::auth_headers(Some(&sess.access_token), true),
            Some(&body),
        )?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }
        self.set_status("Horas jogadas sincronizadas", true);
        Ok(())
    }

    pub fn pull_playtime(&self) -> Result<Vec<GamePlaytime>, String> {
        let sess = self.ensure_session()?;
        let url = format!(
            "{SUPABASE_URL}/rest/v1/user_game_playtime?user_id=eq.{}&select=*",
            sess.user_id
        );
        let (code, resp) = winhttp_request(
            "GET",
            &url,
            &Self::auth_headers(Some(&sess.access_token), false),
            None,
        )?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }
        let rows: Vec<GamePlaytime> = serde_json::from_str(&resp).unwrap_or_default();
        Ok(rows)
    }

    pub fn push_achievements_batch(
        &self,
        records: &[(String, String, u64, String)],
    ) -> Result<(), String> {
        if records.is_empty() {
            return Ok(());
        }
        let sess = self.ensure_session()?;
        let url = format!(
            "{SUPABASE_URL}/rest/v1/user_achievements?on_conflict=user_id,game_id,api_name"
        );
        let payload: Vec<serde_json::Value> = records
            .iter()
            .map(|(gid, api, ts, src)| {
                serde_json::json!({
                    "user_id": sess.user_id,
                    "game_id": gid,
                    "api_name": api,
                    "unlocked_unix": ts,
                    "source_file": src,
                })
            })
            .collect();
        let body = serde_json::to_string(&payload).unwrap_or_else(|_| "[]".to_string());
        let (code, resp) = winhttp_request(
            "POST",
            &url,
            &Self::auth_headers(Some(&sess.access_token), true),
            Some(&body),
        )?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }
        Ok(())
    }

    pub fn pull_achievements(&self) -> Result<Vec<(String, String, u64, String)>, String> {
        let sess = self.ensure_session()?;
        let url = format!(
            "{SUPABASE_URL}/rest/v1/user_achievements?user_id=eq.{}&select=game_id,api_name,unlocked_unix,source_file",
            sess.user_id
        );
        let (code, resp) = winhttp_request(
            "GET",
            &url,
            &Self::auth_headers(Some(&sess.access_token), false),
            None,
        )?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }
        #[derive(Deserialize)]
        struct Row {
            game_id: String,
            api_name: String,
            #[serde(default)]
            unlocked_unix: u64,
            #[serde(default)]
            source_file: String,
        }
        let rows: Vec<Row> = serde_json::from_str(&resp).unwrap_or_default();
        Ok(rows
            .into_iter()
            .map(|r| (r.game_id, r.api_name, r.unlocked_unix, r.source_file))
            .collect())
    }

    pub fn set_favorite_cloud(&self, game_id: &str, add: bool) -> Result<(), String> {
        let sess = self.ensure_session()?;
        if add {
            let url = format!("{SUPABASE_URL}/rest/v1/user_favorites?on_conflict=user_id,game_id");
            let body = serde_json::json!([{ "user_id": sess.user_id, "game_id": game_id }]).to_string();
            let (code, resp) = winhttp_request(
                "POST",
                &url,
                &Self::auth_headers(Some(&sess.access_token), true),
                Some(&body),
            )?;
            if !(200..=299).contains(&code) {
                return Err(extract_supabase_error(&resp, code));
            }
        } else {
            let url = format!(
                "{SUPABASE_URL}/rest/v1/user_favorites?user_id=eq.{}&game_id=eq.{}",
                sess.user_id,
                url_encode_simple(game_id)
            );
            let (code, resp) = winhttp_request(
                "DELETE",
                &url,
                &Self::auth_headers(Some(&sess.access_token), false),
                None,
            )?;
            if !(200..=299).contains(&code) {
                return Err(extract_supabase_error(&resp, code));
            }
        }
        Ok(())
    }

    pub fn pull_favorites(&self) -> Result<HashSet<String>, String> {
        let sess = self.ensure_session()?;
        let url = format!(
            "{SUPABASE_URL}/rest/v1/user_favorites?user_id=eq.{}&select=game_id",
            sess.user_id
        );
        let (code, resp) = winhttp_request(
            "GET",
            &url,
            &Self::auth_headers(Some(&sess.access_token), false),
            None,
        )?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }
        #[derive(Deserialize)]
        struct Row {
            game_id: String,
        }
        let rows: Vec<Row> = serde_json::from_str(&resp).unwrap_or_default();
        Ok(rows.into_iter().map(|r| r.game_id).collect())
    }

    pub fn push_favorites_batch(&self, favs: &HashSet<String>) -> Result<(), String> {
        if favs.is_empty() {
            return Ok(());
        }
        let sess = self.ensure_session()?;
        let url = format!("{SUPABASE_URL}/rest/v1/user_favorites?on_conflict=user_id,game_id");
        let payload: Vec<serde_json::Value> = favs
            .iter()
            .map(|gid| serde_json::json!({ "user_id": sess.user_id, "game_id": gid }))
            .collect();
        let body = serde_json::to_string(&payload).unwrap_or_else(|_| "[]".to_string());
        let (code, resp) = winhttp_request(
            "POST",
            &url,
            &Self::auth_headers(Some(&sess.access_token), true),
            Some(&body),
        )?;
        if !(200..=299).contains(&code) {
            return Err(extract_supabase_error(&resp, code));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct CloudProfileRow {
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub handle: String,
    #[serde(default)]
    pub bio: String,
    #[serde(default)]
    pub avatar_data_url: String,
    #[serde(default)]
    pub banner_theme: String,
}

pub fn merge_playtime_maps(
    local: &mut HashMap<String, GamePlaytime>,
    cloud: Vec<GamePlaytime>,
) -> bool {
    let mut changed = false;
    for cg in cloud {
        match local.get_mut(&cg.game_id) {
            Some(loc) => {
                if cg.playtime_secs > loc.playtime_secs {
                    loc.playtime_secs = cg.playtime_secs;
                    changed = true;
                }
                if cg.last_played_unix > loc.last_played_unix {
                    loc.last_played_unix = cg.last_played_unix;
                    changed = true;
                }
                if cg.sessions > loc.sessions {
                    loc.sessions = cg.sessions;
                    changed = true;
                }
            }
            None => {
                local.insert(cg.game_id.clone(), cg);
                changed = true;
            }
        }
    }
    changed
}

fn parse_auth_session(resp: &str, fallback_email: &str) -> Result<CloudSession, String> {
    let v: serde_json::Value =
        serde_json::from_str(resp).map_err(|e| format!("Resposta inválida do servidor: {e}"))?;
    let access_token = v
        .get("access_token")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let refresh_token = v
        .get("refresh_token")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let user_id = v
        .get("user")
        .and_then(|u| u.get("id"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let email = v
        .get("user")
        .and_then(|u| u.get("email"))
        .and_then(|x| x.as_str())
        .unwrap_or(fallback_email)
        .to_string();
    let expires_in = v.get("expires_in").and_then(|x| x.as_u64()).unwrap_or(3600);
    if access_token.is_empty() || user_id.is_empty() {
        return Err("Sessão não retornada (confirmação de e-mail pendente?).".to_string());
    }
    Ok(CloudSession {
        user_id,
        email,
        access_token,
        refresh_token,
        expires_at_unix: now_unix().saturating_add(expires_in),
    })
}

fn extract_supabase_error(resp: &str, code: u16) -> String {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(resp) {
        for k in ["error_description", "msg", "message", "error"] {
            if let Some(s) = v.get(k).and_then(|x| x.as_str()).filter(|s| !s.is_empty()) {
                return format!("Servidor ({code}): {s}");
            }
        }
    }
    format!("Erro de conexão com a nuvem (HTTP {code}).")
}

fn url_encode_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
