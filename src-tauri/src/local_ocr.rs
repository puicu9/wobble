//! F49: OS 내장 로컬 OCR (WinRT `Windows.Data.Pdf` + `Windows.Media.Ocr` — 별도 모델 번들 0, ⚑V7-2 A안)
//! - 파이프라인: 파일 바이트 → `InMemoryRandomAccessStream` → `PdfDocument::LoadFromStreamAsync` → 페이지별 PNG 렌더링
//!   → `BitmapDecoder` → `SoftwareBitmap` → `OcrEngine::RecognizeAsync` → 줄바꿈 결합
//! - 언어팩 미설치(`AvailableRecognizerLanguages` 0개 또는 엔진 생성 실패) 시 `E31:OCR_LANG_PACK_MISSING`
//! - Free는 최대 5페이지로 강제 클램프(`truncated_by_plan`), 호출은 HIL 확인 카드 클릭 후에만 (UI 책임)
//! - 완전 로컬 실행이므로 `local_only` 모드에서도 허용된다 (PC 밖 전송 없음)

use std::path::Path;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::license::EntitlementState;
use crate::settings::SettingsState;

/// Free 로컬 OCR 페이지 상한
pub(crate) const FREE_OCR_MAX_PAGES: u32 = 5;
/// Pro 1회 OCR 페이지 상한
pub(crate) const PRO_OCR_MAX_PAGES: u32 = 100;
/// OCR 대상 파일 최대 크기 (50MB)
const MAX_OCR_FILE_BYTES: u64 = 50 * 1024 * 1024;
/// OCR 허용 확장자 (PDF + 이미지)
pub(crate) const OCR_EXTENSIONS: [&str; 6] = ["pdf", "png", "jpg", "jpeg", "bmp", "tif"];
/// 추출 텍스트 최대 문자 수 (첨부 주입 상한과 동일 계열)
const MAX_OCR_TEXT_CHARS: usize = 100_000;

/// OCR 언어팩 진단 결과
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct OcrLanguageStatus {
    pub available: bool,
    pub installed_tags: Vec<String>,
    pub recommended_tag: String,
}

/// 로컬 OCR 추출 결과
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OcrExtractResult {
    pub file_path: String,
    pub file_name: String,
    pub pages_processed: u32,
    pub total_pages: u32,
    pub truncated_by_plan: bool,
    pub text: String,
    /// 항상 true (첨부 칩 OCR 배지)
    pub ocr: bool,
}

/// 요청 페이지 수를 엔타이틀먼트 기준으로 클램프한다. 반환: (처리 페이지 수, Free 상한으로 잘렸는지)
pub(crate) fn clamp_ocr_pages(requested: Option<u32>, total_pages: u32, is_pro: bool) -> (u32, bool) {
    let plan_cap = if is_pro { PRO_OCR_MAX_PAGES } else { FREE_OCR_MAX_PAGES };
    let want = requested.filter(|n| *n > 0).unwrap_or(plan_cap).min(plan_cap);
    let pages = want.min(total_pages);
    let truncated = !is_pro && total_pages > FREE_OCR_MAX_PAGES;
    (pages, truncated)
}

/// 설치된 OCR 언어 중 사용할 언어 태그를 고른다. (선호 → UI 언어 → 첫 번째, 없으면 E31)
pub(crate) fn pick_ocr_language(installed: &[String], preferred: &str, ui_lang: &str) -> Result<String, String> {
    if installed.is_empty() {
        return Err("E31:OCR_LANG_PACK_MISSING: OCR 언어팩이 설치되어 있지 않습니다.".into());
    }
    let find = |prefix: &str| installed.iter().find(|t| t.to_ascii_lowercase().starts_with(&prefix.to_ascii_lowercase())).cloned();
    if preferred != "auto" && !preferred.trim().is_empty() {
        if let Some(t) = find(preferred).or_else(|| find(preferred.split('-').next().unwrap_or(preferred))) {
            return Ok(t);
        }
        return Err("E31:OCR_LANG_PACK_MISSING: OCR 언어팩이 설치되어 있지 않습니다.".into());
    }
    let ui_prefix = if ui_lang == "ko" { "ko" } else { "en" };
    Ok(find(ui_prefix).unwrap_or_else(|| installed[0].clone()))
}

fn lower_ext(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default()
}

/// 파일 형식·존재·크기를 검사한다. (PDF·이미지 외 E23)
pub(crate) fn check_ocr_file(path: &Path) -> Result<String, String> {
    let ext = lower_ext(path);
    if !OCR_EXTENSIONS.contains(&ext.as_str()) {
        return Err("E23:UNSUPPORTED_FILE_TYPE: 로컬 OCR은 PDF·이미지 파일만 지원합니다.".into());
    }
    let meta = std::fs::metadata(path).map_err(|_| "E23:FILE_NOT_FOUND".to_string())?;
    if !meta.is_file() {
        return Err("E23:FILE_NOT_FOUND".into());
    }
    if meta.len() > MAX_OCR_FILE_BYTES {
        return Err("E23:FILE_TOO_LARGE".into());
    }
    Ok(ext)
}

// ===================================================================
// WinRT 구현
// ===================================================================

#[cfg(windows)]
mod winrt {
    use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
    use windows::Globalization::Language;
    use windows::Graphics::Imaging::{BitmapDecoder, SoftwareBitmap};
    use windows::Media::Ocr::OcrEngine;
    use windows::Storage::Streams::{DataWriter, InMemoryRandomAccessStream};
    use windows::core::HSTRING;

    fn e31(detail: &str, err: impl std::fmt::Display) -> String {
        format!("E31:OCR_FAILED: {detail} ({err})")
    }

    /// 설치된 OCR 인식 언어 태그 목록
    pub(super) fn installed_languages() -> Result<Vec<String>, String> {
        let langs = OcrEngine::AvailableRecognizerLanguages().map_err(|e| e31("OCR 엔진을 만들 수 없습니다.", e))?;
        let mut out = Vec::new();
        for lang in langs {
            if let Ok(tag) = lang.LanguageTag() {
                out.push(tag.to_string());
            }
        }
        Ok(out)
    }

    fn engine_for(tag: &str) -> Result<OcrEngine, String> {
        let lang = Language::CreateLanguage(&HSTRING::from(tag)).map_err(|e| e31("OCR 엔진을 만들 수 없습니다.", e))?;
        OcrEngine::TryCreateFromLanguage(&lang)
            .map_err(|_| "E31:OCR_LANG_PACK_MISSING: OCR 언어팩이 설치되어 있지 않습니다.".to_string())
    }

    fn stream_from_bytes(bytes: &[u8]) -> Result<InMemoryRandomAccessStream, String> {
        let stream = InMemoryRandomAccessStream::new().map_err(|e| e31("PDF 문서를 열 수 없습니다.", e))?;
        let writer = DataWriter::CreateDataWriter(&stream).map_err(|e| e31("PDF 문서를 열 수 없습니다.", e))?;
        writer.WriteBytes(bytes).map_err(|e| e31("PDF 문서를 열 수 없습니다.", e))?;
        writer.StoreAsync().and_then(|op| op.join()).map_err(|e| e31("PDF 문서를 열 수 없습니다.", e))?;
        writer.FlushAsync().and_then(|op| op.join()).map_err(|e| e31("PDF 문서를 열 수 없습니다.", e))?;
        let _ = writer.DetachStream();
        stream.Seek(0).map_err(|e| e31("PDF 문서를 열 수 없습니다.", e))?;
        Ok(stream)
    }

    fn recognize(engine: &OcrEngine, bitmap: &SoftwareBitmap) -> Result<String, String> {
        let result = engine
            .RecognizeAsync(bitmap)
            .and_then(|op| op.join())
            .map_err(|e| e31("텍스트 인식에 실패했습니다.", e))?;
        let mut lines = Vec::new();
        if let Ok(list) = result.Lines() {
            for line in list {
                if let Ok(t) = line.Text() {
                    lines.push(t.to_string());
                }
            }
        }
        if lines.is_empty() {
            return Ok(result.Text().map(|t| t.to_string()).unwrap_or_default());
        }
        Ok(lines.join("\n"))
    }

    fn decode_bitmap(stream: &InMemoryRandomAccessStream) -> Result<SoftwareBitmap, String> {
        let decoder = BitmapDecoder::CreateAsync(stream)
            .and_then(|op| op.join())
            .map_err(|e| e31("이미지를 디코딩할 수 없습니다.", e))?;
        decoder
            .GetSoftwareBitmapAsync()
            .and_then(|op| op.join())
            .map_err(|e| e31("이미지를 디코딩할 수 없습니다.", e))
    }

    /// PDF 총 페이지 수
    pub(super) fn pdf_page_count(bytes: &[u8]) -> Result<u32, String> {
        let stream = stream_from_bytes(bytes)?;
        let doc = PdfDocument::LoadFromStreamAsync(&stream)
            .and_then(|op| op.join())
            .map_err(|e| e31("PDF 문서를 열 수 없습니다.", e))?;
        doc.PageCount().map_err(|e| e31("PDF 문서를 열 수 없습니다.", e))
    }

    /// PDF 앞 `max_pages`페이지를 OCR해 페이지별 텍스트를 반환한다.
    pub(super) fn ocr_pdf(bytes: &[u8], max_pages: u32, tag: &str) -> Result<Vec<String>, String> {
        let engine = engine_for(tag)?;
        let max_dim = OcrEngine::MaxImageDimension().unwrap_or(2600).max(800) as f64;
        let stream = stream_from_bytes(bytes)?;
        let doc = PdfDocument::LoadFromStreamAsync(&stream)
            .and_then(|op| op.join())
            .map_err(|e| e31("PDF 문서를 열 수 없습니다.", e))?;
        let total = doc.PageCount().map_err(|e| e31("PDF 문서를 열 수 없습니다.", e))?;
        let mut pages = Vec::new();
        for i in 0..total.min(max_pages) {
            let page = doc.GetPage(i).map_err(|e| e31("PDF 페이지를 렌더링할 수 없습니다.", e))?;
            let out = InMemoryRandomAccessStream::new().map_err(|e| e31("PDF 페이지를 렌더링할 수 없습니다.", e))?;
            let opts = PdfPageRenderOptions::new().map_err(|e| e31("PDF 페이지를 렌더링할 수 없습니다.", e))?;
            // OCR 엔진 최대 이미지 크기 안에서 300dpi 수준으로 렌더링 (작은 글자 인식률 확보)
            if let Ok(size) = page.Size() {
                let (w, h) = (size.Width as f64, size.Height as f64);
                if w > 0.0 && h > 0.0 {
                    let scale = (300.0 / 96.0f64).min(max_dim / w.max(h));
                    let _ = opts.SetDestinationWidth((w * scale).round().max(1.0) as u32);
                    let _ = opts.SetDestinationHeight((h * scale).round().max(1.0) as u32);
                }
            }
            page.RenderWithOptionsToStreamAsync(&out, &opts)
                .and_then(|op| op.join())
                .map_err(|e| e31("PDF 페이지를 렌더링할 수 없습니다.", e))?;
            out.Seek(0).map_err(|e| e31("PDF 페이지를 렌더링할 수 없습니다.", e))?;
            let bitmap = decode_bitmap(&out)?;
            pages.push(recognize(&engine, &bitmap)?);
        }
        Ok(pages)
    }

    /// 이미지 1장을 OCR한다.
    pub(super) fn ocr_image(bytes: &[u8], tag: &str) -> Result<String, String> {
        let engine = engine_for(tag)?;
        let stream = stream_from_bytes(bytes)?;
        let bitmap = decode_bitmap(&stream)?;
        recognize(&engine, &bitmap)
    }
}

/// 언어팩 진단 (WinRT `OcrEngine::AvailableRecognizerLanguages`)
pub(crate) fn language_status(preferred: &str, ui_lang: &str) -> OcrLanguageStatus {
    #[cfg(windows)]
    let installed = winrt::installed_languages().unwrap_or_default();
    #[cfg(not(windows))]
    let installed: Vec<String> = Vec::new();
    let recommended = pick_ocr_language(&installed, preferred, ui_lang).unwrap_or_default();
    OcrLanguageStatus {
        available: !installed.is_empty(),
        installed_tags: installed,
        recommended_tag: recommended,
    }
}

/// 파일을 페이지별로 OCR한다. (PDF는 앞 `max_pages`페이지, 이미지는 1페이지 — 지식 색인 워커 공용)
pub(crate) fn ocr_file_pages(path: &Path, max_pages: u32, preferred_lang: &str) -> Result<Vec<String>, String> {
    let ext = check_ocr_file(path)?;
    #[cfg(windows)]
    {
        let installed = winrt::installed_languages()?;
        let tag = pick_ocr_language(&installed, preferred_lang, "ko")?;
        let bytes = std::fs::read(path).map_err(|_| "E23:FILE_READ_FAILED".to_string())?;
        if ext == "pdf" {
            winrt::ocr_pdf(&bytes, max_pages, &tag)
        } else {
            winrt::ocr_image(&bytes, &tag).map(|t| vec![t])
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (ext, max_pages, preferred_lang);
        Err("E31:OCR_FAILED: 현재 OS에서는 로컬 OCR을 지원하지 않습니다.".into())
    }
}

fn run_ocr(path: &Path, max_pages: Option<u32>, is_pro: bool, preferred: &str, ui_lang: &str) -> Result<OcrExtractResult, String> {
    let ext = check_ocr_file(path)?;
    #[cfg(windows)]
    let (texts, total) = {
        let installed = winrt::installed_languages()?;
        let tag = pick_ocr_language(&installed, preferred, ui_lang)?;
        let bytes = std::fs::read(path).map_err(|_| "E23:FILE_READ_FAILED".to_string())?;
        if ext == "pdf" {
            let total = winrt::pdf_page_count(&bytes)?;
            let (pages, _) = clamp_ocr_pages(max_pages, total, is_pro);
            (winrt::ocr_pdf(&bytes, pages, &tag)?, total)
        } else {
            (vec![winrt::ocr_image(&bytes, &tag)?], 1)
        }
    };
    #[cfg(not(windows))]
    let (texts, total): (Vec<String>, u32) = {
        let _ = (ext, preferred, ui_lang);
        return Err("E31:OCR_FAILED: 현재 OS에서는 로컬 OCR을 지원하지 않습니다.".into());
    };
    let (_, truncated) = clamp_ocr_pages(max_pages, total, is_pro);
    let mut text = String::new();
    for (i, t) in texts.iter().enumerate() {
        if t.trim().is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push_str("\n\n");
        }
        if total > 1 {
            text.push_str(&format!("[p.{}]\n", i + 1));
        }
        text.push_str(t.trim());
    }
    let text: String = text.chars().take(MAX_OCR_TEXT_CHARS).collect();
    if text.trim().is_empty() {
        return Err("E31:OCR_EMPTY: 텍스트 인식에 실패했습니다.".into());
    }
    Ok(OcrExtractResult {
        file_path: path.to_string_lossy().to_string(),
        file_name: path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
        pages_processed: texts.len() as u32,
        total_pages: total,
        truncated_by_plan: truncated,
        text,
        ocr: true,
    })
}

/// OCR 언어팩 진단 커맨드
#[tauri::command]
pub async fn check_local_ocr_languages(app: AppHandle) -> Result<OcrLanguageStatus, String> {
    let state = app.state::<SettingsState>();
    let preferred = state.ai_settings().ocr.preferred_lang;
    let ui = state.language_info().resolved;
    let result = tauri::async_runtime::spawn_blocking(move || language_status(&preferred, &ui))
        .await
        .map_err(|e| format!("E31:OCR_FAILED: {e}"));
    crate::error_i18n::localize_result(&app, result)
}

/// 로컬 OCR 실행 (HIL 확인 카드 클릭 후에만 호출 — Free 5페이지 강제, 실패 E31)
#[tauri::command]
pub async fn run_local_ocr_on_file(app: AppHandle, file_path: String, max_pages: Option<u32>) -> Result<OcrExtractResult, String> {
    let is_pro = app.state::<EntitlementState>().is_pro();
    let state = app.state::<SettingsState>();
    let preferred = state.ai_settings().ocr.preferred_lang;
    let ui = state.language_info().resolved;
    let path = std::path::PathBuf::from(file_path.trim());
    let result = tauri::async_runtime::spawn_blocking(move || run_ocr(&path, max_pages, is_pro, &preferred, &ui))
        .await
        .unwrap_or_else(|e| Err(format!("E31:OCR_FAILED: {e}")));
    crate::error_i18n::localize_result(&app, result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_ocr_is_clamped_to_five_pages_v43() {
        // Free: 요청과 무관하게 최대 5페이지 + 5페이지 초과 문서는 truncated_by_plan
        assert_eq!(clamp_ocr_pages(None, 12, false), (5, true));
        assert_eq!(clamp_ocr_pages(Some(50), 12, false), (5, true));
        assert_eq!(clamp_ocr_pages(Some(2), 12, false), (2, true));
        assert_eq!(clamp_ocr_pages(None, 3, false), (3, false));
        assert_eq!(clamp_ocr_pages(Some(0), 5, false), (5, false));
        // Pro: 요청 페이지 또는 문서 전체 (상한 100)
        assert_eq!(clamp_ocr_pages(None, 12, true), (12, false));
        assert_eq!(clamp_ocr_pages(Some(4), 12, true), (4, false));
        assert_eq!(clamp_ocr_pages(Some(500), 300, true), (PRO_OCR_MAX_PAGES, false));
    }

    #[test]
    fn missing_language_pack_maps_to_e31_v43() {
        let err = pick_ocr_language(&[], "auto", "ko").unwrap_err();
        assert!(err.starts_with("E31:OCR_LANG_PACK_MISSING"), "{err}");
        let installed = vec!["en-US".to_string(), "ko".to_string()];
        assert_eq!(pick_ocr_language(&installed, "auto", "ko").unwrap(), "ko");
        assert_eq!(pick_ocr_language(&installed, "auto", "en").unwrap(), "en-US");
        assert_eq!(pick_ocr_language(&installed, "ko-KR", "en").unwrap(), "ko");
        assert!(pick_ocr_language(&["en-US".to_string()], "ko-KR", "ko").unwrap_err().starts_with("E31:"));
        assert_eq!(pick_ocr_language(&["ja".to_string()], "auto", "ko").unwrap(), "ja");
        // E31 영문 현지화에 한글이 남지 않는다 (V40)
        let en = crate::error_i18n::localize_error_detail("en", &err);
        assert!(!en.chars().any(crate::error_i18n::is_hangul), "{en}");
    }

    #[test]
    fn ocr_rejects_unsupported_and_missing_files() {
        assert!(check_ocr_file(Path::new("C:\\nope\\a.docx")).unwrap_err().starts_with("E23:UNSUPPORTED_FILE_TYPE"));
        assert_eq!(check_ocr_file(Path::new("C:\\nope_wobble_zz\\a.pdf")).unwrap_err(), "E23:FILE_NOT_FOUND");
    }
}
