use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JunkCategory {
    pub id: String,
    pub name: String,
    pub description: String,
    pub paths: Vec<String>,
    pub size_bytes: u64,
    pub file_count: usize,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct CleanResult {
    pub freed_bytes: u64,
    pub deleted_files: usize,
    pub skipped_locked: usize,
}

struct CategorySpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    templates: &'static [&'static str],
}

const CATEGORY_SPECS: &[CategorySpec] = &[
    CategorySpec {
        id: "user_temp",
        name: "Arquivos Temporários do Usuário",
        description: "Arquivos temporários criados por aplicativos do usuário atual (%TEMP%).",
        templates: &["%TEMP%"],
    },
    CategorySpec {
        id: "win_temp",
        name: "Temporários do Windows",
        description: "Arquivos temporários globais do sistema em C:\\Windows\\Temp.",
        templates: &["%SystemRoot%\\Temp"],
    },
    CategorySpec {
        id: "prefetch",
        name: "Cache Prefetch",
        description: "Arquivos de pré-carregamento do Windows em C:\\Windows\\Prefetch.",
        templates: &["%SystemRoot%\\Prefetch"],
    },
    CategorySpec {
        id: "wu_cache",
        name: "Cache do Windows Update",
        description: "Pacotes de atualização já baixados em SoftwareDistribution\\Download.",
        templates: &["%SystemRoot%\\SoftwareDistribution\\Download"],
    },
    CategorySpec {
        id: "delivery_opt",
        name: "Delivery Optimization P2P",
        description: "Cache de distribuição ponto-a-ponto do Windows Update.",
        templates: &["%SystemRoot%\\SoftwareDistribution\\DeliveryOptimization"],
    },
    CategorySpec {
        id: "crash_dumps",
        name: "Crash Dumps & Minidumps",
        description: "Despejos de memória de falhas de aplicativos e BSODs.",
        templates: &["%LOCALAPPDATA%\\CrashDumps", "%SystemRoot%\\Minidump"],
    },
    CategorySpec {
        id: "shader_caches",
        name: "Caches de Shaders GPU",
        description: "Caches compilados de Direct3D, NVIDIA (DX/GL) e AMD.",
        templates: &[
            "%LOCALAPPDATA%\\D3DSCache",
            "%LOCALAPPDATA%\\NVIDIA\\DXCache",
            "%LOCALAPPDATA%\\NVIDIA\\GLCache",
            "%LOCALAPPDATA%\\AMD\\DxCache",
            "%LOCALAPPDATA%\\AMD\\DxcCache",
        ],
    },
    CategorySpec {
        id: "wer_logs",
        name: "Relatórios de Erro (WER)",
        description: "Arquivos e filas do Windows Error Reporting.",
        templates: &[
            "%ProgramData%\\Microsoft\\Windows\\WER\\ReportArchive",
            "%ProgramData%\\Microsoft\\Windows\\WER\\ReportQueue",
        ],
    },
];

pub fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * 1024 * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.1} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{} KB", bytes / KB)
    } else {
        format!("{bytes} B")
    }
}

fn resolve_env_var(name: &str) -> Option<String> {
    if let Ok(val) = std::env::var(name) {
        let trimmed = val.trim();
        let normalized = if trimmed.len() > 3 {
            trimmed.trim_end_matches(['\\', '/'])
        } else {
            trimmed
        };
        if !normalized.is_empty() {
            return Some(normalized.to_string());
        }
    }
    if name.eq_ignore_ascii_case("SystemRoot") {
        return Some(String::from("C:\\Windows"));
    }
    if name.eq_ignore_ascii_case("ProgramData") {
        return Some(String::from("C:\\ProgramData"));
    }
    None
}

fn expand_env_path(template: &str) -> Option<String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;

    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after_start = &rest[start + 1..];
        let Some(end) = after_start.find('%') else {
            return None;
        };
        let var_name = &after_start[..end];
        let value = resolve_env_var(var_name)?;
        out.push_str(&value);
        rest = &after_start[end + 1..];
    }
    out.push_str(rest);

    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn resolve_category_paths(spec: &CategorySpec) -> Vec<String> {
    spec.templates
        .iter()
        .filter_map(|tpl| expand_env_path(tpl))
        .collect()
}

fn is_reparse_point(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn is_unsafe_clean_root(root: &Path) -> bool {
    if root.parent().is_none() {
        return true;
    }
    let norm = root.to_string_lossy().trim_end_matches(['\\', '/']).to_ascii_lowercase();
    if norm.len() <= 3 || matches!(norm.as_str(), r"c:\windows" | r"c:\users" | r"c:\program files" | r"c:\program files (x86)") {
        return true;
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let prof_norm = profile.trim().trim_end_matches(['\\', '/']).to_ascii_lowercase();
        if !prof_norm.is_empty() && norm == prof_norm {
            return true;
        }
    }
    false
}

fn dir_stats(root: &Path) -> (u64, usize) {
    if is_unsafe_clean_root(root) {
        return (0, 0);
    }
    let Ok(root_meta) = fs::symlink_metadata(root) else {
        return (0, 0);
    };
    if is_reparse_point(&root_meta) || !root_meta.is_dir() {
        return (0, 0);
    }

    let mut total_bytes = 0u64;
    let mut total_files = 0usize;
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = fs::symlink_metadata(entry.path()) else {
                continue;
            };
            if is_reparse_point(&meta) {
                continue;
            }
            if meta.is_dir() {
                stack.push(entry.path());
            } else if meta.is_file() {
                total_bytes = total_bytes.saturating_add(meta.len());
                total_files = total_files.saturating_add(1);
            }
        }
    }

    (total_bytes, total_files)
}

pub fn scan_junk_categories() -> Vec<JunkCategory> {
    CATEGORY_SPECS
        .iter()
        .map(|spec| {
            let paths = resolve_category_paths(spec);
            let mut size_bytes = 0u64;
            let mut file_count = 0usize;
            for p in &paths {
                let (b, c) = dir_stats(Path::new(p));
                size_bytes = size_bytes.saturating_add(b);
                file_count = file_count.saturating_add(c);
            }
            JunkCategory {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                description: spec.description.to_string(),
                paths,
                size_bytes,
                file_count,
            }
        })
        .collect()
}

fn clean_dir_recursive(dir: &Path, depth: usize, result: &mut CleanResult) {
    const MAX_DEPTH: usize = 128;
    if depth > MAX_DEPTH {
        return;
    }

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if is_reparse_point(&meta) {
            continue;
        }
        if meta.is_dir() {
            clean_dir_recursive(&path, depth + 1, result);
            let _ = fs::remove_dir(&path);
        } else if meta.is_file() {
            let file_size = meta.len();
            match fs::remove_file(&path) {
                Ok(()) => {
                    result.freed_bytes = result.freed_bytes.saturating_add(file_size);
                    result.deleted_files = result.deleted_files.saturating_add(1);
                }
                Err(_) => {
                    result.skipped_locked = result.skipped_locked.saturating_add(1);
                }
            }
        }
    }
}

fn clean_root_directory(root: &Path, result: &mut CleanResult) {
    if is_unsafe_clean_root(root) {
        return;
    }
    let Ok(meta) = fs::symlink_metadata(root) else {
        return;
    };
    if is_reparse_point(&meta) || !meta.is_dir() {
        return;
    }
    clean_dir_recursive(root, 0, result);
}

pub fn clean_junk_categories(ids: &[String]) -> CleanResult {
    let mut result = CleanResult::default();
    for spec in CATEGORY_SPECS {
        if !ids.iter().any(|id| id == spec.id) {
            continue;
        }
        for path_str in resolve_category_paths(spec) {
            clean_root_directory(Path::new(&path_str), &mut result);
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_bytes_human_readable() {
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(128 * 1024), "128 KB");
        assert_eq!(format_bytes(257_215_693), "245.3 MB");
        assert_eq!(format_bytes(1_524_713_390), "1.42 GB");
    }

    #[test]
    fn scan_returns_eight_unique_categories() {
        let cats = scan_junk_categories();
        assert_eq!(cats.len(), 8);
        let ids: Vec<&str> = cats.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "user_temp",
                "win_temp",
                "prefetch",
                "wu_cache",
                "delivery_opt",
                "crash_dumps",
                "shader_caches",
                "wer_logs",
            ]
        );
    }

    #[test]
    fn clean_root_directory_preserves_root_and_deletes_contents() {
        let base = std::env::temp_dir().join(format!(
            "gg_opt_cleaner_test_{}",
            std::process::id()
        ));
        let nested = base.join("sub");
        fs::create_dir_all(&nested).unwrap();
        fs::write(base.join("a.tmp"), b"hello").unwrap();
        fs::write(nested.join("b.tmp"), b"world!").unwrap();

        let (bytes, files) = dir_stats(&base);
        assert_eq!(bytes, 11);
        assert_eq!(files, 2);

        let mut res = CleanResult::default();
        clean_root_directory(&base, &mut res);
        assert_eq!(res.freed_bytes, 11);
        assert_eq!(res.deleted_files, 2);
        assert_eq!(res.skipped_locked, 0);
        assert!(base.exists());
        assert!(!nested.exists());

        let _ = fs::remove_dir_all(&base);
    }
}
