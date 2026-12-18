use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Manager, State};

use crate::license::EntitlementState;

const CURSOR_DIR: &str = "cursors";
const IMAGE_EXTS: [&str; 5] = ["png", "webp", "gif", "jpg", "jpeg"];
const MAX_IMAGE_BYTES: usize = 10 * 1024 * 1024;
/// 저장 파일명 접두사 (커서·펫 이미지를 각각 1개씩 유지)
pub const CURSOR_PREFIX: &str = "cursor";
const PET_PREFIX: &str = "pet";

/// 커서 이미지 저장.
/// 원본 바이트는 raw body로, 확장자는 x-file-ext 헤더로 받고 저장된 파일명을 반환한다.
#[tauri::command]
pub fn save_cursor_image(
    app: AppHandle,
    entitlement: State<'_, EntitlementState>,
    request: Request<'_>,
) -> Result<String, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<String, String> {
        if !entitlement.is_pro() {
            return Err("PRO_REQUIRED:image".into());
        }
        save_image(&app, &request, CURSOR_PREFIX)
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 펫 이미지 저장.
/// 원본 바이트는 raw body로, 확장자는 x-file-ext 헤더로 받고 저장된 파일명을 반환한다.
#[tauri::command]
pub fn save_pet_image(
    app: AppHandle,
    entitlement: State<'_, EntitlementState>,
    request: Request<'_>,
) -> Result<String, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<String, String> {
        if !entitlement.is_pro() {
            return Err("PRO_REQUIRED:image".into());
        }
        save_image(&app, &request, PET_PREFIX)
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 경로 이동 문자가 없는 단순 파일명인지 검사한다.
pub fn is_safe_file_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\\']) && !name.contains("..")
}

/// IPC 요청에서 이미지 바이트와 확장자를 꺼내 저장한다. (커서·펫 커맨드 공통)
fn save_image(app: &AppHandle, request: &Request<'_>, prefix: &str) -> Result<String, String> {
    let InvokeBody::Raw(data) = request.body() else {
        return Err("이미지 데이터 형식이 올바르지 않습니다.".into());
    };
    let ext = request
        .headers()
        .get("x-file-ext")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default();
    store_image(app, data, ext, prefix)
}

/// 파일 앞부분 시그니처(매직 바이트)가 확장자에 맞는 이미지 형식인지 확인한다. (V5)
pub(crate) fn validate_image_bytes(data: &[u8], ext: &str) -> Result<(), String> {
    let valid = match ext.to_ascii_lowercase().as_str() {
        "png" => data.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => data.starts_with(&[0xFF, 0xD8, 0xFF]),
        "gif" => data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a"),
        "webp" => data.len() >= 12 && &data[0..4] == b"RIFF" && &data[8..12] == b"WEBP",
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err("이미지 파일이 손상되었거나 형식이 맞지 않습니다.".into())
    }
}

/// 이미지를 접두사별로 1개만 유지하며 저장하고 파일명을 반환한다. (커맨드·프리셋 공통)
pub fn store_image(app: &AppHandle, data: &[u8], ext: &str, prefix: &str) -> Result<String, String> {
    if data.is_empty() || data.len() > MAX_IMAGE_BYTES {
        return Err("이미지는 10MB 이하여야 합니다.".into());
    }
    let ext = ext.to_ascii_lowercase();
    if !IMAGE_EXTS.contains(&ext.as_str()) {
        return Err("PNG, WebP, GIF, JPG 이미지만 사용할 수 있습니다.".into());
    }
    validate_image_bytes(data, &ext)?;

    let dir = cursor_dir(app)?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // 같은 접두사의 이전 파일만 정리 (커서·펫 이미지는 서로 지우지 않음)
    let old_prefix = format!("{prefix}-");
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with(&old_prefix) {
                let _ = fs::remove_file(entry.path());
            }
        }
    }

    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let file_name = format!("{prefix}-{millis}.{ext}");
    fs::write(dir.join(&file_name), data).map_err(|e| e.to_string())?;
    Ok(file_name)
}

/// 저장된 이미지 파일의 전체 경로를 반환한다.
pub fn image_path(app: &AppHandle, file: &str) -> Result<PathBuf, String> {
    if !is_safe_file_name(file) {
        return Err("이미지 파일명이 올바르지 않습니다.".into());
    }
    Ok(cursor_dir(app)?.join(file))
}

/// 커서·펫 이미지 저장 폴더 ($APPDATA/cursors)
fn cursor_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|dir| dir.join(CURSOR_DIR))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_signatures_pass() {
        assert!(validate_image_bytes(b"\x89PNG\r\n\x1a\nrest", "png").is_ok());
        assert!(validate_image_bytes(b"\x89PNG\r\n\x1a\nrest", "PNG").is_ok());
        assert!(validate_image_bytes(&[0xFF, 0xD8, 0xFF, 0xE0], "jpg").is_ok());
        assert!(validate_image_bytes(&[0xFF, 0xD8, 0xFF, 0xE1], "jpeg").is_ok());
        assert!(validate_image_bytes(b"GIF87a...", "gif").is_ok());
        assert!(validate_image_bytes(b"GIF89a...", "gif").is_ok());
        assert!(validate_image_bytes(b"RIFF\x00\x00\x00\x00WEBP", "webp").is_ok());
    }

    #[test]
    fn corrupted_or_mismatched_signatures_fail_with_e3() {
        let expected = "이미지 파일이 손상되었거나 형식이 맞지 않습니다.";
        assert_eq!(
            validate_image_bytes(b"not a png", "png").unwrap_err(),
            expected
        );
        assert_eq!(
            validate_image_bytes(b"\x89PNG\r\n\x1a\n", "jpg").unwrap_err(),
            expected
        );
        assert_eq!(
            validate_image_bytes(b"RIFF\x00\x00\x00\x00WAVE", "webp").unwrap_err(),
            expected
        );
        assert_eq!(
            validate_image_bytes(b"RIFF\x00\x00\x00", "webp").unwrap_err(),
            expected
        );
        assert_eq!(
            validate_image_bytes(b"GIF86a", "gif").unwrap_err(),
            expected
        );
    }

    #[test]
    fn safe_file_name_checks() {
        assert!(is_safe_file_name("cursor-123.png"));
        assert!(!is_safe_file_name(""));
        assert!(!is_safe_file_name("../evil.png"));
        assert!(!is_safe_file_name("..\\..\\evil.png"));
        assert!(!is_safe_file_name("sub/cursor.png"));
        assert!(!is_safe_file_name("sub\\cursor.png"));
    }
}
