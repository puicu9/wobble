//! F44: 비침습 음성 입력(STT) WinHTTP `multipart/form-data` 클라이언트
//! - 프론트가 사용자 클릭/단축키 직후에만 녹음한 WAV(16kHz PCM) 또는 WebM 오디오를 받아 전사한다. (상시 감시 없음 — V38)
//! - 오디오 ≤15MB, 길이 Free 60초 / Pro 120초, STT URL은 localhost/127.0.0.1만 `http://` 허용(원격 `https://` 필수, E21)
//! - 커스텀 STT 키는 settings.rs에서 DPAPI 암호화 저장, 미설정·전사 실패는 E28

use std::time::Instant;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Manager};

use crate::license::EntitlementState;
use crate::settings::{self, AiSettings, StoredVoiceSettings};

/// 오디오 최대 크기 (15MB)
pub(crate) const MAX_AUDIO_BYTES: usize = 15 * 1024 * 1024;
/// 녹음 최대 길이 (Free 60초 / Pro 120초)
pub(crate) const FREE_MAX_SECS: f32 = 60.0;
pub(crate) const PRO_MAX_SECS: f32 = 120.0;
/// OpenAI 전사 엔드포인트
const OPENAI_TRANSCRIPTIONS_URL: &str = "https://api.openai.com/v1/audio/transcriptions";
/// 로컬 Whisper 기본 엔드포인트
pub(crate) const DEFAULT_LOCAL_WHISPER_URL: &str = "http://127.0.0.1:8000/v1";
/// 전사 요청 응답 대기 (60초)
const STT_TIMEOUT_MS: i32 = 60_000;

/// STT 전사 결과
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VoiceTranscribeResult {
    pub text: String,
    pub provider: String,
    pub latency_ms: u64,
}

/// 엔타이틀먼트별 녹음 최대 길이
pub(crate) fn max_duration_secs(is_pro: bool) -> f32 {
    if is_pro { PRO_MAX_SECS } else { FREE_MAX_SECS }
}

/// MIME을 (파일명, Content-Type)으로 정규화한다. (WAV/WebM만 허용)
pub(crate) fn normalize_audio_mime(mime: &str) -> Result<(&'static str, &'static str), String> {
    let m = mime.trim().to_ascii_lowercase();
    let base = m.split(';').next().unwrap_or("").trim();
    match base {
        "audio/wav" | "audio/x-wav" | "audio/wave" | "audio/vnd.wave" => Ok(("voice.wav", "audio/wav")),
        "audio/webm" | "video/webm" => Ok(("voice.webm", "audio/webm")),
        _ => Err("E28:STT_UNSUPPORTED_FORMAT".into()),
    }
}

/// 오디오 크기·길이를 검증한다. (V38)
pub(crate) fn validate_audio(bytes_len: usize, duration_secs: f32, is_pro: bool) -> Result<(), String> {
    if bytes_len == 0 {
        return Err("E28:STT_EMPTY".into());
    }
    if bytes_len > MAX_AUDIO_BYTES {
        return Err("E28:STT_AUDIO_TOO_LARGE".into());
    }
    if !duration_secs.is_finite() || duration_secs < 0.0 || duration_secs > max_duration_secs(is_pro) {
        return Err("E28:STT_DURATION_EXCEEDED".into());
    }
    Ok(())
}

/// 프로바이더별 전사 URL과 Bearer 키를 결정한다. (URL 위반 E21, 미설정 E28)
pub(crate) fn resolve_stt_endpoint(ai: &AiSettings) -> Result<(String, Option<String>), String> {
    let voice: &StoredVoiceSettings = &ai.voice;
    match voice.stt_provider.as_str() {
        "active_openai" => {
            let key = ai.config_for("openai").api_key.trim().to_string();
            if key.is_empty() {
                return Err("E28:STT_NOT_CONFIGURED".into());
            }
            Ok((OPENAI_TRANSCRIPTIONS_URL.to_string(), Some(key)))
        }
        "local_whisper" => {
            let base = if voice.stt_base_url.trim().is_empty() {
                DEFAULT_LOCAL_WHISPER_URL.to_string()
            } else {
                voice.stt_base_url.trim().trim_end_matches('/').to_string()
            };
            settings::validate_compat_base_url(&base)?;
            let url = if base.ends_with("/audio/transcriptions") {
                base
            } else if base.ends_with("/v1") {
                format!("{base}/audio/transcriptions")
            } else {
                format!("{base}/v1/audio/transcriptions")
            };
            let key = Some(voice.stt_api_key.trim().to_string()).filter(|k| !k.is_empty());
            Ok((url, key))
        }
        "custom_endpoint" => {
            let url = voice.stt_base_url.trim().to_string();
            if url.is_empty() {
                return Err("E28:STT_NOT_CONFIGURED".into());
            }
            settings::validate_compat_base_url(&url)?;
            let key = Some(voice.stt_api_key.trim().to_string()).filter(|k| !k.is_empty());
            Ok((url, key))
        }
        _ => Err("E28:STT_NOT_CONFIGURED".into()),
    }
}

/// `multipart/form-data` 본문을 조립한다. (file · model · language(auto 제외))
pub(crate) fn build_multipart(
    boundary: &str,
    audio: &[u8],
    filename: &str,
    content_type: &str,
    model: &str,
    language: Option<&str>,
) -> Vec<u8> {
    let mut body = Vec::with_capacity(audio.len() + 512);
    let text_part = |name: &str, value: &str, body: &mut Vec<u8>| {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes());
        body.extend_from_slice(value.as_bytes());
        body.extend_from_slice(b"\r\n");
    };
    text_part("model", model, &mut body);
    if let Some(lang) = language {
        text_part("language", lang, &mut body);
    }
    text_part("response_format", "json", &mut body);
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n").as_bytes(),
    );
    body.extend_from_slice(format!("Content-Type: {content_type}\r\n\r\n").as_bytes());
    body.extend_from_slice(audio);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

/// 오디오 본문과 충돌하지 않는 경계 문자열을 만든다.
fn make_boundary(audio: &[u8]) -> String {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut n = 0u32;
    loop {
        let b = format!("----WobbleVoiceBoundary{seed:x}{n}");
        if !audio.windows(b.len()).any(|w| w == b.as_bytes()) {
            return b;
        }
        n += 1;
    }
}

/// 전사 응답 JSON의 `text`를 꺼낸다. (공백만이면 E28:STT_EMPTY)
pub(crate) fn parse_transcription(resp: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(resp.trim())
        .map_err(|_| "E28:STT_REQUEST_FAILED: 음성 전사 응답에 text 필드가 없습니다.".to_string())?;
    let text = v
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| "E28:STT_REQUEST_FAILED: 음성 전사 응답에 text 필드가 없습니다.".to_string())?
        .trim()
        .to_string();
    if text.is_empty() {
        return Err("E28:STT_EMPTY".into());
    }
    Ok(text)
}

fn transcribe_impl(
    ai: &AiSettings,
    is_pro: bool,
    audio_base64: &str,
    mime_type: &str,
    duration_secs: f32,
) -> Result<VoiceTranscribeResult, String> {
    if !ai.voice.stt_enabled {
        return Err("E28:STT_NOT_CONFIGURED".into());
    }
    let (filename, content_type) = normalize_audio_mime(mime_type)?;
    // Base64 길이로 먼저 상한을 거른다 (디코딩 전 메모리 보호)
    let b64 = audio_base64
        .split_once(";base64,")
        .map(|(_, rest)| rest)
        .unwrap_or(audio_base64)
        .trim();
    if b64.len() / 4 * 3 > MAX_AUDIO_BYTES + 3 {
        return Err("E28:STT_AUDIO_TOO_LARGE".into());
    }
    let audio = crate::preset::base64_decode(b64)
        .ok_or_else(|| "E28:STT_REQUEST_FAILED: 오디오 Base64 디코딩 실패".to_string())?;
    validate_audio(audio.len(), duration_secs, is_pro)?;
    let (url, key) = resolve_stt_endpoint(ai)?;
    let language = Some(ai.voice.stt_lang.as_str()).filter(|l| *l != "auto");
    let boundary = make_boundary(&audio);
    let body = build_multipart(&boundary, &audio, filename, content_type, &ai.voice.stt_model, language);
    let auth = key.map(|k| format!("Authorization: Bearer {k}"));
    let headers: Vec<&str> = auth.iter().map(String::as_str).collect();
    let started = Instant::now();
    let resp = crate::ai::http_request_raw(
        "POST",
        &url,
        &headers,
        Some(&format!("multipart/form-data; boundary={boundary}")),
        &body,
        STT_TIMEOUT_MS,
    )
    .map_err(|e| format!("E28:STT_REQUEST_FAILED: {e}"))?;
    let text = parse_transcription(&resp)?;
    Ok(VoiceTranscribeResult {
        text,
        provider: ai.voice.stt_provider.clone(),
        latency_ms: started.elapsed().as_millis() as u64,
    })
}

/// 녹음 오디오를 STT 엔드포인트로 전사한다. (V38 검증, URL E21, 미설정·실패 E28)
#[tauri::command]
pub async fn transcribe_voice_audio(
    app: AppHandle,
    audio_base64: String,
    mime_type: String,
    duration_secs: f32,
) -> Result<VoiceTranscribeResult, String> {
    let ai = app.state::<settings::SettingsState>().ai_settings();
    let is_pro = app.state::<EntitlementState>().is_pro();
    let result = tauri::async_runtime::spawn_blocking(move || {
        transcribe_impl(&ai, is_pro, &audio_base64, &mime_type, duration_secs)
    })
    .await
    .unwrap_or_else(|e| Err(format!("E28:STT_REQUEST_FAILED: {e}")));
    crate::error_i18n::localize_result(&app, result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multipart_body_has_boundary_filename_model_language_v38() {
        let body = build_multipart("BOUND", b"RIFFdata", "voice.wav", "audio/wav", "whisper-1", Some("ko"));
        let text = String::from_utf8_lossy(&body);
        assert!(text.starts_with("--BOUND\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nwhisper-1\r\n"));
        assert!(text.contains("name=\"language\"\r\n\r\nko\r\n"));
        assert!(text.contains("name=\"file\"; filename=\"voice.wav\"\r\nContent-Type: audio/wav\r\n\r\nRIFFdata\r\n"));
        assert!(text.ends_with("--BOUND--\r\n"));
        // auto 언어는 language 파트를 넣지 않는다
        let auto = build_multipart("B", b"x", "voice.webm", "audio/webm", "m", None);
        assert!(!String::from_utf8_lossy(&auto).contains("name=\"language\""));
        // 경계 문자열은 오디오 본문과 충돌하지 않는다
        let b = make_boundary(b"----WobbleVoiceBoundary");
        assert!(b.starts_with("----WobbleVoiceBoundary") && b.len() > 23);
    }

    #[test]
    fn audio_limits_and_mime_v38() {
        assert_eq!(normalize_audio_mime("audio/wav").unwrap(), ("voice.wav", "audio/wav"));
        assert_eq!(normalize_audio_mime("audio/webm;codecs=opus").unwrap(), ("voice.webm", "audio/webm"));
        assert_eq!(normalize_audio_mime("audio/mp3").unwrap_err(), "E28:STT_UNSUPPORTED_FORMAT");
        assert!(validate_audio(1000, 59.9, false).is_ok());
        assert_eq!(validate_audio(1000, 61.0, false).unwrap_err(), "E28:STT_DURATION_EXCEEDED");
        assert!(validate_audio(1000, 119.0, true).is_ok());
        assert_eq!(validate_audio(1000, 121.0, true).unwrap_err(), "E28:STT_DURATION_EXCEEDED");
        assert_eq!(validate_audio(1000, f32::NAN, true).unwrap_err(), "E28:STT_DURATION_EXCEEDED");
        assert_eq!(validate_audio(MAX_AUDIO_BYTES + 1, 1.0, true).unwrap_err(), "E28:STT_AUDIO_TOO_LARGE");
        assert_eq!(validate_audio(0, 1.0, true).unwrap_err(), "E28:STT_EMPTY");
    }

    #[test]
    fn stt_endpoint_url_rules_e21_v38() {
        let mut ai = AiSettings::default();
        // active_openai: OpenAI 키 없으면 E28
        assert_eq!(resolve_stt_endpoint(&ai).unwrap_err(), "E28:STT_NOT_CONFIGURED");
        ai.provider_configs.get_mut("openai").unwrap().api_key = "sk-test".into();
        assert_eq!(resolve_stt_endpoint(&ai).unwrap().0, OPENAI_TRANSCRIPTIONS_URL);
        // local_whisper: 127.0.0.1 http 허용 + /v1 보정
        ai.voice.stt_provider = "local_whisper".into();
        ai.voice.stt_base_url = "http://127.0.0.1:8000/v1".into();
        assert_eq!(resolve_stt_endpoint(&ai).unwrap(), ("http://127.0.0.1:8000/v1/audio/transcriptions".into(), None));
        ai.voice.stt_base_url = "http://localhost:9000".into();
        assert_eq!(resolve_stt_endpoint(&ai).unwrap().0, "http://localhost:9000/v1/audio/transcriptions");
        // 외부 평문 http는 E21
        ai.voice.stt_base_url = "http://stt.example.com/v1".into();
        assert_eq!(resolve_stt_endpoint(&ai).unwrap_err(), "E21:INVALID_ENDPOINT_URL");
        // custom_endpoint: https 원격 허용 + 키 Bearer, 빈 URL은 E28
        ai.voice.stt_provider = "custom_endpoint".into();
        ai.voice.stt_base_url = "https://stt.example.com/v1/audio/transcriptions".into();
        ai.voice.stt_api_key = "custom-key".into();
        assert_eq!(resolve_stt_endpoint(&ai).unwrap(), (ai.voice.stt_base_url.clone(), Some("custom-key".into())));
        ai.voice.stt_base_url = String::new();
        assert_eq!(resolve_stt_endpoint(&ai).unwrap_err(), "E28:STT_NOT_CONFIGURED");
        // 전사 비활성 시 E28
        assert_eq!(transcribe_impl(&AiSettings::default(), true, "", "audio/wav", 1.0).unwrap_err(), "E28:STT_NOT_CONFIGURED");
    }

    #[test]
    fn transcription_response_parsing() {
        assert_eq!(parse_transcription(r#"{"text":"  안녕하세요 "}"#).unwrap(), "안녕하세요");
        assert_eq!(parse_transcription(r#"{"text":"   "}"#).unwrap_err(), "E28:STT_EMPTY");
        assert!(parse_transcription("not json").unwrap_err().starts_with("E28:"));
        assert!(parse_transcription(r#"{"error":"x"}"#).unwrap_err().starts_with("E28:"));
    }
}
