use crate::scanner::{enumerate_running_process_paths, normalize_lower_win};
use crate::types::QuarantineEntry;
use std::fs::OpenOptions;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

const QUARANTINE_MAGIC: &[u8; 10] = b"GGSHIELDQ1";
const KEY_LEN: usize = 32;
const SHRED_CHUNK_SIZE: usize = 64 * 1024;

static MANIFEST_LOCK: Mutex<()> = Mutex::new(());
static ENTRY_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn vault_dir() -> PathBuf {
    let base = std::env::var_os("ProgramData")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    base.join("GG-OPT").join("quarantine")
}

fn manifest_path(dir: &Path) -> PathBuf {
    dir.join("manifest.json")
}

fn derive_xor_key() -> [u8; KEY_LEN] {
    // Deterministic 32-byte key derived via SplitMix64 over a fixed domain seed
    // so quarantined payloads are neutralized and cannot execute directly on disk.
    let mut state: u64 = 0x4747_5348_4945_4C44; // "GGSHIELD"
    let mut key = [0u8; KEY_LEN];
    for chunk in key.chunks_exact_mut(8) {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        chunk.copy_from_slice(&z.to_le_bytes());
    }
    key
}

fn xor_transform(data: &[u8], key: &[u8; KEY_LEN]) -> Vec<u8> {
    data.iter()
        .enumerate()
        .map(|(i, &b)| b ^ key[i % KEY_LEN])
        .collect()
}

fn next_quarantine_id(sha256: &str) -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let seq = ENTRY_SEQ.fetch_add(1, Ordering::Relaxed);
    let prefix: String = sha256.chars().take(8).collect();
    format!("q-{millis}-{seq}-{prefix}")
}

fn load_manifest_unlocked(dir: &Path) -> Vec<QuarantineEntry> {
    let path = manifest_path(dir);
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<QuarantineEntry>>(&raw).unwrap_or_default()
}

fn save_manifest_unlocked(dir: &Path, entries: &[QuarantineEntry]) -> Result<(), String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Falha ao criar diretório da quarentena: {e}"))?;
    let path = manifest_path(dir);
    let json = serde_json::to_string_pretty(entries)
        .map_err(|e| format!("Falha ao serializar manifest da quarentena: {e}"))?;
    std::fs::write(&path, json.as_bytes())
        .map_err(|e| format!("Falha ao gravar manifest da quarentena: {e}"))
}

#[cfg(windows)]
fn schedule_delete_until_reboot(path: &Path) -> Result<(), String> {
    use gg_opt_win32::to_wide_null;
    use windows_sys::Win32::Foundation::GetLastError;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

    const MOVEFILE_DELAY_UNTIL_REBOOT: u32 = 0x0000_0004;
    type MoveFileExWFn = unsafe extern "system" fn(*const u16, *const u16, u32) -> i32;

    unsafe {
        let k32 = GetModuleHandleW(to_wide_null("kernel32.dll").as_ptr());
        if k32.is_null() {
            return Err("kernel32.dll indisponível para MoveFileExW".into());
        }
        let Some(proc) = GetProcAddress(k32, b"MoveFileExW\0".as_ptr()) else {
            return Err("MoveFileExW não encontrado em kernel32.dll".into());
        };
        let move_file_ex: MoveFileExWFn = std::mem::transmute(proc);
        let wide_src = to_wide_null(&path.to_string_lossy());
        let ok = move_file_ex(wide_src.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT);
        if ok == 0 {
            let code = GetLastError();
            return Err(format!("MoveFileExW falhou (código {code})"));
        }
        Ok(())
    }
}

#[cfg(not(windows))]
fn schedule_delete_until_reboot(_path: &Path) -> Result<(), String> {
    Err("MoveFileExW só é suportado no Windows".into())
}

fn remove_or_schedule_delete(path: &Path) -> Result<(), String> {
    if let Ok(meta) = std::fs::metadata(path) {
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(remove_err) => match schedule_delete_until_reboot(path) {
            Ok(()) => Ok(()),
            Err(delay_err) => Err(format!(
                "Não foi possível remover '{}': {remove_err}; fallback MoveFileExW falhou: {delay_err}",
                path.display()
            )),
        },
    }
}

pub fn list_quarantine() -> Vec<QuarantineEntry> {
    let _guard = MANIFEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load_manifest_unlocked(&vault_dir())
}

pub fn quarantine_to_dir(
    dir: &Path,
    path: &Path,
    threat_name: &str,
    score: u8,
) -> Result<QuarantineEntry, String> {
    if !path.exists() {
        return Err(format!("Arquivo não encontrado: {}", path.display()));
    }

    let plain_bytes = std::fs::read(path)
        .map_err(|e| format!("Falha ao ler arquivo para quarentena '{}': {e}", path.display()))?;
    let sha256 = crate::analyzer::sha256_file(path)
        .map_err(|e| format!("Falha ao calcular SHA-256 de '{}': {e}", path.display()))?;

    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Falha ao criar cofre de quarentena: {e}"))?;

    let id = next_quarantine_id(&sha256);
    let vault_path = dir.join(format!("{id}.ggq"));
    let key = derive_xor_key();
    let encrypted = xor_transform(&plain_bytes, &key);

    {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&vault_path)
            .map_err(|e| format!("Falha ao criar arquivo de quarentena '{}': {e}", vault_path.display()))?;
        file.write_all(QUARANTINE_MAGIC)
            .and_then(|_| file.write_all(&encrypted))
            .and_then(|_| file.sync_all())
            .map_err(|e| {
                let _ = std::fs::remove_file(&vault_path);
                format!("Falha ao gravar payload criptografado na quarentena: {e}")
            })?;
    }

    if let Err(err) = remove_or_schedule_delete(path) {
        let _ = std::fs::remove_file(&vault_path);
        return Err(err);
    }

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("unknown"));

    let entry = QuarantineEntry {
        id,
        original_path: path.to_string_lossy().into_owned(),
        file_name,
        sha256,
        threat_name: threat_name.to_string(),
        score,
        original_size: plain_bytes.len() as u64,
        quarantined_at: crate::analyzer::current_timestamp_str(),
        vault_file: vault_path.to_string_lossy().into_owned(),
    };

    let _guard = MANIFEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut entries = load_manifest_unlocked(dir);
    entries.push(entry.clone());
    save_manifest_unlocked(dir, &entries)?;

    Ok(entry)
}

pub fn quarantine_file(
    path: &Path,
    threat_name: &str,
    score: u8,
) -> Result<QuarantineEntry, String> {
    quarantine_to_dir(&vault_dir(), path, threat_name, score)
}

pub fn restore_from_dir(dir: &Path, entry_id: &str) -> Result<PathBuf, String> {
    let _guard = MANIFEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut entries = load_manifest_unlocked(dir);
    let pos = entries
        .iter()
        .position(|e| e.id == entry_id)
        .ok_or_else(|| format!("Entrada de quarentena '{entry_id}' não encontrada."))?;
    let entry = entries[pos].clone();

    let vault_path = {
        let p = PathBuf::from(&entry.vault_file);
        if p.exists() {
            p
        } else {
            dir.join(format!("{}.ggq", entry.id))
        }
    };

    let mut file = OpenOptions::new()
        .read(true)
        .open(&vault_path)
        .map_err(|e| format!("Falha ao abrir arquivo em quarentena '{}': {e}", vault_path.display()))?;
    let mut blob = Vec::new();
    file.read_to_end(&mut blob)
        .map_err(|e| format!("Falha ao ler arquivo em quarentena: {e}"))?;

    if blob.len() < QUARANTINE_MAGIC.len() || &blob[..QUARANTINE_MAGIC.len()] != QUARANTINE_MAGIC {
        return Err("Cabeçalho GGSHIELDQ1 inválido ou arquivo corrompido.".into());
    }

    let key = derive_xor_key();
    let plain = xor_transform(&blob[QUARANTINE_MAGIC.len()..], &key);

    let dest = PathBuf::from(&entry.original_path);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar diretório de destino '{}': {e}", parent.display()))?;
    }
    std::fs::write(&dest, &plain)
        .map_err(|e| format!("Falha ao restaurar arquivo para '{}': {e}", dest.display()))?;

    let _ = std::fs::remove_file(&vault_path);
    entries.remove(pos);
    save_manifest_unlocked(dir, &entries)?;

    Ok(dest)
}

pub fn restore_file(entry_id: &str) -> Result<PathBuf, String> {
    restore_from_dir(&vault_dir(), entry_id)
}

pub fn shred_in_dir(dir: &Path, entry_id: &str) -> Result<(), String> {
    let _guard = MANIFEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut entries = load_manifest_unlocked(dir);
    let pos = entries
        .iter()
        .position(|e| e.id == entry_id)
        .ok_or_else(|| format!("Entrada de quarentena '{entry_id}' não encontrada."))?;
    let entry = entries[pos].clone();

    let vault_path = {
        let p = PathBuf::from(&entry.vault_file);
        if p.exists() {
            p
        } else {
            dir.join(format!("{}.ggq", entry.id))
        }
    };

    if vault_path.exists() {
        let len = std::fs::metadata(&vault_path)
            .map(|m| m.len())
            .unwrap_or(0);
        if len > 0 {
            let mut file = OpenOptions::new()
                .write(true)
                .open(&vault_path)
                .map_err(|e| format!("Falha ao abrir arquivo para trituração: {e}"))?;
            file.seek(SeekFrom::Start(0))
                .map_err(|e| format!("Falha no seek durante trituração: {e}"))?;
            let zeros = vec![0u8; SHRED_CHUNK_SIZE];
            let mut remaining = len;
            while remaining > 0 {
                let to_write = remaining.min(SHRED_CHUNK_SIZE as u64) as usize;
                file.write_all(&zeros[..to_write])
                    .map_err(|e| format!("Falha ao sobrescrever zeros na trituração: {e}"))?;
                remaining -= to_write as u64;
            }
            file.sync_all()
                .map_err(|e| format!("Falha ao sincronizar arquivo triturado: {e}"))?;
        }
        std::fs::remove_file(&vault_path)
            .map_err(|e| format!("Falha ao excluir arquivo após trituração: {e}"))?;
    }

    entries.remove(pos);
    save_manifest_unlocked(dir, &entries)?;
    Ok(())
}

pub fn shred_quarantined_file(entry_id: &str) -> Result<(), String> {
    shred_in_dir(&vault_dir(), entry_id)
}

#[cfg(windows)]
fn suspend_and_terminate_pids(pids: &[u32]) -> usize {
    use gg_opt_win32::to_wide_null;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, TerminateProcess, PROCESS_SUSPEND_RESUME, PROCESS_TERMINATE,
    };

    type NtSuspendProcessFn = unsafe extern "system" fn(HANDLE) -> i32;

    if pids.is_empty() {
        return 0;
    }

    unsafe {
        let ntdll = GetModuleHandleW(to_wide_null("ntdll.dll").as_ptr());
        let nt_suspend: Option<NtSuspendProcessFn> = if !ntdll.is_null() {
            GetProcAddress(ntdll, b"NtSuspendProcess\0".as_ptr())
                .map(|p| std::mem::transmute::<_, NtSuspendProcessFn>(p))
        } else {
            None
        };

        let mut handles: Vec<(HANDLE, bool)> = Vec::with_capacity(pids.len());
        for &pid in pids {
            let h = OpenProcess(PROCESS_SUSPEND_RESUME | PROCESS_TERMINATE, 0, pid);
            if !h.is_null() {
                handles.push((h, true));
            } else {
                let h_term = OpenProcess(PROCESS_TERMINATE, 0, pid);
                if !h_term.is_null() {
                    handles.push((h_term, false));
                }
            }
        }

        // Phase 1: freeze all matching instances simultaneously (anti-respawn).
        if let Some(suspend_fn) = nt_suspend {
            for &(h, can_suspend) in &handles {
                if can_suspend {
                    let _ = suspend_fn(h);
                }
            }
        }

        // Phase 2: terminate all frozen handles and close them.
        let mut terminated = 0usize;
        for &(h, _) in &handles {
            if TerminateProcess(h, 1) != 0 {
                terminated += 1;
            }
            CloseHandle(h);
        }
        terminated
    }
}

#[cfg(not(windows))]
fn suspend_and_terminate_pids(_pids: &[u32]) -> usize {
    0
}

pub fn destroy_threat_process_and_quarantine(
    path: &Path,
    threat_name: &str,
    score: u8,
) -> Result<String, String> {
    let target_key = normalize_lower_win(path);
    let self_pid = std::process::id();

    let matching_pids: Vec<u32> = enumerate_running_process_paths()
        .into_iter()
        .filter(|(pid, exe)| *pid != self_pid && normalize_lower_win(exe) == target_key)
        .map(|(pid, _)| pid)
        .collect();

    let killed = suspend_and_terminate_pids(&matching_pids);
    if killed > 0 {
        std::thread::sleep(std::time::Duration::from_millis(150));
    }

    let entry = quarantine_file(path, threat_name, score)?;
    Ok(format!(
        "Encerrado(s) {killed} processo(s) e movido '{}' para quarentena (ID: {}).",
        entry.file_name, entry.id
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unique_temp_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!(
            "gg_shield_quarantine_{label}_{}_{nanos}",
            std::process::id()
        ))
    }

    #[test]
    fn test_quarantine_roundtrip_and_shred_in_dir() {
        let root = unique_temp_dir("roundtrip");
        let vault = root.join("vault");
        let src_dir = root.join("src");
        std::fs::create_dir_all(&src_dir).expect("create src_dir");

        let sample = src_dir.join("evil_sample.bin");
        let original_bytes = b"MZ-TEST-PAYLOAD-FOR-GG-SHIELD-QUARANTINE-ROUNDTRIP-0123456789";
        std::fs::write(&sample, original_bytes).expect("write sample");

        let entry = quarantine_to_dir(&vault, &sample, "Test.Trojan.Generic", 85)
            .expect("quarantine_to_dir");
        assert!(!sample.exists(), "original file should be removed");

        let vault_file = PathBuf::from(&entry.vault_file);
        assert!(vault_file.exists(), ".ggq file should exist");

        let encrypted = std::fs::read(&vault_file).expect("read .ggq");
        assert!(encrypted.starts_with(QUARANTINE_MAGIC));
        assert_ne!(&encrypted[QUARANTINE_MAGIC.len()..], original_bytes);

        let manifest = load_manifest_unlocked(&vault);
        assert_eq!(manifest.len(), 1);
        assert_eq!(manifest[0].id, entry.id);

        let restored = restore_from_dir(&vault, &entry.id).expect("restore_from_dir");
        assert_eq!(restored, sample);
        assert_eq!(
            std::fs::read(&restored).expect("read restored"),
            original_bytes
        );
        assert!(!vault_file.exists(), ".ggq should be removed after restore");
        assert!(load_manifest_unlocked(&vault).is_empty());

        // Re-quarantine and test secure shred
        let entry2 = quarantine_to_dir(&vault, &sample, "Test.Trojan.Generic", 85)
            .expect("re-quarantine_to_dir");
        let vault_file2 = PathBuf::from(&entry2.vault_file);
        assert!(vault_file2.exists());

        shred_in_dir(&vault, &entry2.id).expect("shred_in_dir");
        assert!(!vault_file2.exists(), ".ggq should be deleted after shred");
        assert!(load_manifest_unlocked(&vault).is_empty());

        let _ = std::fs::remove_dir_all(&root);
    }
}
