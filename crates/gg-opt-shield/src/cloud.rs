use crate::types::CloudVerdict;
use gg_opt_win32::speake::http_request;
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_CACHE_ENTRIES: usize = 5000;
const MB_API_URL: &str = "https://mb-api.abuse.ch/api/v1/";
const VT_API_BASE: &str = "https://www.virustotal.com/api/v3/files/";

static CACHE_IO_LOCK: Mutex<()> = Mutex::new(());

pub fn cache_file_path() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("GG-OPT").join("shield_cache.json")
}

pub fn load_cache() -> HashMap<String, CloudVerdict> {
    let _guard = CACHE_IO_LOCK.lock().ok();
    load_cache_from(&cache_file_path())
}

pub fn save_cache(cache: &HashMap<String, CloudVerdict>) -> Result<(), String> {
    let _guard = CACHE_IO_LOCK.lock().ok();
    save_cache_to(&cache_file_path(), cache)
}

fn load_cache_from(path: &Path) -> HashMap<String, CloudVerdict> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return HashMap::new();
    };
    serde_json::from_str::<HashMap<String, CloudVerdict>>(&raw).unwrap_or_default()
}

fn save_cache_to(path: &Path, cache: &HashMap<String, CloudVerdict>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar pasta do cache: {e}"))?;
    }

    let payload = if cache.len() > MAX_CACHE_ENTRIES {
        let mut trimmed = HashMap::with_capacity(MAX_CACHE_ENTRIES);
        // Prefer retaining confirmed malicious verdicts first when trimming.
        for (k, v) in cache.iter().filter(|(_, v)| v.malicious) {
            if trimmed.len() >= MAX_CACHE_ENTRIES {
                break;
            }
            trimmed.insert(k.clone(), v.clone());
        }
        for (k, v) in cache.iter().filter(|(_, v)| !v.malicious) {
            if trimmed.len() >= MAX_CACHE_ENTRIES {
                break;
            }
            trimmed.insert(k.clone(), v.clone());
        }
        serde_json::to_string_pretty(&trimmed)
    } else {
        serde_json::to_string_pretty(cache)
    }
    .map_err(|e| format!("Falha ao serializar cache: {e}"))?;

    std::fs::write(path, payload).map_err(|e| format!("Falha ao gravar cache: {e}"))
}

pub fn parse_malwarebazaar_json(json: &str) -> Option<CloudVerdict> {
    let v: Value = serde_json::from_str(json).ok()?;
    let status = v.get("query_status")?.as_str()?;

    match status {
        "ok" => {
            let sig = v
                .get("data")
                .and_then(|d| d.as_array())
                .and_then(|arr| arr.first())
                .and_then(|item| item.get("signature"))
                .and_then(|s| s.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);

            let summary = match &sig {
                Some(family) => format!("MalwareBazaar: malware conhecido ({family})"),
                None => "MalwareBazaar: hash confirmado como malware".to_string(),
            };

            Some(CloudVerdict {
                provider: "MalwareBazaar".to_string(),
                malicious: true,
                family: sig,
                detections: None,
                summary,
            })
        }
        "hash_not_found" => Some(CloudVerdict {
            provider: "MalwareBazaar".to_string(),
            malicious: false,
            family: None,
            detections: None,
            summary: "Desconhecido no MalwareBazaar (Limpo / Inédito)".to_string(),
        }),
        _ => None,
    }
}

pub fn parse_virustotal_json(json: &str) -> Option<CloudVerdict> {
    let v: Value = serde_json::from_str(json).ok()?;
    let attrs = v.get("data")?.get("attributes")?;
    let stats = attrs.get("last_analysis_stats")?;
    if !stats.is_object() {
        return None;
    }

    let malicious_count = stats.get("malicious").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let suspicious_count = stats.get("suspicious").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let undetected_count = stats.get("undetected").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
    let harmless_count = stats.get("harmless").and_then(|x| x.as_u64()).unwrap_or(0) as u32;

    let mal_plus_susp = malicious_count.saturating_add(suspicious_count);
    let total = mal_plus_susp
        .saturating_add(undetected_count)
        .saturating_add(harmless_count);

    let family = attrs
        .get("popular_threat_classification")
        .and_then(|c| c.get("suggested_threat_label"))
        .and_then(|s| s.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let malicious = malicious_count >= 2;
    let summary = if malicious {
        match &family {
            Some(label) => {
                format!("VirusTotal: {mal_plus_susp}/{total} detecções ({label})")
            }
            None => format!("VirusTotal: {mal_plus_susp}/{total} detecções maliciosas"),
        }
    } else if mal_plus_susp > 0 {
        format!("VirusTotal: {mal_plus_susp}/{total} sinalizações (abaixo do limiar)")
    } else {
        format!("VirusTotal: Limpo (0/{total} detecções)")
    };

    Some(CloudVerdict {
        provider: "VirusTotal".to_string(),
        malicious,
        family,
        detections: Some((mal_plus_susp, total)),
        summary,
    })
}

fn is_valid_sha256(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

fn cache_verdict(hash: &str, verdict: &CloudVerdict) {
    let _guard = CACHE_IO_LOCK.lock().ok();
    let path = cache_file_path();
    let mut cache = load_cache_from(&path);
    cache.insert(hash.to_string(), verdict.clone());
    let _ = save_cache_to(&path, &cache);
}

fn query_virustotal(hash: &str, api_key: &str) -> Option<CloudVerdict> {
    let url = format!("{VT_API_BASE}{hash}");
    let headers = format!("x-apikey: {api_key}\r\nAccept: application/json\r\n");
    let (status, body) = http_request("GET", &url, &headers, None).ok()?;
    if (200..300).contains(&status) {
        parse_virustotal_json(&body)
    } else {
        None
    }
}

fn query_malwarebazaar(hash: &str) -> Option<CloudVerdict> {
    let headers = "Content-Type: application/x-www-form-urlencoded\r\n";
    let form_body = format!("query=get_info&hash={hash}");
    let (status, body) = http_request("POST", MB_API_URL, headers, Some(&form_body)).ok()?;
    if (200..300).contains(&status) {
        parse_malwarebazaar_json(&body)
    } else {
        None
    }
}

pub fn lookup_hash(sha256: &str, vt_api_key: &str) -> CloudVerdict {
    let hash = sha256.trim().to_ascii_lowercase();
    if !is_valid_sha256(&hash) {
        return CloudVerdict {
            provider: "Local".to_string(),
            malicious: false,
            family: None,
            detections: None,
            summary: "Hash SHA-256 inválido para consulta em nuvem".to_string(),
        };
    }

    let trimmed_key = vt_api_key.trim();
    if let Some(cached) = load_cache().get(&hash).cloned() {
        let should_upgrade_to_vt =
            !cached.malicious && !trimmed_key.is_empty() && cached.provider != "VirusTotal";
        if !should_upgrade_to_vt {
            return cached;
        }
    }

    let vt_verdict = if !trimmed_key.is_empty() {
        query_virustotal(&hash, trimmed_key)
    } else {
        None
    };

    if let Some(ref verdict) = vt_verdict {
        if verdict.malicious {
            cache_verdict(&hash, verdict);
            return verdict.clone();
        }
    }

    let mb_verdict = query_malwarebazaar(&hash);
    if let Some(ref verdict) = mb_verdict {
        if verdict.malicious {
            cache_verdict(&hash, verdict);
            return verdict.clone();
        }
    }

    if let Some(verdict) = vt_verdict.or(mb_verdict) {
        cache_verdict(&hash, &verdict);
        return verdict;
    }

    CloudVerdict {
        provider: "Offline / Indisponível".to_string(),
        malicious: false,
        family: None,
        detections: None,
        summary: "Consulta em nuvem indisponível (sem conexão ou limite de API)".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_malwarebazaar_hit_and_miss() {
        let hit_json = r#"{
            "query_status": "ok",
            "data": [
                {
                    "sha256_hash": "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
                    "signature": "RedLineStealer"
                }
            ]
        }"#;
        let hit = parse_malwarebazaar_json(hit_json).expect("expected MalwareBazaar hit");
        assert_eq!(hit.provider, "MalwareBazaar");
        assert!(hit.malicious);
        assert_eq!(hit.family.as_deref(), Some("RedLineStealer"));
        assert_eq!(hit.detections, None);

        let miss_json = r#"{
            "query_status": "hash_not_found"
        }"#;
        let miss = parse_malwarebazaar_json(miss_json).expect("expected MalwareBazaar miss");
        assert_eq!(miss.provider, "MalwareBazaar");
        assert!(!miss.malicious);
        assert_eq!(miss.family, None);
        assert_eq!(
            miss.summary,
            "Desconhecido no MalwareBazaar (Limpo / Inédito)"
        );

        let bad_json = r#"{"query_status": "illegal_hash"}"#;
        assert!(parse_malwarebazaar_json(bad_json).is_none());
    }

    #[test]
    fn parse_virustotal_detections_and_clean() {
        let detected_json = r#"{
            "data": {
                "attributes": {
                    "last_analysis_stats": {
                        "malicious": 28,
                        "suspicious": 4,
                        "undetected": 38,
                        "harmless": 2
                    },
                    "popular_threat_classification": {
                        "suggested_threat_label": "trojan.lumma/stealer"
                    }
                }
            }
        }"#;
        let detected = parse_virustotal_json(detected_json).expect("expected VT detected verdict");
        assert_eq!(detected.provider, "VirusTotal");
        assert!(detected.malicious);
        assert_eq!(detected.detections, Some((32, 72)));
        assert_eq!(detected.family.as_deref(), Some("trojan.lumma/stealer"));

        let clean_json = r#"{
            "data": {
                "attributes": {
                    "last_analysis_stats": {
                        "malicious": 1,
                        "suspicious": 0,
                        "undetected": 65,
                        "harmless": 5
                    }
                }
            }
        }"#;
        let clean = parse_virustotal_json(clean_json).expect("expected VT clean verdict");
        assert_eq!(clean.provider, "VirusTotal");
        assert!(!clean.malicious);
        assert_eq!(clean.detections, Some((1, 71)));
        assert_eq!(clean.family, None);
    }
}
