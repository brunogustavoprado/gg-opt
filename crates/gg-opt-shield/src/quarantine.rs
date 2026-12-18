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
    let tmp = dir.join("manifest.json.tmp");
    let json = serde_json::to_string_pretty(entries)
        .map_err(|e| format!("Falha ao serializar manifest da quarentena: {e}"))?;
    {
        let mut f = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&tmp)
            .map_err(|e| format!("Falha ao abrir manifest temporário: {e}"))?;
        f.write_all(json.as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(|e| format!("Falha ao gravar manifest temporário: {e}"))?;
    }
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("Falha ao substituir manifest da quarentena: {e}")
    })
}

fn is_safe_entry_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 96
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn is_protected_os_binary(path: &Path) -> bool {
    let lower = normalize_lower_win(path);
    let sys_root = std::env::var("SystemRoot")
        .or_else(|_| std::env::var("WINDIR"))
        .unwrap_or_else(|_| String::from(r"C:\Windows"))
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_ascii_lowercase();
    let protected_dirs = [
        format!("{sys_root}\\system32\\"),
        format!("{sys_root}\\syswow64\\"),
        format!("{sys_root}\\winsxs\\"),
    ];
    protected_dirs.iter().any(|p| lower.starts_with(p))
}

fn xor_transform_offset(data: &mut [u8], key: &[u8; KEY_LEN], offset: usize) {
    for (i, b) in data.iter_mut().enumerate() {
        *b ^= key[(offset + i) % KEY_LEN];
    }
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
    if is_protected_os_binary(path) {
        return Err(format!(
            "Bloqueado por segurança: arquivo protegido do sistema Windows ({}).",
            path.display()
        ));
    }
    if !path.exists() {
        return Err(format!("Arquivo não encontrado: {}", path.display()));
    }

    let id = next_quarantine_id("pending");
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("Falha ao criar cofre de quarentena: {e}"))?;

    let mut src_file = OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|e| format!("Falha ao ler arquivo para quarentena '{}': {e}", path.display()))?;

    let tmp_vault = dir.join(format!("{id}.tmp.ggq"));
    let key = derive_xor_key();
    let mut hasher = crate::analyzer::Sha256::new();
    let mut original_size: u64 = 0;

    {
        let mut dst_file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&tmp_vault)
            .map_err(|e| format!("Falha ao criar arquivo de quarentena '{}': {e}", tmp_vault.display()))?;
        if let Err(e) = dst_file.write_all(QUARANTINE_MAGIC) {
            let _ = std::fs::remove_file(&tmp_vault);
            return Err(format!("Falha ao gravar cabeçalho na quarentena: {e}"));
        }
        let mut chunk = vec![0u8; SHRED_CHUNK_SIZE];
        let mut offset = 0usize;
        loop {
            let n = match src_file.read(&mut chunk) {
                Ok(n) => n,
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp_vault);
                    return Err(format!("Falha ao ler '{}' durante quarentena: {e}", path.display()));
                }
            };
            if n == 0 {
                break;
            }
            hasher.update(&chunk[..n]);
            xor_transform_offset(&mut chunk[..n], &key, offset);
            if let Err(e) = dst_file.write_all(&chunk[..n]) {
                let _ = std::fs::remove_file(&tmp_vault);
                return Err(format!("Falha ao gravar payload criptografado na quarentena: {e}"));
            }
            offset = offset.wrapping_add(n);
            original_size += n as u64;
        }
        if let Err(e) = dst_file.sync_all() {
            let _ = std::fs::remove_file(&tmp_vault);
            return Err(format!("Falha ao sincronizar quarentena: {e}"));
        }
    }
    drop(src_file);

    let sha256 = crate::analyzer::digest_to_hex(&hasher.finalize());
    let final_id = next_quarantine_id(&sha256);
    let vault_path = dir.join(format!("{final_id}.ggq"));
    if let Err(e) = std::fs::rename(&tmp_vault, &vault_path) {
        let _ = std::fs::remove_file(&tmp_vault);
        return Err(format!("Falha ao finalizar arquivo na quarentena: {e}"));
    }

    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| String::from("unknown"));

    let entry = QuarantineEntry {
        id: final_id,
        original_path: path.to_string_lossy().into_owned(),
        file_name,
        sha256,
        threat_name: threat_name.to_string(),
        score,
        original_size,
        quarantined_at: crate::analyzer::current_timestamp_str(),
        vault_file: vault_path.to_string_lossy().into_owned(),
    };

    {
        let _guard = MANIFEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries = load_manifest_unlocked(dir);
        entries.push(entry.clone());
        if let Err(e) = save_manifest_unlocked(dir, &entries) {
            let _ = std::fs::remove_file(&vault_path);
            return Err(e);
        }
    }

    if let Err(err) = remove_or_schedule_delete(path) {
        let _guard = MANIFEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut entries = load_manifest_unlocked(dir);
        entries.retain(|e| e.id != entry.id);
        let _ = save_manifest_unlocked(dir, &entries);
        let _ = std::fs::remove_file(&vault_path);
        return Err(err);
    }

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
    if !is_safe_entry_id(entry_id) {
        return Err("ID de quarentena inválido.".into());
    }
    let _guard = MANIFEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut entries = load_manifest_unlocked(dir);
    let pos = entries
        .iter()
        .position(|e| e.id == entry_id)
        .ok_or_else(|| format!("Entrada de quarentena '{entry_id}' não encontrada."))?;
    let entry = entries[pos].clone();

    let vault_path = dir.join(format!("{}.ggq", entry.id));
    let vmeta = std::fs::symlink_metadata(&vault_path)
        .map_err(|e| format!("Falha ao acessar arquivo em quarentena '{}': {e}", vault_path.display()))?;
    if !vmeta.is_file() || vmeta.file_type().is_symlink() {
        return Err("Entrada do cofre não é um arquivo regular seguro.".into());
    }

    let mut file = OpenOptions::new()
        .read(true)
        .open(&vault_path)
        .map_err(|e| format!("Falha ao abrir arquivo em quarentena '{}': {e}", vault_path.display()))?;
    let mut magic = [0u8; 10];
    file.read_exact(&mut magic)
        .map_err(|_| "Cabeçalho GGSHIELDQ1 inválido ou arquivo corrompido.".to_string())?;
    if &magic != QUARANTINE_MAGIC {
        return Err("Cabeçalho GGSHIELDQ1 inválido ou arquivo corrompido.".into());
    }

    let dest = PathBuf::from(&entry.original_path);
    if let Ok(dmeta) = std::fs::symlink_metadata(&dest) {
        if dmeta.file_type().is_symlink() {
            return Err("Destino de restauração é um symlink/reparse point inseguro.".into());
        }
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar diretório de destino '{}': {e}", parent.display()))?;
    }

    let key = derive_xor_key();
    let mut hasher = crate::analyzer::Sha256::new();
    let tmp_dest = dest.with_file_name(format!("{}.ggrestore.tmp", entry.file_name));
    {
        let mut out_f = OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .open(&tmp_dest)
            .map_err(|e| format!("Falha ao abrir arquivo temporário de restauração '{}': {e}", tmp_dest.display()))?;
        let mut chunk = vec![0u8; SHRED_CHUNK_SIZE];
        let mut offset = 0usize;
        loop {
            let n = file
                .read(&mut chunk)
                .map_err(|e| format!("Falha ao ler payload em quarentena: {e}"))?;
            if n == 0 {
                break;
            }
            xor_transform_offset(&mut chunk[..n], &key, offset);
            hasher.update(&chunk[..n]);
            if let Err(e) = out_f.write_all(&chunk[..n]) {
                let _ = std::fs::remove_file(&tmp_dest);
                return Err(format!("Falha ao restaurar arquivo para '{}': {e}", dest.display()));
            }
            offset = offset.wrapping_add(n);
        }
        let _ = out_f.sync_all();
    }

    let actual_sha = crate::analyzer::digest_to_hex(&hasher.finalize());
    if !entry.sha256.is_empty() && actual_sha != entry.sha256 {
        let _ = std::fs::remove_file(&tmp_dest);
        return Err("Falha de integridade SHA-256 ao restaurar arquivo da quarentena.".into());
    }

    std::fs::rename(&tmp_dest, &dest).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_dest);
        format!("Falha ao restaurar arquivo para '{}': {e}", dest.display())
    })?;

    if let Err(e) = remove_or_schedule_delete(&vault_path) {
        entries.remove(pos);
        let _ = save_manifest_unlocked(dir, &entries);
        return Err(e);
    }
    entries.remove(pos);
    save_manifest_unlocked(dir, &entries)?;

    Ok(dest)
}

pub fn restore_file(entry_id: &str) -> Result<PathBuf, String> {
    restore_from_dir(&vault_dir(), entry_id)
}

pub fn shred_in_dir(dir: &Path, entry_id: &str) -> Result<(), String> {
    if !is_safe_entry_id(entry_id) {
        return Err("ID de quarentena inválido.".into());
    }
    let _guard = MANIFEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut entries = load_manifest_unlocked(dir);
    let pos = entries
        .iter()
        .position(|e| e.id == entry_id)
        .ok_or_else(|| format!("Entrada de quarentena '{entry_id}' não encontrada."))?;

    let vault_path = dir.join(format!("{entry_id}.ggq"));
    if let Ok(meta) = std::fs::symlink_metadata(&vault_path) {
        if !meta.is_file() || meta.file_type().is_symlink() {
            return Err("Entrada do cofre não é um arquivo regular seguro.".into());
        }
        let mut perms = meta.permissions();
        if perms.readonly() {
            perms.set_readonly(false);
            let _ = std::fs::set_permissions(&vault_path, perms);
        }
        let len = meta.len();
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
        OpenProcess, TerminateProcess, WaitForSingleObject, PROCESS_SUSPEND_RESUME,
        PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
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
            let h = OpenProcess(
                PROCESS_SUSPEND_RESUME | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
                0,
                pid,
            );
            if !h.is_null() {
                handles.push((h, true));
            } else {
                let h_term = OpenProcess(PROCESS_TERMINATE | PROCESS_SYNCHRONIZE, 0, pid);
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

        // Phase 2: terminate all frozen handles, wait for image teardown, and close them.
        let mut terminated = 0usize;
        for &(h, _) in &handles {
            if TerminateProcess(h, 1) != 0 {
                let _ = WaitForSingleObject(h, 3000);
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
