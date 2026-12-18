//! F46 N2: IPC 오류 경계 공용 한/영 현지화 모듈
//! `ai.rs`에 있던 `ERROR_DETAIL_EN`·`localize_error_detail`·`localize_result`를 승격해
//! AI 모듈과 비-AI 10개 모듈의 모든 `#[tauri::command]` 오류 반환값을 같은 규칙으로 현지화한다.
//! `en` 모드에서는 대응표 치환 후 남은 한글 토큰을 제거해 한국어가 1자도 섞이지 않게 한다(V40).

use tauri::{AppHandle, Manager};

use crate::settings::SettingsState;

/// 프론트 오류 상세로 노출되는 한국어 진단 문구 → 영문 대응표.
/// 적용 시 긴 문구가 먼저 치환되도록 길이 내림차순으로 정렬해 사용한다.
pub(crate) const ERROR_DETAIL_EN: &[(&str, &str)] = &[
    // ---- ai.rs: WinHTTP 단계별 실패 ----
    ("WinHTTP 세션 초기화에 실패했습니다", "Failed to initialize WinHTTP session"),
    ("서버 연결에 실패했습니다", "Failed to connect to server"),
    ("HTTP 요청 생성에 실패했습니다", "Failed to create HTTP request"),
    ("HTTP 요청 전송에 실패했습니다", "Failed to send HTTP request"),
    ("HTTP 응답 수신에 실패했습니다", "Failed to receive HTTP response"),
    ("응답 데이터 크기 조회에 실패했습니다", "Failed to query response data size"),
    ("응답 데이터 읽기에 실패했습니다", "Failed to read response data"),
    ("현재 OS에서는 WinHTTP를 지원하지 않습니다", "WinHTTP is not supported on this OS"),
    ("요청이 취소되었습니다", "Request was cancelled"),
    // ---- ai.rs: WinHTTP 오류 코드 힌트 ----
    ("요청/응답 타임아웃", "request/response timed out"),
    ("호스트 DNS 조회 실패", "host DNS lookup failed"),
    ("서버에 연결할 수 없음", "cannot connect to server"),
    ("서버와의 연결이 중단됨", "connection to server was reset"),
    ("올바르지 않은 HTTP 응답", "invalid HTTP response"),
    ("TLS/보안 연결 실패", "TLS/secure connection failed"),
    ("WinHTTP 오류", "WinHTTP error"),
    // ---- ai.rs: URL 파싱 ----
    ("지원하지 않는 URL 스킴입니다 (http/https만 허용)", "Unsupported URL scheme (only http/https allowed)"),
    ("호스트가 비어 있습니다", "Host is empty"),
    ("잘못된 포트 번호입니다", "Invalid port number"),
    // ---- ai.rs: 응답 파싱 ----
    ("JSON 파싱 실패", "Failed to parse JSON"),
    ("지원하지 않는 AI 프로바이더입니다", "Unsupported AI provider"),
    ("Gemini 응답 후보(candidates)가 비어 있습니다", "Gemini returned no candidates"),
    ("Gemini 응답이 최대 토큰 제한으로 비어 있습니다", "Gemini response is empty due to the max token limit"),
    ("Gemini 응답이 차단되거나 비정상 종료되었습니다", "Gemini response was blocked or ended abnormally"),
    ("Gemini 요청이 차단되었습니다", "Gemini request was blocked"),
    ("AI 응답 본문이 비어 있습니다", "AI response body is empty"),
    ("응답 본문이 비어 있습니다", "response body is empty"),
    // ---- ai.rs: 노트·웹훅 ----
    ("전송할 내용이 비어 있습니다", "There is no content to send"),
    ("저장할 노트 내용이 비어 있습니다", "There is no note content to save"),
    ("기본 노트 경로를 확인할 수 없습니다", "Could not resolve the default note path"),
    ("노트 파일 메타데이터 조회 실패", "Failed to read note file metadata"),
    ("노트 디렉터리 생성 실패", "Failed to create note directory"),
    ("노트 폴더 생성 실패", "Failed to create note folder"),
    ("노트 폴더 열기 실패", "Failed to open note folder"),
    ("노트 파일 생성 실패", "Failed to create note file"),
    ("노트 파일 열기 실패", "Failed to open note file"),
    ("노트 파일 탐색 실패", "Failed to seek note file"),
    ("노트 파일 읽기 실패", "Failed to read note file"),
    ("노트 파일 쓰기 실패", "Failed to write note file"),
    // ---- clipboard_util.rs ----
    ("클립보드 메모리 잠금에 실패했습니다", "Failed to lock clipboard memory"),
    ("클립보드 비우기에 실패했습니다", "Failed to empty the clipboard"),
    ("클립보드 메모리 할당에 실패했습니다", "Failed to allocate clipboard memory"),
    ("클립보드 데이터 설정에 실패했습니다", "Failed to set clipboard data"),
    ("클립보드를 열 수 없습니다", "Could not open the clipboard"),
    ("현재 OS에서는 Win32 클립보드를 지원하지 않습니다", "Win32 clipboard is not supported on this OS"),
    // ---- dpapi.rs ----
    ("DPAPI Base64 디코딩 실패", "DPAPI Base64 decoding failed"),
    ("DPAPI 복호화 UTF-8 변환 실패", "DPAPI decrypted data is not valid UTF-8"),
    ("데이터가 너무 큽니다", "Data is too large"),
    ("DPAPI 암호화(CryptProtectData)에 실패했습니다", "DPAPI encryption (CryptProtectData) failed"),
    ("DPAPI 복호화(CryptUnprotectData)에 실패했습니다", "DPAPI decryption (CryptUnprotectData) failed"),
    // ---- images.rs ----
    ("이미지 데이터 형식이 올바르지 않습니다", "Invalid image data format"),
    ("이미지 파일이 손상되었거나 형식이 맞지 않습니다", "The image file is corrupted or has an unsupported format"),
    ("이미지는 10MB 이하여야 합니다", "Images must be 10MB or smaller"),
    ("PNG, WebP, GIF, JPG 이미지만 사용할 수 있습니다", "Only PNG, WebP, GIF, and JPG images are supported"),
    ("이미지 파일명이 올바르지 않습니다", "Invalid image file name"),
    // ---- pet.rs ----
    ("지원하지 않는 펫 표정입니다", "Unsupported pet mood"),
    ("pet-bubble 창을 찾을 수 없습니다", "Could not find the pet-bubble window"),
    ("지원되는 파일이 아닙니다", "Unsupported file"),
    ("파일 정보 조회 실패", "Failed to read file metadata"),
    ("이미지는 10MB 이하만 지원합니다", "Only images up to 10MB are supported"),
    ("이미지 읽기 실패", "Failed to read image"),
    ("텍스트 파일은 256KB 이하만 지원합니다", "Only text files up to 256KB are supported"),
    ("파일 읽기 실패", "Failed to read file"),
    ("주 모니터 정보를 가져올 수 없습니다", "Could not get primary monitor information"),
    // ---- preset.rs ----
    ("이미지를 읽지 못했습니다", "Could not read the image"),
    ("파일을 저장하지 못했습니다", "Could not save the file"),
    ("프리셋 파일이 너무 큽니다", "The preset file is too large"),
    ("파일을 읽지 못했습니다", "Could not read the file"),
    ("Wobble 프리셋 파일이 아닙니다", "Not a Wobble preset file"),
    ("지원하지 않는 프리셋 파일입니다", "Unsupported preset file"),
    ("프리셋의 이미지 데이터가 손상되었습니다", "The preset image data is corrupted"),
    ("프리셋은 .json 파일만 사용할 수 있습니다", "Presets must be .json files"),
    // ---- screen_capture.rs ----
    ("창 캡처에는 유효한 hwnd가 필요합니다", "Window capture requires a valid hwnd"),
    ("캡처 영역의 너비와 높이는 0보다 커야 합니다", "Capture region width and height must be greater than 0"),
    ("region-select 창을 찾을 수 없습니다", "Could not find the region-select window"),
    ("화면 DC를 가져오지 못했습니다", "Failed to get the screen DC"),
    ("호환 DC 생성에 실패했습니다", "Failed to create a compatible DC"),
    ("호환 비트맵 생성에 실패했습니다", "Failed to create a compatible bitmap"),
    ("화면 비트맵 복사에 실패했습니다", "Failed to copy the screen bitmap"),
    ("현재 OS에서는 Win32 화면 캡처를 지원하지 않습니다", "Win32 screen capture is not supported on this OS"),
    ("대상 창 영역을 조회할 수 없습니다", "Could not query the target window bounds"),
    ("대상 창 크기가 유효하지 않습니다", "The target window size is invalid"),
    ("현재 OS에서는 Win32 창 캡처를 지원하지 않습니다", "Win32 window capture is not supported on this OS"),
    // ---- spotlight.rs ----
    ("단독 Esc 키는 스포트라이트 단축키로 지정할 수 없습니다", "A standalone Esc key cannot be used as the spotlight shortcut"),
    // ---- app_icon.rs ----
    ("알 수 없는 아이콘", "Unknown icon"),
    // ---- chat_sessions.rs ----
    ("앱 데이터 경로를 확인할 수 없습니다", "Could not resolve the app data path"),
    ("세션 폴더 생성 실패", "Failed to create the session folder"),
    ("세션 직렬화 실패", "Failed to serialize the session"),
    ("세션 임시 파일 생성 실패", "Failed to create the session temp file"),
    ("세션 임시 파일 쓰기 실패", "Failed to write the session temp file"),
    ("세션 임시 파일 동기화 실패", "Failed to sync the session temp file"),
    ("세션 파일 교체 실패", "Failed to replace the session file"),
    ("내보내기 파일 쓰기 실패", "Failed to write the export file"),
    ("내보내기 폴더 생성 실패", "Failed to create the export folder"),
    // ---- office_doc.rs / mcp.rs / voice.rs (v0.6) ----
    ("지식 캐시 파일 쓰기 실패", "Failed to write the knowledge cache file"),
    ("지식 캐시 직렬화 실패", "Failed to serialize the knowledge cache"),
    ("MCP 서버 프로세스를 시작할 수 없습니다", "Could not start the MCP server process"),
    ("MCP 서버 응답 시간이 초과되었습니다", "The MCP server response timed out"),
    ("MCP 서버 응답 형식이 올바르지 않습니다", "The MCP server response format is invalid"),
    ("MCP 서버가 오류를 반환했습니다", "The MCP server returned an error"),
    ("MCP 서버와의 연결이 끊어졌습니다", "The connection to the MCP server was lost"),
    ("등록되지 않은 MCP 서버입니다", "Unregistered MCP server"),
    ("오디오 Base64 디코딩 실패", "Audio Base64 decoding failed"),
    ("음성 전사 응답에 text 필드가 없습니다", "The transcription response has no text field"),
    // ---- v0.7: knowledge_index.rs / office_doc.rs 격리 추출 ----
    ("지식 역색인 파일 쓰기 실패", "Failed to write the knowledge index file"),
    ("지식 역색인 직렬화 실패", "Failed to serialize the knowledge index"),
    ("지식 색인 워커가 실행 중이 아닙니다", "The knowledge indexing worker is not running"),
    ("격리 추출 프로세스를 시작할 수 없습니다", "Could not start the isolated extraction process"),
    ("격리 추출 프로세스가 시간 내에 끝나지 않았습니다", "The isolated extraction process did not finish in time"),
    ("격리 추출 프로세스가 비정상 종료되었습니다", "The isolated extraction process exited abnormally"),
    ("격리 추출 결과를 해석할 수 없습니다", "Could not parse the isolated extraction result"),
    // ---- v0.7: local_ocr.rs ----
    ("OCR 언어팩이 설치되어 있지 않습니다", "No OCR language pack is installed"),
    ("OCR 엔진을 만들 수 없습니다", "Could not create the OCR engine"),
    ("PDF 문서를 열 수 없습니다", "Could not open the PDF document"),
    ("PDF 페이지를 렌더링할 수 없습니다", "Could not render the PDF page"),
    ("이미지를 디코딩할 수 없습니다", "Could not decode the image"),
    ("텍스트 인식에 실패했습니다", "Text recognition failed"),
    ("로컬 OCR은 PDF·이미지 파일만 지원합니다", "Local OCR supports only PDF and image files"),
    ("현재 OS에서는 로컬 OCR을 지원하지 않습니다", "Local OCR is not supported on this OS"),
    // ---- v0.7: mcp.rs 원격 Streamable HTTP · Claude 가져오기 ----
    ("원격 MCP 서버 인증에 실패했습니다", "Remote MCP server authentication failed"),
    ("원격 MCP 서버에 연결할 수 없습니다", "Could not connect to the remote MCP server"),
    ("원격 MCP 응답 형식이 올바르지 않습니다", "The remote MCP response format is invalid"),
    ("Claude Desktop 설정 파일을 읽을 수 없습니다", "Could not read the Claude Desktop config file"),
    ("Claude Desktop 설정 파일 형식이 올바르지 않습니다", "The Claude Desktop config file format is invalid"),
    ("사용자가 도구 실행을 거절했습니다", "The user declined the tool call"),
    ("비활성화된 MCP 서버입니다", "The MCP server is disabled"),
    ("도구 인자 JSON이 올바르지 않습니다", "The tool arguments JSON is invalid"),
    ("도구 실행 스레드가 비정상 종료되었습니다", "The tool execution thread terminated abnormally"),
    ("시크릿이 감지되어 원격 자동 폴백을 중단했습니다", "A secret was detected, so automatic fallback to a remote model was stopped"),
    // ---- v0.7: wobble_pack.rs ----
    ("팩 파일을 읽을 수 없습니다", "Could not read the pack file"),
    ("팩 파일 쓰기 실패", "Failed to write the pack file"),
    ("팩 직렬화 실패", "Failed to serialize the pack"),
    ("내보낼 항목이 없습니다", "There is nothing to export"),
    ("저장 경로가 올바르지 않습니다", "The save path is invalid"),
];

/// 한글 음절·자모 여부 (N2/V40 검증용)
pub(crate) fn is_hangul(c: char) -> bool {
    matches!(c as u32, 0xAC00..=0xD7A3 | 0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xD7B0..=0xD7FF)
}

/// 오류 상세를 현재 언어에 맞춘다. ko는 원문 유지, en은 대응표로 치환한 뒤
/// OS 메시지 등 남은 한글 토큰을 제거해 한국어가 1자도 섞이지 않게 한다.
pub(crate) fn localize_error_detail(lang: &str, message: &str) -> String {
    if lang == "ko" || !message.chars().any(is_hangul) {
        return message.to_string();
    }
    let mut table: Vec<&(&str, &str)> = ERROR_DETAIL_EN.iter().collect();
    table.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
    let mut out = message.to_string();
    for (ko, en) in table {
        if out.contains(ko) {
            out = out.replace(ko, en);
        }
    }
    if !out.chars().any(is_hangul) {
        return out;
    }
    // 안전망: `E16:` 같은 오류 코드 접두는 보존하고, 한글이 포함된 공백 단위 토큰을 제거한다
    let (code_prefix, rest) = match out.split_once(':') {
        Some((code, rest))
            if (2..=4).contains(&code.len())
                && code.starts_with('E')
                && code[1..].chars().all(|c| c.is_ascii_digit()) =>
        {
            (format!("{code}:"), rest.to_string())
        }
        _ => (String::new(), out.clone()),
    };
    let kept: Vec<&str> = rest
        .split_whitespace()
        .filter(|tok| !tok.chars().any(is_hangul))
        .collect();
    let cleaned = kept
        .join(" ")
        .replace(" :", ":")
        .replace("( ", "(")
        .replace(" )", ")");
    let cleaned = cleaned.trim().trim_end_matches([':', ',']).trim();
    if cleaned.chars().any(|c| c.is_ascii_alphanumeric()) {
        format!("{code_prefix}{cleaned}")
    } else {
        format!("{code_prefix}Operation failed")
    }
}

/// 현재 해석된 UI 언어(`ko`/`en`)를 반환한다. (설정 상태 미등록 시 `ko`)
pub(crate) fn current_lang(app: &AppHandle) -> String {
    app.try_state::<SettingsState>()
        .map(|s| s.language_info().resolved)
        .unwrap_or_else(|| "ko".to_string())
}

/// 현재 UI 언어로 오류 결과를 현지화한다. (모든 IPC 커맨드 경계 공용)
pub(crate) fn localize_result<T>(app: &AppHandle, result: Result<T, String>) -> Result<T, String> {
    result.map_err(|e| localize_error_detail(&current_lang(app), &e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_table_entry_is_hangul_free_in_english_v40() {
        for (ko, en) in ERROR_DETAIL_EN {
            assert!(ko.chars().any(is_hangul), "원문에 한글이 없음: {ko}");
            assert!(!en.chars().any(is_hangul), "영문에 한글이 섞임: {en}");
            let localized = localize_error_detail("en", ko);
            assert!(!localized.chars().any(is_hangul), "{ko} → {localized}");
        }
        // 11개 모듈 오류 샘플 56건 이상 대응
        assert!(ERROR_DETAIL_EN.len() >= 56);
    }

    #[test]
    fn module_error_samples_have_zero_hangul_in_english_v40() {
        let samples = [
            "클립보드를 열 수 없습니다.",
            "DPAPI 복호화 UTF-8 변환 실패: invalid utf-8",
            "이미지는 10MB 이하여야 합니다.",
            "지원하지 않는 펫 표정입니다: angry",
            "파일 정보 조회 실패: 지정된 파일을 찾을 수 없습니다. (os error 2)",
            "Wobble 프리셋 파일이 아닙니다.",
            "캡처 영역의 너비와 높이는 0보다 커야 합니다.",
            "단독 Esc 키는 스포트라이트 단축키로 지정할 수 없습니다.",
            "알 수 없는 아이콘: rainbow",
            "세션 임시 파일 쓰기 실패: 디스크 공간이 부족합니다.",
            "E16:서버 연결에 실패했습니다: api.openai.com:443 (code=12029, 서버에 연결할 수 없음)",
            "E29:내보내기 파일 쓰기 실패: 액세스가 거부되었습니다.",
            "MCP 서버 응답 시간이 초과되었습니다.",
            "완전히 미등록된 한국어 오류",
        ];
        for s in samples {
            let en = localize_error_detail("en", s);
            assert!(!en.chars().any(is_hangul), "{s} → {en}");
            assert!(!en.trim().is_empty());
            // ko 모드는 원문 그대로 유지
            assert_eq!(localize_error_detail("ko", s), s);
        }
        // 코드 접두사 보존 + 미등록 한글만 있으면 Operation failed
        assert_eq!(localize_error_detail("en", "E29:완전히 미등록"), "E29:Operation failed");
        assert_eq!(
            localize_error_detail("en", "알 수 없는 아이콘: rainbow"),
            "Unknown icon: rainbow"
        );
    }
}
