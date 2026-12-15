//! One-click update: download the release EXE named by `latest.json`, verify
//! its SHA-256, and swap it in place of the running executable.
//!
//! Windows lets a running EXE be renamed but not overwritten, so the current
//! file becomes `<name>.exe.old` and the new one takes its name. The next
//! start deletes the `.old` copy.

use std::path::{Path, PathBuf};

use crate::platform::http;
use crate::update_rules::{asset_url, parse_manifest, sha256_hex, FetchError, MANIFEST_ASSET};

fn fetch_error(error: FetchError) -> String {
    match error {
        FetchError::Offline => "인터넷에 연결할 수 없습니다".to_string(),
        FetchError::Http => "GitHub에서 파일을 받지 못했습니다".to_string(),
    }
}

fn sibling(executable: &Path, suffix: &str) -> PathBuf {
    let mut name = executable.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(suffix);
    executable.with_file_name(name)
}

/// Download, verify and install release `tag`; returns the executable path.
pub fn install(repo: &str, tag: &str) -> Result<PathBuf, String> {
    let manifest_bytes = http::download(&asset_url(repo, tag, MANIFEST_ASSET)).map_err(fetch_error)?;
    let manifest = parse_manifest(&manifest_bytes, repo, tag)?;
    let executable_bytes = http::download(&manifest.url).map_err(fetch_error)?;
    if sha256_hex(&executable_bytes) != manifest.sha256 {
        return Err("내려받은 파일의 검증값(SHA-256)이 맞지 않아 설치하지 않았습니다".to_string());
    }
    if !executable_bytes.starts_with(b"MZ") {
        return Err("내려받은 파일이 실행 파일이 아닙니다".to_string());
    }
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    replace_executable(&executable, &executable_bytes)?;
    Ok(executable)
}

fn replace_executable(executable: &Path, bytes: &[u8]) -> Result<(), String> {
    let staged = sibling(executable, ".new");
    let previous = sibling(executable, ".old");
    let denied = |error: std::io::Error| {
        if error.kind() == std::io::ErrorKind::PermissionDenied {
            "프로그램 폴더에 쓸 권한이 없습니다. 다운로드 페이지에서 직접 받아 주세요".to_string()
        } else {
            error.to_string()
        }
    };
    std::fs::write(&staged, bytes).map_err(denied)?;
    let _ = std::fs::remove_file(&previous);
    if let Err(error) = std::fs::rename(executable, &previous) {
        let _ = std::fs::remove_file(&staged);
        return Err(denied(error));
    }
    if let Err(error) = std::fs::rename(&staged, executable) {
        // Put the running version back so the next start still works.
        let _ = std::fs::rename(&previous, executable);
        let _ = std::fs::remove_file(&staged);
        return Err(denied(error));
    }
    Ok(())
}

/// Remove the copy left by the previous update, once it is no longer running.
pub fn cleanup_previous() {
    if let Ok(executable) = std::env::current_exe() {
        let _ = std::fs::remove_file(sibling(&executable, ".old"));
        let _ = std::fs::remove_file(sibling(&executable, ".new"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swaps_the_executable_and_keeps_the_old_copy() {
        let directory = std::env::temp_dir().join(format!("qa-update-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&directory).unwrap();
        let executable = directory.join("QuickAccess.exe");
        std::fs::write(&executable, b"MZ old").unwrap();
        replace_executable(&executable, b"MZ new").unwrap();
        assert_eq!(std::fs::read(&executable).unwrap(), b"MZ new");
        assert_eq!(std::fs::read(sibling(&executable, ".old")).unwrap(), b"MZ old");
        assert!(!sibling(&executable, ".new").exists());
        let _ = std::fs::remove_dir_all(&directory);
    }
}
