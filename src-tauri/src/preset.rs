//! 커서 프리셋 내보내기/가져오기.
//! 커서 모양 관련 설정과 (이미지 모드면) 이미지 원본을 base64로 담은 JSON 파일 하나로 주고받는다.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::images;
use crate::license::EntitlementState;
use crate::settings::{self, AppSettings, SettingsState};

const PRESET_APP: &str = "wobble";
const PRESET_VERSION: u32 = 1;
/// 프리셋 파일 최대 크기 (이미지 10MB의 base64 + 여유)
const MAX_PRESET_BYTES: u64 = 16 * 1024 * 1024;

/// 프리셋 파일 형식
#[derive(Serialize, Deserialize)]
struct Preset {
    app: String,
    version: u32,
    settings: AppSettings,
    image: Option<PresetImage>,
}

/// 프리셋에 포함된 이미지 (확장자 + base64 원본)
#[derive(Serialize, Deserialize)]
struct PresetImage {
    ext: String,
    data: String,
}

/// 현재 커서 설정을 프리셋 파일(.json)로 저장한다. (Pro 전용)
#[tauri::command]
pub fn export_preset(
    app: AppHandle,
    state: State<'_, SettingsState>,
    entitlement: State<'_, EntitlementState>,
    path: String,
) -> Result<(), String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<(), String> {
        if !entitlement.is_pro() {
            return Err("PRO_REQUIRED:preset".into());
        }
        let path = check_path(&path)?;
        let settings = state.current();
        let image = if settings.cursor_mode == "image" && !settings.image_file.is_empty() {
            let file = images::image_path(&app, &settings.image_file)?;
            let ext = file
                .extension()
                .map(|ext| ext.to_string_lossy().to_string())
                .unwrap_or_default();
            let data = fs::read(&file).map_err(|e| format!("이미지를 읽지 못했습니다: {e}"))?;
            Some(PresetImage {
                ext,
                data: base64_encode(&data),
            })
        } else {
            None
        };
        let preset = Preset {
            app: PRESET_APP.into(),
            version: PRESET_VERSION,
            settings,
            image,
        };
        let json = serde_json::to_string_pretty(&preset).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| format!("파일을 저장하지 못했습니다: {e}"))
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 프리셋 파일을 읽어 커서 모양 설정을 적용한다. (Pro 전용)
/// 흔들기 민감도·유지 시간·실제 커서·스포트라이트·클릭 효과처럼 사용 환경에 따른 값은 현재 값을 유지한다.
#[tauri::command]
pub fn import_preset(
    app: AppHandle,
    state: State<'_, SettingsState>,
    entitlement: State<'_, EntitlementState>,
    path: String,
) -> Result<AppSettings, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<AppSettings, String> {
        if !entitlement.is_pro() {
            return Err("PRO_REQUIRED:preset".into());
        }
        let path = check_path(&path)?;
        let size = fs::metadata(path).map_err(|e| e.to_string())?.len();
        if size > MAX_PRESET_BYTES {
            return Err("프리셋 파일이 너무 큽니다.".into());
        }
        let text = fs::read_to_string(path).map_err(|e| format!("파일을 읽지 못했습니다: {e}"))?;
        let preset: Preset =
            serde_json::from_str(&text).map_err(|_| "Wobble 프리셋 파일이 아닙니다.".to_string())?;
        if preset.app != PRESET_APP || preset.version > PRESET_VERSION {
            return Err("지원하지 않는 프리셋 파일입니다.".into());
        }

        let current = state.current();
        let mut imported = AppSettings {
            sensitivity: current.sensitivity,
            hold_ms: current.hold_ms,
            real_cursor: current.real_cursor.clone(),
            spotlight_shortcut: current.spotlight_shortcut.clone(),
            spotlight_radius: current.spotlight_radius,
            spotlight_dim: current.spotlight_dim,
            click_ripple: current.click_ripple.clone(),
            ripple_color: current.ripple_color.clone(),
            ripple_buttons: current.ripple_buttons.clone(),
            ripple_right_color: current.ripple_right_color.clone(),
            ripple_middle_color: current.ripple_middle_color.clone(),
            ..preset.settings
        };
        // 이미지가 함께 들어 있으면 내 커서 이미지로 저장, 없으면 기존 이미지 유지
        imported.image_file = match preset.image {
            Some(image) => {
                let data = base64_decode(&image.data)
                    .ok_or_else(|| "프리셋의 이미지 데이터가 손상되었습니다.".to_string())?;
                images::store_image(&app, &data, &image.ext, images::CURSOR_PREFIX)?
            }
            None => current.image_file,
        };
        settings::apply_settings(&app, &state, imported, true)
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 프리셋 경로가 .json 파일인지 확인한다.
fn check_path(path: &str) -> Result<&Path, String> {
    let path = Path::new(path);
    let is_json = path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("json"));
    if is_json {
        Ok(path)
    } else {
        Err("프리셋은 .json 파일만 사용할 수 있습니다.".into())
    }
}

const BASE64_CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// 표준 base64 인코딩 (패딩 포함)
pub(crate) fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let bytes = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let triple = (bytes[0] as u32) << 16 | (bytes[1] as u32) << 8 | bytes[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(BASE64_CHARS[(triple >> (18 - 6 * i) & 0x3f) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// 표준 base64 디코딩 (공백 무시, 형식이 틀리면 None)
pub(crate) fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let symbols: Vec<u8> = text
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if symbols.len() % 4 != 0 {
        return None;
    }
    let value = |b: u8| BASE64_CHARS.iter().position(|&c| c == b).map(|v| v as u32);
    let mut out = Vec::with_capacity(symbols.len() / 4 * 3);
    for chunk in symbols.chunks(4) {
        let pad = chunk.iter().rev().take_while(|&&b| b == b'=').count();
        if pad > 2 {
            return None;
        }
        let mut triple = 0u32;
        for &b in &chunk[..4 - pad] {
            triple = triple << 6 | value(b)?;
        }
        triple <<= 6 * pad as u32;
        let bytes = [(triple >> 16) as u8, (triple >> 8) as u8, triple as u8];
        out.extend_from_slice(&bytes[..3 - pad]);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_round_trip() {
        for data in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar"] {
            let encoded = base64_encode(data);
            assert_eq!(base64_decode(&encoded).as_deref(), Some(data));
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
    }
}
