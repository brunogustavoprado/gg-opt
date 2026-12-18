use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let git_dir = manifest_dir.join("../../.git");
    let head_path = git_dir.join("HEAD");

    let mut short_sha = String::from("unknown");
    if head_path.exists() {
        println!("cargo:rerun-if-changed={}", head_path.display());
        if let Ok(head_raw) = std::fs::read_to_string(&head_path) {
            let trimmed = head_raw.trim();
            if let Some(rel_ref) = trimmed.strip_prefix("ref: ") {
                let ref_path = git_dir.join(rel_ref.trim());
                if ref_path.exists() {
                    println!("cargo:rerun-if-changed={}", ref_path.display());
                    if let Ok(sha) = std::fs::read_to_string(&ref_path) {
                        let s: String = sha.trim().chars().take(7).collect();
                        if !s.is_empty() {
                            short_sha = s;
                        }
                    }
                } else {
                    let packed = git_dir.join("packed-refs");
                    if packed.exists() {
                        println!("cargo:rerun-if-changed={}", packed.display());
                        if let Ok(contents) = std::fs::read_to_string(&packed) {
                            for line in contents.lines() {
                                if line.starts_with('#') || line.starts_with('^') {
                                    continue;
                                }
                                if let Some((sha, rname)) = line.split_once(' ') {
                                    if rname.trim() == rel_ref.trim() {
                                        short_sha = sha.trim().chars().take(7).collect();
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            } else {
                let s: String = trimmed.chars().take(7).collect();
                if !s.is_empty() {
                    short_sha = s;
                }
            }
        }
    }

    println!("cargo:rustc-env=GG_OPT_GIT_SHA={short_sha}");
}
