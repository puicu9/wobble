//! F42: 오피스 문서(.pdf/.docx/.xlsx) 순수 Rust 파싱 · Zip Bomb 방어 · 지식 폴더 추출 캐시
//! - 오류 코드 1:1 분리: 형식·매크로·용량·미존재 = `E23`, 텍스트 추출 실패(스캔·빈 문서·암호화·손상·Zip Bomb) = `E25` (V36)
//! - Zip Bomb 방어: ZIP 헤더의 압축 해제 크기를 믿지 않고 실제 해제 바이트를 스트리밍으로 누적 측정한다.
//! - `knowledge_cache.json`: `canonical_path + mtime + size` 키 캐시, 20MB 상한(오래된 순 축출), 손상 시 자동 초기화.

use std::collections::BTreeMap;
#[cfg(test)]
use std::collections::HashSet;
use std::fs;
use std::io::{Cursor, Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, UNIX_EPOCH};
#[cfg(test)]
use std::time::SystemTime;

use quick_xml::events::Event;
use quick_xml::reader::Reader;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::license::EntitlementState;

/// 허용 오피스 확장자 3종
pub(crate) const OFFICE_EXTENSIONS: [&str; 3] = ["pdf", "docx", "xlsx"];
/// 매크로 포함 가능 형식 (E23 차단)
pub(crate) const MACRO_EXTENSIONS: [&str; 3] = ["docm", "xlsm", "xlsb"];
/// 오피스 파일 최대 크기 (10MB)
pub(crate) const MAX_OFFICE_FILE_BYTES: u64 = 10 * 1024 * 1024;
/// ZIP 단일 XML 엔트리 최대 해제 크기 (20MB)
pub(crate) const MAX_XML_ENTRY_BYTES: u64 = 20 * 1024 * 1024;
/// ZIP 아카이브 전체 누적 해제 크기 (50MB)
pub(crate) const MAX_ZIP_TOTAL_BYTES: u64 = 50 * 1024 * 1024;
/// 말풍선 직접 첨부 추출 상한 (12,000자)
pub(crate) const MAX_ATTACHMENT_CHARS: usize = 12_000;
/// 지식 폴더 RAG 캐시 파일당 추출 상한 (100,000자)
pub(crate) const MAX_RAG_DOC_CHARS: usize = 100_000;
/// 지식 캐시 파일 최대 크기 (20MB)
#[cfg(test)]
pub(crate) const MAX_CACHE_BYTES: usize = 20 * 1024 * 1024;
/// 지식 캐시 파일명
const KNOWLEDGE_CACHE_FILE: &str = "knowledge_cache.json";

const ERR_EMPTY: &str = "E25:OFFICE_EXTRACT_EMPTY";
const ERR_ENCRYPTED: &str = "E25:OFFICE_ENCRYPTED";
const ERR_CORRUPT: &str = "E25:OFFICE_CORRUPT_OR_BOMB";

/// 지식 폴더 색인 요약 (설정 창 표시용)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeIndexSummary {
    pub total_files: u32,
    pub office_files: u32,
    pub skipped_no_text_files: u32,
    pub skipped_other_files: u32,
    /// UNIX epoch 초
    pub updated_at: u64,
}

/// 문서 내 위치별 추출 텍스트 (PDF 페이지 · XLSX 시트 · DOCX 전체)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CachedDocSection {
    /// "p.1" | "Sheet1" | "" (docx)
    pub location: String,
    pub text: String,
}

/// 캐시된 문서 1건
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CachedDocEntry {
    pub canonical_path: String,
    pub mtime_secs: u64,
    pub size_bytes: u64,
    /// "pdf" | "docx" | "xlsx"
    pub doc_type: String,
    pub sections: Vec<CachedDocSection>,
    pub skipped_no_text: bool,
    /// UNIX 초 (20MB 초과 시 오래된 순 축출 기준)
    pub cached_at: u64,
}

/// `knowledge_cache.json` 최상위 구조
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeCacheFile {
    /// 항상 1
    pub version: u32,
    pub summary: KnowledgeIndexSummary,
    /// key = canonical_path (소문자 정규화)
    pub entries: BTreeMap<String, CachedDocEntry>,
}

#[cfg(test)]
impl Default for KnowledgeCacheFile {
    fn default() -> Self {
        Self {
            version: 1,
            summary: KnowledgeIndexSummary::default(),
            entries: BTreeMap::new(),
        }
    }
}

/// 문서 추출 결과
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractedDoc {
    pub doc_type: String,
    pub sections: Vec<CachedDocSection>,
    /// PDF 페이지 수 / XLSX 시트 수 (DOCX는 None)
    pub page_or_sheet_count: Option<u32>,
}

impl ExtractedDoc {
    /// 섹션 텍스트를 위치 머리말과 함께 하나로 합친다. (직접 첨부 프롬프트 주입용)
    pub fn joined_text(&self) -> String {
        let mut out = String::new();
        for s in &self.sections {
            if !out.is_empty() {
                out.push_str("\n\n");
            }
            if !s.location.is_empty() {
                out.push_str(&format!("[{}]\n", s.location));
            }
            out.push_str(&s.text);
        }
        out
    }
}

/// ZIP 스트리밍 해제 상한 (테스트에서 작은 값으로 주입 가능)
#[derive(Clone, Copy, Debug)]
pub(crate) struct ZipLimits {
    pub entry: u64,
    pub total: u64,
}

impl Default for ZipLimits {
    fn default() -> Self {
        Self {
            entry: MAX_XML_ENTRY_BYTES,
            total: MAX_ZIP_TOTAL_BYTES,
        }
    }
}

#[cfg(test)]
fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn lower_ext(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default()
}

/// 경로가 매크로 형식 확장자인지 확인한다.
pub(crate) fn is_macro_path(path: &Path) -> bool {
    MACRO_EXTENSIONS.contains(&lower_ext(path).as_str())
}

/// 파일 형식·크기·존재 여부를 검사한다. (E23 전용 — 추출 전 단계)
pub(crate) fn check_office_file(path: &Path) -> Result<(String, u64), String> {
    if is_macro_path(path) {
        return Err("E23:UNSUPPORTED_FILE_TYPE".into());
    }
    let ext = lower_ext(path);
    if !OFFICE_EXTENSIONS.contains(&ext.as_str()) {
        return Err("E23:UNSUPPORTED_FILE_TYPE".into());
    }
    if !path.is_file() {
        return Err("E23:FILE_NOT_FOUND".into());
    }
    let size = fs::metadata(path)
        .map_err(|_| "E23:FILE_NOT_FOUND".to_string())?
        .len();
    if size > MAX_OFFICE_FILE_BYTES {
        return Err("E23:FILE_TOO_LARGE".into());
    }
    Ok((ext, size))
}

/// 오피스 파일을 읽어 텍스트를 추출한다. (`max_chars`로 전체 문자 수 클램프)
pub(crate) fn extract_from_path(path: &Path, max_chars: usize) -> Result<ExtractedDoc, String> {
    let (doc_type, _size) = check_office_file(path)?;
    let bytes = fs::read(path).map_err(|_| "E23:FILE_READ_FAILED".to_string())?;
    extract_from_bytes(&doc_type, &bytes, max_chars, ZipLimits::default())
}

/// 바이트에서 문서 형식별로 텍스트를 추출한다.
pub(crate) fn extract_from_bytes(
    doc_type: &str,
    bytes: &[u8],
    max_chars: usize,
    limits: ZipLimits,
) -> Result<ExtractedDoc, String> {
    let mut doc = match doc_type {
        "pdf" => extract_pdf(bytes, limits)?,
        "docx" | "xlsx" => {
            // 암호 보호 OOXML은 ZIP이 아닌 OLE2 복합 문서(D0 CF 11 E0)로 저장된다
            if bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
                return Err(ERR_ENCRYPTED.into());
            }
            if doc_type == "docx" {
                extract_docx(bytes, limits)?
            } else {
                extract_xlsx(bytes, limits)?
            }
        }
        _ => return Err("E23:UNSUPPORTED_FILE_TYPE".into()),
    };
    clamp_sections(&mut doc.sections, max_chars);
    if doc.sections.iter().all(|s| s.text.trim().is_empty()) {
        return Err(ERR_EMPTY.into());
    }
    Ok(doc)
}

/// 섹션 텍스트를 정리(trim)하고 빈 섹션을 제거한 뒤 전체 문자 수를 `max_chars`로 자른다.
fn clamp_sections(sections: &mut Vec<CachedDocSection>, max_chars: usize) {
    let mut remaining = max_chars;
    let mut out = Vec::with_capacity(sections.len());
    for mut s in sections.drain(..) {
        let trimmed = s.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        if remaining == 0 {
            break;
        }
        let clipped: String = trimmed.chars().take(remaining).collect();
        remaining = remaining.saturating_sub(clipped.chars().count());
        s.text = clipped;
        out.push(s);
    }
    *sections = out;
}

// -------------------------------------------------------------------
// ZIP (DOCX / XLSX) — Zip Bomb 스트리밍 방어
// -------------------------------------------------------------------

/// 아카이브에서 엔트리 1개를 상한 내에서 스트리밍으로 읽는다. (없으면 None)
fn read_zip_entry<R: Read + Seek>(
    archive: &mut zip::ZipArchive<R>,
    name: &str,
    limits: ZipLimits,
    total: &mut u64,
) -> Result<Option<String>, String> {
    let entry = match archive.by_name(name) {
        Ok(e) => e,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(_) => return Err(ERR_CORRUPT.into()),
    };
    // 헤더의 uncompressed_size()는 위조 가능하므로 실제 해제 바이트만 신뢰한다
    let cap = limits.entry.min(limits.total.saturating_sub(*total));
    let mut buf = Vec::new();
    entry
        .take(cap + 1)
        .read_to_end(&mut buf)
        .map_err(|_| ERR_CORRUPT.to_string())?;
    if buf.len() as u64 > cap {
        return Err(ERR_CORRUPT.into());
    }
    *total += buf.len() as u64;
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn open_zip(bytes: &[u8]) -> Result<zip::ZipArchive<Cursor<&[u8]>>, String> {
    zip::ZipArchive::new(Cursor::new(bytes)).map_err(|_| ERR_CORRUPT.to_string())
}

/// DOCX: `word/document.xml`의 `<w:t>` 텍스트를 수집한다. (문단·행 끝 개행, 셀 구분 탭)
fn extract_docx(bytes: &[u8], limits: ZipLimits) -> Result<ExtractedDoc, String> {
    let mut archive = open_zip(bytes)?;
    let mut total = 0u64;
    let xml = read_zip_entry(&mut archive, "word/document.xml", limits, &mut total)?
        .ok_or_else(|| ERR_CORRUPT.to_string())?;
    let text = docx_xml_to_text(&xml)?;
    Ok(ExtractedDoc {
        doc_type: "docx".into(),
        sections: vec![CachedDocSection {
            location: String::new(),
            text,
        }],
        page_or_sheet_count: None,
    })
}

/// DOCX 본문 XML을 평문으로 변환한다.
pub(crate) fn docx_xml_to_text(xml: &str) -> Result<String, String> {
    let mut reader = Reader::from_str(xml);
    let mut out = String::new();
    let mut in_text = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                if e.local_name().as_ref() == b"t" {
                    in_text = true;
                }
            }
            Ok(Event::Empty(e)) => match e.local_name().as_ref() {
                b"tab" => out.push('\t'),
                b"br" | b"cr" => out.push('\n'),
                _ => {}
            },
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"t" => in_text = false,
                b"p" | b"tr" => out.push('\n'),
                b"tc" => out.push('\t'),
                _ => {}
            },
            Ok(Event::Text(t)) if in_text => {
                let s = t.unescape().map_err(|_| ERR_CORRUPT.to_string())?;
                out.push_str(&s);
            }
            Ok(Event::CData(c)) if in_text => {
                out.push_str(&String::from_utf8_lossy(&c));
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(ERR_CORRUPT.into()),
            _ => {}
        }
    }
    Ok(out)
}

/// XLSX: 공유 문자열 + 시트명 매핑 후 시트별 셀 값을 추출한다.
fn extract_xlsx(bytes: &[u8], limits: ZipLimits) -> Result<ExtractedDoc, String> {
    let mut archive = open_zip(bytes)?;
    let mut total = 0u64;
    let shared = match read_zip_entry(&mut archive, "xl/sharedStrings.xml", limits, &mut total)? {
        Some(xml) => parse_shared_strings(&xml)?,
        None => Vec::new(),
    };
    let workbook = read_zip_entry(&mut archive, "xl/workbook.xml", limits, &mut total)?
        .ok_or_else(|| ERR_CORRUPT.to_string())?;
    let rels = read_zip_entry(&mut archive, "xl/_rels/workbook.xml.rels", limits, &mut total)?
        .unwrap_or_default();
    let sheets = parse_workbook_sheets(&workbook)?;
    let rel_map = parse_relationships(&rels)?;

    let mut sections = Vec::new();
    for (idx, (name, rid)) in sheets.iter().enumerate() {
        let target = rel_map
            .get(rid)
            .map(|t| resolve_xl_target(t))
            .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", idx + 1));
        let Some(xml) = read_zip_entry(&mut archive, &target, limits, &mut total)? else {
            continue;
        };
        let text = sheet_xml_to_text(&xml, &shared)?;
        sections.push(CachedDocSection {
            location: name.clone(),
            text,
        });
    }
    Ok(ExtractedDoc {
        doc_type: "xlsx".into(),
        page_or_sheet_count: Some(sheets.len() as u32),
        sections,
    })
}

/// 관계 Target을 아카이브 내부 경로로 바꾼다. (`worksheets/sheet1.xml` → `xl/worksheets/sheet1.xml`)
fn resolve_xl_target(target: &str) -> String {
    let t = target.replace('\\', "/");
    if let Some(abs) = t.strip_prefix('/') {
        abs.to_string()
    } else {
        format!("xl/{}", t.trim_start_matches("./"))
    }
}

fn attr_value(e: &quick_xml::events::BytesStart<'_>, local: &[u8]) -> Option<String> {
    e.attributes().flatten().find_map(|a| {
        if a.key.local_name().as_ref() == local {
            a.unescape_value().ok().map(|v| v.into_owned())
        } else {
            None
        }
    })
}

/// `xl/sharedStrings.xml`의 `<si>` 단위 문자열 테이블을 만든다.
fn parse_shared_strings(xml: &str) -> Result<Vec<String>, String> {
    let mut reader = Reader::from_str(xml);
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_si = false;
    let mut in_t = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"si" => {
                    in_si = true;
                    current.clear();
                }
                b"t" if in_si => in_t = true,
                _ => {}
            },
            Ok(Event::Empty(e)) if e.local_name().as_ref() == b"si" => out.push(String::new()),
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"si" => {
                    in_si = false;
                    out.push(std::mem::take(&mut current));
                }
                b"t" => in_t = false,
                _ => {}
            },
            Ok(Event::Text(t)) if in_t => {
                current.push_str(&t.unescape().map_err(|_| ERR_CORRUPT.to_string())?);
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(ERR_CORRUPT.into()),
            _ => {}
        }
    }
    Ok(out)
}

/// `xl/workbook.xml`에서 (시트명, 관계 ID) 목록을 순서대로 읽는다.
fn parse_workbook_sheets(xml: &str) -> Result<Vec<(String, String)>, String> {
    let mut reader = Reader::from_str(xml);
    let mut out = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) if e.local_name().as_ref() == b"sheet" => {
                let name = attr_value(&e, b"name").unwrap_or_default();
                let rid = attr_value(&e, b"id").unwrap_or_default();
                out.push((name, rid));
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(ERR_CORRUPT.into()),
            _ => {}
        }
    }
    Ok(out)
}

/// 관계 파일(`.rels`)을 Id → Target 맵으로 읽는다.
fn parse_relationships(xml: &str) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    if xml.trim().is_empty() {
        return Ok(map);
    }
    let mut reader = Reader::from_str(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e))
                if e.local_name().as_ref() == b"Relationship" =>
            {
                if let (Some(id), Some(target)) = (attr_value(&e, b"Id"), attr_value(&e, b"Target")) {
                    map.insert(id, target);
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(ERR_CORRUPT.into()),
            _ => {}
        }
    }
    Ok(map)
}

/// 시트 XML의 셀 값을 행 단위(셀 구분 탭, 행 끝 개행) 평문으로 변환한다.
fn sheet_xml_to_text(xml: &str, shared: &[String]) -> Result<String, String> {
    let mut reader = Reader::from_str(xml);
    let mut out = String::new();
    let mut row: Vec<String> = Vec::new();
    let mut cell_type = String::new();
    let mut cell_value = String::new();
    let mut in_cell = false;
    let mut in_value = false;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"c" => {
                    in_cell = true;
                    cell_type = attr_value(&e, b"t").unwrap_or_default();
                    cell_value.clear();
                }
                b"v" | b"t" if in_cell => in_value = true,
                _ => {}
            },
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"v" | b"t" => in_value = false,
                b"c" => {
                    in_cell = false;
                    let raw = cell_value.trim();
                    let value = if cell_type == "s" {
                        raw.parse::<usize>()
                            .ok()
                            .and_then(|i| shared.get(i).cloned())
                            .unwrap_or_default()
                    } else if cell_type == "b" {
                        if raw == "1" { "TRUE".into() } else { "FALSE".into() }
                    } else {
                        raw.to_string()
                    };
                    if !value.trim().is_empty() {
                        row.push(value);
                    }
                }
                b"row" => {
                    if !row.is_empty() {
                        out.push_str(&row.join("\t"));
                        out.push('\n');
                        row.clear();
                    }
                }
                _ => {}
            },
            Ok(Event::Text(t)) if in_value => {
                cell_value.push_str(&t.unescape().map_err(|_| ERR_CORRUPT.to_string())?);
            }
            Ok(Event::Eof) => break,
            Err(_) => return Err(ERR_CORRUPT.into()),
            _ => {}
        }
    }
    if !row.is_empty() {
        out.push_str(&row.join("\t"));
        out.push('\n');
    }
    Ok(out)
}

// -------------------------------------------------------------------
// PDF (텍스트 레이어)
// -------------------------------------------------------------------

/// PDF 텍스트 추출 진입점. (R1: Flate 해제 상한 선검사 + lopdf panic 격리)
/// - `limits.entry`/`limits.total`을 Flate 스트림당/문서 합계 해제 상한으로 재사용한다 (기본 20MB / 50MB)
fn extract_pdf(bytes: &[u8], limits: ZipLimits) -> Result<ExtractedDoc, String> {
    guard_pdf_panic(|| {
        // lopdf는 로드 시점(ObjStm)부터 상한 없이 해제하므로 원시 바이트에서 먼저 Flate 폭탄을 차단한다
        check_pdf_flate_limits(bytes, limits)?;
        extract_pdf_unguarded(bytes)
    })
}

/// lopdf 로드·추출 중 panic이 나도 앱이 종료되지 않도록 E25(손상)로 바꾼다.
/// release 프로필 `panic = "unwind"` 전제 (abort면 catch_unwind가 동작하지 않음)
fn guard_pdf_panic<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|_| Err(ERR_CORRUPT.into()))
}

/// 원시 PDF 바이트에서 `/FlateDecode` 스트림을 찾아 실제 해제 바이트 수를 상한 내에서 센다.
/// 스트림당 `limits.entry` 또는 누적 `limits.total`을 넘으면 E25(손상·폭탄)로 차단한다.
/// 해제 불가(암호화·다중 필터·손상) 스트림은 폭탄 판정에서 제외하고 lopdf에 맡긴다.
fn check_pdf_flate_limits(bytes: &[u8], limits: ZipLimits) -> Result<(), String> {
    const KW: &[u8] = b"stream";
    const END_KW: &[u8] = b"endstream";
    let mut total = 0u64;
    let mut pos = 0usize;
    while let Some(off) = find_bytes(&bytes[pos..], KW) {
        let kw = pos + off;
        pos = kw + KW.len();
        // "endstream"의 꼬리는 건너뛴다
        if kw >= 3 && &bytes[kw - 3..kw] == b"end" {
            continue;
        }
        // 키워드 직후 EOL(CRLF / LF / CR)이 있어야 스트림 본문 시작
        let mut start = kw + KW.len();
        match bytes.get(start) {
            Some(b'\r') => {
                start += 1;
                if bytes.get(start) == Some(&b'\n') {
                    start += 1;
                }
            }
            Some(b'\n') => start += 1,
            _ => continue,
        }
        let end = find_bytes(&bytes[start..], END_KW).map(|e| start + e).unwrap_or(bytes.len());
        pos = end;
        // 스트림 사전: 직전 "obj" 이후(최대 4KB)에서 /FlateDecode 확인
        let dict_from = kw.saturating_sub(4096);
        let window = &bytes[dict_from..kw];
        let dict = find_last_bytes(window, b"obj").map(|i| &window[i..]).unwrap_or(window);
        if find_bytes(dict, b"/FlateDecode").is_none() {
            continue;
        }
        // 이미지 XObject는 텍스트 추출(lopdf load_mem·extract_text) 경로에서 해제되지 않으므로 상한 계산에서 제외한다
        // (OCR 스캔 PDF·스크린샷 많은 PDF의 대용량 Flate 이미지가 E25로 오탐되는 것 방지)
        if is_image_stream_dict(dict) {
            continue;
        }
        let cap = limits.entry.min(limits.total.saturating_sub(total));
        let n = zlib_inflated_len_capped(&bytes[start..end], cap)?;
        total += n;
    }
    Ok(())
}

/// zlib 스트림을 `cap` 바이트까지만 실제로 해제해 길이를 센다. (`cap` 초과 시 E25)
/// 외부 크레이트를 추가하지 않도록 기존 `zip` 크레이트의 deflate 해제기를 재사용한다:
/// zlib 헤더(2바이트)를 떼어 낸 raw deflate 본문 앞에 ZIP 로컬 파일 헤더를 붙여 스트리밍으로 읽는다.
fn zlib_inflated_len_capped(data: &[u8], cap: u64) -> Result<u64, String> {
    // zlib 헤더: CM=8(deflate), (CMF*256+FLG) % 31 == 0, 프리셋 사전(FDICT) 미사용만 대상
    let (Some(&cmf), Some(&flg)) = (data.first(), data.get(1)) else {
        return Ok(0);
    };
    if cmf & 0x0F != 8 || (u16::from(cmf) * 256 + u16::from(flg)) % 31 != 0 || flg & 0x20 != 0 {
        return Ok(0);
    }
    let raw = &data[2..];
    let Ok(raw_len) = u32::try_from(raw.len()) else {
        return Err(ERR_CORRUPT.into());
    };
    let mut header = Vec::with_capacity(30);
    header.extend_from_slice(&0x0403_4b50u32.to_le_bytes()); // 로컬 파일 헤더 시그니처
    header.extend_from_slice(&20u16.to_le_bytes()); // 필요 버전
    header.extend_from_slice(&0u16.to_le_bytes()); // 플래그 (암호화·데이터 디스크립터 없음)
    header.extend_from_slice(&8u16.to_le_bytes()); // 압축 방식: Deflated
    header.extend_from_slice(&0u16.to_le_bytes()); // 수정 시각
    header.extend_from_slice(&0x0021u16.to_le_bytes()); // 수정 날짜 (1980-01-01)
    header.extend_from_slice(&0u32.to_le_bytes()); // CRC32 (불일치 오류는 길이 판정에 쓰지 않음)
    header.extend_from_slice(&raw_len.to_le_bytes()); // 압축 크기
    header.extend_from_slice(&0u32.to_le_bytes()); // 원본 크기 (헤더 값은 신뢰하지 않음)
    header.extend_from_slice(&0u16.to_le_bytes()); // 파일명 길이
    header.extend_from_slice(&0u16.to_le_bytes()); // 확장 필드 길이
    let mut reader = Cursor::new(header).chain(raw);
    let Ok(Some(entry)) = zip::read::read_zipfile_from_stream(&mut reader) else {
        return Ok(0);
    };
    let mut limited = entry.take(cap + 1);
    let mut buf = [0u8; 64 * 1024];
    let mut count = 0u64;
    loop {
        match limited.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => count += n as u64,
            // 손상 deflate·CRC 불일치는 폭탄 판정 대상이 아니므로 지금까지 센 길이로 끝낸다
            Err(_) => break,
        }
    }
    if count > cap {
        return Err(ERR_CORRUPT.into());
    }
    Ok(count)
}

/// 스트림 사전이 `/Subtype /Image`(공백·줄바꿈 허용)인지 판정한다.
fn is_image_stream_dict(dict: &[u8]) -> bool {
    let Some(i) = find_bytes(dict, b"/Subtype") else {
        return false;
    };
    let rest = &dict[i + b"/Subtype".len()..];
    let skip = rest.iter().take_while(|b| b.is_ascii_whitespace()).count();
    let rest = &rest[skip..];
    // 이름 경계: "/Image" 뒤가 이름 문자(영숫자 등)면 다른 이름이다
    rest.starts_with(b"/Image") && !rest.get(b"/Image".len()).is_some_and(|b| b.is_ascii_alphanumeric())
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn find_last_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

/// PDF 페이지별 텍스트 레이어를 추출한다. (스캔 PDF는 0자 → 상위에서 E25)
fn extract_pdf_unguarded(bytes: &[u8]) -> Result<ExtractedDoc, String> {
    let has_encrypt_marker = bytes.windows(8).any(|w| w == b"/Encrypt");
    let doc = match lopdf::Document::load_mem(bytes) {
        Ok(d) => d,
        Err(e) => {
            let msg = e.to_string().to_ascii_lowercase();
            if has_encrypt_marker || msg.contains("decrypt") || msg.contains("encrypt") || msg.contains("password") {
                return Err(ERR_ENCRYPTED.into());
            }
            return Err(ERR_CORRUPT.into());
        }
    };
    if doc.is_encrypted() {
        return Err(ERR_ENCRYPTED.into());
    }
    let pages = doc.get_pages();
    let page_count = pages.len() as u32;
    let mut sections = Vec::new();
    let mut collected = 0usize;
    for page_num in pages.keys() {
        let text = doc.extract_text(&[*page_num]).unwrap_or_default();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            continue;
        }
        collected += trimmed.chars().count();
        sections.push(CachedDocSection {
            location: format!("p.{page_num}"),
            text: trimmed.to_string(),
        });
        // RAG 상한을 넘으면 남은 페이지는 읽지 않는다 (대용량 PDF 처리 시간 절약)
        if collected >= MAX_RAG_DOC_CHARS {
            break;
        }
    }
    Ok(ExtractedDoc {
        doc_type: "pdf".into(),
        sections,
        page_or_sheet_count: Some(page_count),
    })
}

// -------------------------------------------------------------------
// knowledge_cache.json
// -------------------------------------------------------------------

/// 캐시 키: 정규 경로(verbatim 접두 제거) 소문자
#[cfg(test)]
pub(crate) fn cache_key(canonical: &Path) -> String {
    crate::ai::strip_verbatim_prefix(canonical)
        .to_string_lossy()
        .to_lowercase()
}

/// 캐시를 읽는다. 파일이 없으면 빈 캐시, 파싱 실패·버전 불일치면 빈 캐시로 초기화 후 덮어쓴다.
#[cfg(test)]
pub(crate) fn load_cache_from(path: &Path) -> KnowledgeCacheFile {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(_) => return KnowledgeCacheFile::default(),
    };
    match serde_json::from_slice::<KnowledgeCacheFile>(&bytes) {
        Ok(cache) if cache.version == 1 => cache,
        _ => {
            let mut empty = KnowledgeCacheFile::default();
            let _ = save_cache_with_limit(path, &mut empty, MAX_CACHE_BYTES);
            empty
        }
    }
}

/// 캐시를 원자적으로 저장한다. 직렬화 크기가 `limit`을 넘으면 `cached_at` 오래된 순으로 축출한다.
#[cfg(test)]
pub(crate) fn save_cache_with_limit(
    path: &Path,
    cache: &mut KnowledgeCacheFile,
    limit: usize,
) -> Result<(), String> {
    cache.version = 1;
    let mut json =
        serde_json::to_vec(cache).map_err(|e| format!("지식 캐시 직렬화 실패: {e}"))?;
    while json.len() > limit && !cache.entries.is_empty() {
        let oldest = cache
            .entries
            .iter()
            .min_by_key(|(_, e)| e.cached_at)
            .map(|(k, _)| k.clone());
        if let Some(key) = oldest {
            cache.entries.remove(&key);
        }
        json = serde_json::to_vec(cache).map_err(|e| format!("지식 캐시 직렬화 실패: {e}"))?;
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("지식 캐시 파일 쓰기 실패: {e}"))?;
        }
    }
    let mut tmp_name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| KNOWLEDGE_CACHE_FILE.into());
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    {
        let mut file =
            fs::File::create(&tmp).map_err(|e| format!("지식 캐시 파일 쓰기 실패: {e}"))?;
        file.write_all(&json)
            .map_err(|e| format!("지식 캐시 파일 쓰기 실패: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("지식 캐시 파일 쓰기 실패: {e}"))?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("지식 캐시 파일 쓰기 실패: {e}")
    })
}

pub(crate) fn file_mtime_secs(meta: &fs::Metadata) -> u64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 캐시 조회 결과
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CacheLookup {
    /// mtime/size 일치 캐시 히트
    Hit(CachedDocEntry),
    /// 새로 추출(또는 E25로 텍스트 없음 기록)해 캐시에 반영함
    Extracted(CachedDocEntry),
    /// E23(용량·형식) 또는 읽기 실패로 캐시하지 않음
    Skipped,
}

/// 오피스 파일 1건을 캐시에서 찾거나(mtime·size 일치) 새로 추출해 캐시에 넣는다.
#[cfg(test)]
pub(crate) fn get_or_extract(cache: &mut KnowledgeCacheFile, path: &Path) -> CacheLookup {
    let Ok(canonical) = fs::canonicalize(path) else {
        return CacheLookup::Skipped;
    };
    let Ok(meta) = fs::metadata(&canonical) else {
        return CacheLookup::Skipped;
    };
    let key = cache_key(&canonical);
    let mtime = file_mtime_secs(&meta);
    let size = meta.len();
    if let Some(entry) = cache.entries.get(&key) {
        if entry.mtime_secs == mtime && entry.size_bytes == size {
            return CacheLookup::Hit(entry.clone());
        }
    }
    let canonical_str = crate::ai::strip_verbatim_prefix(&canonical)
        .to_string_lossy()
        .to_string();
    let entry = match extract_from_path(&canonical, MAX_RAG_DOC_CHARS) {
        Ok(doc) => CachedDocEntry {
            canonical_path: canonical_str,
            mtime_secs: mtime,
            size_bytes: size,
            doc_type: doc.doc_type,
            sections: doc.sections,
            skipped_no_text: false,
            cached_at: now_secs(),
        },
        Err(e) if e.starts_with("E25") => CachedDocEntry {
            canonical_path: canonical_str,
            mtime_secs: mtime,
            size_bytes: size,
            doc_type: lower_ext(&canonical),
            sections: Vec::new(),
            skipped_no_text: true,
            cached_at: now_secs(),
        },
        Err(_) => {
            cache.entries.remove(&key);
            return CacheLookup::Skipped;
        }
    };
    cache.entries.insert(key, entry.clone());
    CacheLookup::Extracted(entry)
}

/// 지식 폴더 색인 후보 (텍스트 파일 · 오피스 파일 · 매크로 등 스킵 파일 수)
#[derive(Debug, Default)]
pub(crate) struct IndexCandidates {
    pub text_files: Vec<PathBuf>,
    pub office_files: Vec<PathBuf>,
    pub skipped_other: u32,
}

/// 지식 폴더를 재귀 탐색해 텍스트·오피스 파일을 수집한다. (심볼릭 링크·빌드 폴더 제외, 폴더당 300개)
pub(crate) fn collect_index_candidates(folder: &Path) -> IndexCandidates {
    let mut out = IndexCandidates::default();
    let mut stack: Vec<(PathBuf, usize)> = vec![(folder.to_path_buf(), 0)];
    let mut count = 0usize;
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        let mut children: Vec<_> = entries.flatten().collect();
        children.sort_by_key(|e| e.file_name());
        for entry in children {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            let path = entry.path();
            if ft.is_dir() {
                let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                if depth < crate::ai::MAX_FOLDER_DEPTH
                    && !crate::ai::SKIPPED_DIRS.contains(&name.as_str())
                {
                    stack.push((path, depth + 1));
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let ext = lower_ext(&path);
            if crate::ai::TEXT_EXTENSIONS.contains(&ext.as_str()) {
                out.text_files.push(path);
            } else if OFFICE_EXTENSIONS.contains(&ext.as_str()) {
                out.office_files.push(path);
            } else if MACRO_EXTENSIONS.contains(&ext.as_str()) {
                out.skipped_other += 1;
                continue;
            } else {
                continue;
            }
            count += 1;
            if count >= crate::ai::MAX_FILES_PER_FOLDER {
                return out;
            }
        }
    }
    out
}

/// 검색용 오피스 문서 텍스트 (경로 + 위치별 섹션)
#[cfg(test)]
pub(crate) type OfficeDocText = (PathBuf, Vec<CachedDocSection>);

/// 지식 폴더 전체를 증분 색인한다. (캐시 히트는 재파싱 없음, 사라진 파일 엔트리 제거)
/// 반환: (요약, 검색용 오피스 문서 목록, 캐시 변경 여부)
#[cfg(test)]
pub(crate) fn index_folders(
    folders: &[String],
    cache: &mut KnowledgeCacheFile,
) -> (KnowledgeIndexSummary, Vec<OfficeDocText>, bool) {
    let mut summary = KnowledgeIndexSummary::default();
    let mut docs: Vec<OfficeDocText> = Vec::new();
    let mut seen_keys: HashSet<String> = HashSet::new();
    let mut changed = false;
    for folder in folders.iter().take(crate::settings::MAX_KNOWLEDGE_FOLDERS) {
        let root = Path::new(folder.trim());
        if !root.is_dir() {
            continue;
        }
        let cand = collect_index_candidates(root);
        summary.total_files += cand.text_files.len() as u32;
        summary.skipped_other_files += cand.skipped_other;
        for path in cand.office_files {
            let lookup = get_or_extract(cache, &path);
            let entry = match lookup {
                CacheLookup::Hit(e) => e,
                CacheLookup::Extracted(e) => {
                    changed = true;
                    e
                }
                CacheLookup::Skipped => {
                    summary.skipped_other_files += 1;
                    continue;
                }
            };
            seen_keys.insert(cache_key(Path::new(&entry.canonical_path)));
            if entry.skipped_no_text {
                summary.skipped_no_text_files += 1;
            } else {
                summary.office_files += 1;
                summary.total_files += 1;
                docs.push((PathBuf::from(&entry.canonical_path), entry.sections));
            }
        }
    }
    let before = cache.entries.len();
    cache.entries.retain(|k, _| seen_keys.contains(k));
    if cache.entries.len() != before {
        changed = true;
    }
    let counts_differ = {
        let s = &cache.summary;
        (s.total_files, s.office_files, s.skipped_no_text_files, s.skipped_other_files)
            != (
                summary.total_files,
                summary.office_files,
                summary.skipped_no_text_files,
                summary.skipped_other_files,
            )
    };
    if changed || counts_differ || cache.summary.updated_at == 0 {
        summary.updated_at = now_secs();
        cache.summary = summary.clone();
        changed = true;
    } else {
        summary.updated_at = cache.summary.updated_at;
    }
    (summary, docs, changed)
}

/// 지식 폴더를 다시 색인한다. (Pro 전용 E10, 폴더 0개면 0 요약)
/// v0.7 F47: 질문·설정 경로를 막지 않도록 백그라운드 워커에 비블로킹 재색인 신호만 보내고 현재 요약을 즉시 반환한다.
#[tauri::command]
pub async fn reindex_knowledge_folders(app: AppHandle) -> Result<KnowledgeIndexSummary, String> {
    let result = (|| {
        if !app.state::<EntitlementState>().is_pro() {
            return Err("E10:PRO_REQUIRED".to_string());
        }
        crate::knowledge_index::request_reindex();
        Ok(crate::knowledge_index::summary_from_status(&crate::knowledge_index::current_status()))
    })();
    crate::error_i18n::localize_result(&app, result)
}

/// 현재 색인 요약을 읽는다. (v0.7: 백그라운드 역색인 상태 기준, 없으면 0 요약)
#[tauri::command]
pub fn get_knowledge_index_summary(app: AppHandle) -> Result<KnowledgeIndexSummary, String> {
    let _ = &app;
    Ok(crate::knowledge_index::summary_from_status(&crate::knowledge_index::current_status()))
}

/// v0.6 `knowledge_cache.json`(질문 시점 재스캔 캐시)은 v0.7 `knowledge_index.json`으로 대체되어 남은 파일을 정리한다.
pub(crate) fn remove_legacy_cache(app_data_dir: &Path) {
    let legacy = app_data_dir.join(KNOWLEDGE_CACHE_FILE);
    if legacy.is_file() {
        let _ = fs::remove_file(&legacy);
    }
    let mut tmp = legacy.into_os_string();
    tmp.push(".tmp");
    let _ = fs::remove_file(PathBuf::from(tmp));
}

// -------------------------------------------------------------------
// v0.7 F47: `--extract-office` 격리 서브프로세스 추출 (⚑V7-1 A안)
// -------------------------------------------------------------------

/// 격리 추출 CLI 플래그 (main.rs가 단일 인스턴스 획득 이전에 분기)
pub const EXTRACT_OFFICE_FLAG: &str = "--extract-office";
/// 격리 추출 프로세스 메모리 상한 (256MB)
pub(crate) const ISOLATED_MEMORY_LIMIT: usize = 256 * 1024 * 1024;
/// 격리 추출 프로세스 타임아웃 (15초)
#[cfg_attr(test, allow(dead_code))]
pub(crate) const ISOLATED_TIMEOUT: Duration = Duration::from_secs(15);
/// 격리 추출 표준 출력 최대 수집 바이트 (8MB)
const MAX_ISOLATED_STDOUT: usize = 8 * 1024 * 1024;
/// 격리 프로세스 타임아웃·비정상 종료(패닉/OOM) 시 오류 — 지식 색인에서는 `corrupt_isolated`로 기록 (E34)
pub(crate) const ERR_ISOLATED: &str = "E25:OFFICE_CORRUPT_OR_BOMB:ISOLATED";
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// 격리 추출 결과 JSON (자식 stdout → 부모)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct IsolatedExtractOutput {
    pub ok: bool,
    pub error: String,
    pub doc_type: String,
    pub sections: Vec<CachedDocSection>,
    pub page_or_sheet_count: Option<u32>,
}

/// `wobble.exe --extract-office <path>` 진입점: 추출 결과 JSON을 stdout에 쓰고 종료 코드를 반환한다.
/// (0 = 성공, 1 = 추출 오류 JSON, 3 = 파서 패닉 — 부모는 JSON을 우선 해석)
pub fn run_extract_office_cli(path: &Path) -> i32 {
    let result = std::panic::catch_unwind(|| extract_from_path(path, MAX_RAG_DOC_CHARS));
    let (out, code) = match result {
        Ok(Ok(doc)) => (
            IsolatedExtractOutput {
                ok: true,
                doc_type: doc.doc_type,
                sections: doc.sections,
                page_or_sheet_count: doc.page_or_sheet_count,
                ..Default::default()
            },
            0,
        ),
        Ok(Err(e)) => (
            IsolatedExtractOutput {
                error: e,
                ..Default::default()
            },
            1,
        ),
        Err(_) => (
            IsolatedExtractOutput {
                error: ERR_CORRUPT.to_string(),
                ..Default::default()
            },
            3,
        ),
    };
    let json = serde_json::to_string(&out).unwrap_or_else(|_| "{}".into());
    let mut stdout = std::io::stdout().lock();
    let _ = stdout.write_all(json.as_bytes());
    let _ = stdout.flush();
    code
}

/// 격리 자식 프로세스를 실행하고 stdout을 수집한다.
/// Windows: `CREATE_NO_WINDOW` + Job Object(`KILL_ON_JOB_CLOSE` + 프로세스 메모리 상한) — 타임아웃 시 Job 일괄 종료 후 회수.
pub(crate) fn run_isolated_command(
    mut cmd: Command,
    timeout: Duration,
    memory_limit: Option<usize>,
) -> Result<(Vec<u8>, bool), String> {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("{ERR_ISOLATED}: 격리 추출 프로세스를 시작할 수 없습니다: {e}"))?;
    #[cfg(windows)]
    let job = crate::mcp::ProcessJob::attach_with_memory_limit(&child, memory_limit);
    #[cfg(not(windows))]
    let _ = memory_limit;
    let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
    if let Some(mut out) = child.stdout.take() {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = out.by_ref().take(MAX_ISOLATED_STDOUT as u64).read_to_end(&mut buf);
            // 상한 초과분은 버려 자식이 파이프 쓰기에서 막히지 않게 한다
            let _ = std::io::copy(&mut out, &mut std::io::sink());
            let _ = tx.send(buf);
        });
    }
    if let Some(mut err) = child.stderr.take() {
        std::thread::spawn(move || {
            let _ = std::io::copy(&mut err, &mut std::io::sink());
        });
    }
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                #[cfg(windows)]
                if let Some(job) = &job {
                    job.terminate();
                }
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("{ERR_ISOLATED}: 격리 추출 프로세스가 시간 내에 끝나지 않았습니다."));
            }
        }
    };
    let out = rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    Ok((out, status.success()))
}

/// 격리 추출 stdout JSON을 해석한다. (JSON이 없고 비정상 종료면 패닉/OOM으로 보고 `ERR_ISOLATED`)
pub(crate) fn parse_isolated_output(stdout: &[u8], success: bool) -> Result<ExtractedDoc, String> {
    match serde_json::from_slice::<IsolatedExtractOutput>(stdout) {
        Ok(out) if out.ok => Ok(ExtractedDoc {
            doc_type: out.doc_type,
            sections: out.sections,
            page_or_sheet_count: out.page_or_sheet_count,
        }),
        Ok(out) if !out.error.is_empty() => Err(out.error),
        _ if success => Err(format!("{ERR_ISOLATED}: 격리 추출 결과를 해석할 수 없습니다.")),
        _ => Err(format!("{ERR_ISOLATED}: 격리 추출 프로세스가 비정상 종료되었습니다.")),
    }
}

/// 오피스 파일을 격리 서브프로세스에서 추출한다. (형식·용량 E23은 부모에서 먼저 검사)
/// 단위 테스트에서는 `current_exe()`가 테스트 러너이므로 인프로세스 추출로 대체한다.
pub(crate) fn extract_isolated(path: &Path, max_chars: usize) -> Result<ExtractedDoc, String> {
    check_office_file(path)?;
    #[cfg(test)]
    {
        extract_from_path(path, max_chars)
    }
    #[cfg(not(test))]
    {
        let exe = std::env::current_exe()
            .map_err(|e| format!("{ERR_ISOLATED}: 격리 추출 프로세스를 시작할 수 없습니다: {e}"))?;
        let mut cmd = Command::new(exe);
        cmd.arg(EXTRACT_OFFICE_FLAG).arg(path);
        let (stdout, success) = run_isolated_command(cmd, ISOLATED_TIMEOUT, Some(ISOLATED_MEMORY_LIMIT))?;
        let mut doc = parse_isolated_output(&stdout, success)?;
        clamp_sections(&mut doc.sections, max_chars);
        if doc.sections.iter().all(|s| s.text.trim().is_empty()) {
            return Err(ERR_EMPTY.into());
        }
        Ok(doc)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use zip::write::SimpleFileOptions;

    pub(crate) fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "wobble_test_office_{name}_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 인메모리 ZIP 픽스처 생성 (Deflate 압축)
    pub(crate) fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            for (name, data) in entries {
                w.start_file(*name, opts).unwrap();
                w.write_all(data).unwrap();
            }
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    pub(crate) fn docx_bytes(body: &str) -> Vec<u8> {
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>{body}</w:body></w:document>"#
        );
        make_zip(&[("word/document.xml", xml.as_bytes())])
    }

    pub(crate) fn xlsx_bytes(sheets: &[(&str, &str)]) -> Vec<u8> {
        let shared = r#"<?xml version="1.0"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><si><t>예산</t></si><si><r><t>2분기</t></r><r><t> 합계</t></r></si></sst>"#;
        let mut wb = String::from(
            r#"<?xml version="1.0"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>"#,
        );
        let mut rels = String::from(
            r#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
        );
        for (i, (name, _)) in sheets.iter().enumerate() {
            wb.push_str(&format!(r#"<sheet name="{name}" sheetId="{}" r:id="rId{}"/>"#, i + 1, i + 1));
            rels.push_str(&format!(
                r#"<Relationship Id="rId{}" Type="worksheet" Target="worksheets/sheet{}.xml"/>"#,
                i + 1,
                i + 1
            ));
        }
        wb.push_str("</sheets></workbook>");
        rels.push_str("</Relationships>");
        let sheet_xml: Vec<(String, String)> = sheets
            .iter()
            .enumerate()
            .map(|(i, (_, rows))| {
                (
                    format!("xl/worksheets/sheet{}.xml", i + 1),
                    format!(
                        r#"<?xml version="1.0"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>{rows}</sheetData></worksheet>"#
                    ),
                )
            })
            .collect();
        let mut entries: Vec<(&str, &[u8])> = vec![
            ("xl/sharedStrings.xml", shared.as_bytes()),
            ("xl/workbook.xml", wb.as_bytes()),
            ("xl/_rels/workbook.xml.rels", rels.as_bytes()),
        ];
        for (n, x) in &sheet_xml {
            entries.push((n.as_str(), x.as_bytes()));
        }
        make_zip(&entries)
    }

    /// lopdf로 페이지별 텍스트(빈 문자열이면 텍스트 없는 스캔형 페이지) PDF를 만든다.
    pub(crate) fn pdf_bytes(pages_text: &[&str]) -> Vec<u8> {
        use lopdf::content::{Content, Operation};
        use lopdf::{Document, Object, Stream, dictionary};
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font",
            "Subtype" => "Type1",
            "BaseFont" => "Helvetica",
        });
        let resources_id = doc.add_object(dictionary! {
            "Font" => dictionary! { "F1" => font_id },
        });
        let mut kids: Vec<Object> = Vec::new();
        for text in pages_text {
            let ops = if text.is_empty() {
                Vec::new()
            } else {
                vec![
                    Operation::new("BT", vec![]),
                    Operation::new("Tf", vec!["F1".into(), 24.into()]),
                    Operation::new("Td", vec![100.into(), 600.into()]),
                    Operation::new("Tj", vec![Object::string_literal(*text)]),
                    Operation::new("ET", vec![]),
                ]
            };
            let content = Content { operations: ops };
            let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
            let page_id = doc.add_object(dictionary! {
                "Type" => "Page",
                "Parent" => pages_id,
                "Contents" => content_id,
            });
            kids.push(page_id.into());
        }
        let count = kids.len() as i64;
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages",
                "Kids" => kids,
                "Count" => count,
                "Resources" => resources_id,
                "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            }),
        );
        let catalog_id = doc.add_object(dictionary! {
            "Type" => "Catalog",
            "Pages" => pages_id,
        });
        doc.trailer.set("Root", catalog_id);
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    #[test]
    fn docx_xlsx_pdf_extract_text_and_locations_v36() {
        let docx = docx_bytes(
            "<w:p><w:r><w:t>회의 요약</w:t></w:r></w:p><w:tbl><w:tr><w:tc><w:p><w:r><w:t>A&amp;B</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>C</w:t></w:r></w:p></w:tc></w:tr></w:tbl>",
        );
        let d = extract_from_bytes("docx", &docx, MAX_ATTACHMENT_CHARS, ZipLimits::default()).unwrap();
        assert_eq!(d.doc_type, "docx");
        assert_eq!(d.page_or_sheet_count, None);
        assert!(d.sections[0].text.contains("회의 요약"));
        assert!(d.sections[0].text.contains("A&B"));
        assert_eq!(d.sections[0].location, "");

        let xlsx = xlsx_bytes(&[
            ("Sheet1", r#"<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1"><v>1200</v></c></row><row r="2"><c r="A2" t="s"><v>1</v></c><c r="B2" t="inlineStr"><is><t>인라인</t></is></c></row>"#),
            ("요약", r#"<row r="1"><c r="A1" t="b"><v>1</v></c></row>"#),
        ]);
        let x = extract_from_bytes("xlsx", &xlsx, MAX_ATTACHMENT_CHARS, ZipLimits::default()).unwrap();
        assert_eq!(x.page_or_sheet_count, Some(2));
        assert_eq!(x.sections[0].location, "Sheet1");
        assert!(x.sections[0].text.contains("예산\t1200"));
        assert!(x.sections[0].text.contains("2분기 합계\t인라인"));
        assert_eq!(x.sections[1].location, "요약");
        assert!(x.sections[1].text.contains("TRUE"));

        let pdf = pdf_bytes(&["Hello Wobble page one", "", "Budget page three"]);
        let p = extract_from_bytes("pdf", &pdf, MAX_ATTACHMENT_CHARS, ZipLimits::default()).unwrap();
        assert_eq!(p.page_or_sheet_count, Some(3));
        assert_eq!(p.sections.len(), 2);
        assert_eq!(p.sections[0].location, "p.1");
        assert!(p.sections[0].text.contains("Hello Wobble"));
        assert_eq!(p.sections[1].location, "p.3");
        assert!(p.joined_text().contains("[p.3]"));

        // 직접 첨부 12,000자 클램프
        let long = format!("<w:p><w:r><w:t>{}</w:t></w:r></w:p>", "가".repeat(20_000));
        let d = extract_from_bytes("docx", &docx_bytes(&long), MAX_ATTACHMENT_CHARS, ZipLimits::default()).unwrap();
        assert_eq!(d.sections[0].text.chars().count(), MAX_ATTACHMENT_CHARS);
    }

    #[test]
    fn e25_for_empty_scanned_encrypted_and_corrupt_v36() {
        // 빈 docx / 빈 시트 xlsx / 스캔(텍스트 레이어 없음) PDF → E25 EMPTY
        let empty_docx = docx_bytes("<w:p><w:r><w:t>   </w:t></w:r></w:p>");
        assert_eq!(extract_from_bytes("docx", &empty_docx, 100, ZipLimits::default()).unwrap_err(), ERR_EMPTY);
        let empty_xlsx = xlsx_bytes(&[("Sheet1", "")]);
        assert_eq!(extract_from_bytes("xlsx", &empty_xlsx, 100, ZipLimits::default()).unwrap_err(), ERR_EMPTY);
        let scanned = pdf_bytes(&["", ""]);
        assert_eq!(extract_from_bytes("pdf", &scanned, 100, ZipLimits::default()).unwrap_err(), ERR_EMPTY);
        // 암호 보호 OOXML(OLE2 매직) → E25 ENCRYPTED
        let ole = [0xD0u8, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0];
        assert_eq!(extract_from_bytes("docx", &ole, 100, ZipLimits::default()).unwrap_err(), ERR_ENCRYPTED);
        assert_eq!(extract_from_bytes("xlsx", &ole, 100, ZipLimits::default()).unwrap_err(), ERR_ENCRYPTED);
        // 암호화 표식(/Encrypt)이 있는 PDF → E25 (암호화 또는 손상으로 분류)
        let mut enc = pdf_bytes(&["secret"]);
        let tail = b"trailer\n<< /Encrypt << /Filter /Standard /V 1 /R 2 /O (x) /U (y) /P -4 >> >>\n";
        enc.extend_from_slice(tail);
        let err = extract_from_bytes("pdf", &enc, 100, ZipLimits::default());
        if let Err(e) = err {
            assert!(e.starts_with("E25:"), "{e}");
        }
        // 손상 ZIP/PDF → E25 CORRUPT
        assert_eq!(extract_from_bytes("docx", b"PK\x03\x04broken", 100, ZipLimits::default()).unwrap_err(), ERR_CORRUPT);
        assert_eq!(extract_from_bytes("pdf", b"%PDF-1.4 garbage", 100, ZipLimits::default()).unwrap_err(), ERR_CORRUPT);
        // document.xml 없는 docx → 손상
        let no_doc = make_zip(&[("other.xml", b"<a/>")]);
        assert_eq!(extract_from_bytes("docx", &no_doc, 100, ZipLimits::default()).unwrap_err(), ERR_CORRUPT);
    }

    /// 텍스트 PDF에 페이지와 무관한 FlateDecode 스트림(0x00 반복)을 덧붙인다.
    fn pdf_with_flate_payloads(text: &str, payload_sizes: &[usize]) -> Vec<u8> {
        use lopdf::{Document, Stream, dictionary};
        let mut doc = Document::load_mem(&pdf_bytes(&[text])).unwrap();
        for &size in payload_sizes {
            let mut s = Stream::new(dictionary! {}, vec![0u8; size]);
            s.compress().unwrap();
            doc.add_object(s);
        }
        let mut out = Vec::new();
        doc.save_to(&mut out).unwrap();
        out
    }

    #[test]
    fn zlib_inflated_len_is_measured_and_capped_r1() {
        let mut s = lopdf::Stream::new(lopdf::dictionary! {}, vec![b'a'; 5000]);
        s.compress().unwrap();
        assert_eq!(zlib_inflated_len_capped(&s.content, 10_000).unwrap(), 5000);
        assert_eq!(zlib_inflated_len_capped(&s.content, 5000).unwrap(), 5000);
        assert_eq!(zlib_inflated_len_capped(&s.content, 4999).unwrap_err(), ERR_CORRUPT);
        // zlib 헤더가 아니거나 비어 있으면 폭탄 판정 대상 아님
        assert_eq!(zlib_inflated_len_capped(b"hello world", 10).unwrap(), 0);
        assert_eq!(zlib_inflated_len_capped(b"", 10).unwrap(), 0);
        // 헤더만 맞고 본문이 손상된 스트림도 panic 없이 판정
        assert!(zlib_inflated_len_capped(&[0x78, 0x9C, 0xFF, 0xFF, 0x00], 10).is_ok());
    }

    #[test]
    fn pdf_flate_bomb_per_stream_and_total_are_blocked_r1() {
        // 상한 이하 → 정상 추출
        let ok = pdf_with_flate_payloads("Flate ok page", &[800, 800]);
        let limits = ZipLimits { entry: 1024, total: 3 * 1024 };
        let d = extract_from_bytes("pdf", &ok, 100, limits).unwrap();
        assert!(d.sections[0].text.contains("Flate ok"));
        // 스트림당 상한 초과 → E25
        let big = pdf_with_flate_payloads("bomb", &[2048]);
        assert_eq!(extract_from_bytes("pdf", &big, 100, limits).unwrap_err(), ERR_CORRUPT);
        // 개별은 상한 이하지만 문서 합계 초과 → E25
        let many = pdf_with_flate_payloads("bomb", &[900, 900, 900, 900]);
        assert_eq!(extract_from_bytes("pdf", &many, 100, limits).unwrap_err(), ERR_CORRUPT);
        // 이미지 XObject(/Subtype /Image)는 텍스트 추출에서 해제되지 않으므로 상한 초과여도 정상 추출 (오탐 방지)
        let mut img_doc = lopdf::Document::load_mem(&pdf_bytes(&["Image page"])).unwrap();
        let mut img = lopdf::Stream::new(
            lopdf::dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 64, "Height" => 32, "BitsPerComponent" => 8, "ColorSpace" => "DeviceGray" },
            vec![0u8; 2048],
        );
        img.compress().unwrap();
        img_doc.add_object(img);
        let mut img_pdf = Vec::new();
        img_doc.save_to(&mut img_pdf).unwrap();
        let d = extract_from_bytes("pdf", &img_pdf, 100, limits).unwrap();
        assert!(d.sections[0].text.contains("Image page"));
        assert!(is_image_stream_dict(b"<< /Subtype\n/Image /Filter /FlateDecode >>"));
        assert!(is_image_stream_dict(b"<</Subtype/Image>>"));
        assert!(!is_image_stream_dict(b"<< /Subtype /ImageX >>"));
        assert!(!is_image_stream_dict(b"<< /Subtype /Form /Filter /FlateDecode >>"));
        // 기본 상한(스트림당 20MB): 21MB 0x00 스트림(압축 시 수십 KB) → E25
        let default_bomb = pdf_with_flate_payloads("bomb", &[(MAX_XML_ENTRY_BYTES + 1024 * 1024) as usize]);
        assert!((default_bomb.len() as u64) < MAX_OFFICE_FILE_BYTES);
        assert_eq!(
            extract_from_bytes("pdf", &default_bomb, 100, ZipLimits::default()).unwrap_err(),
            ERR_CORRUPT
        );
    }

    #[test]
    fn pdf_panic_is_recovered_as_e25_and_corrupt_pdfs_do_not_crash_r1() {
        // catch_unwind: 내부 panic → E25 손상으로 복구 (앱 종료 없음)
        let r: Result<(), String> = guard_pdf_panic(|| panic!("lopdf 내부 panic 모사"));
        assert_eq!(r.unwrap_err(), ERR_CORRUPT);
        // 정상 결과·일반 오류는 그대로 통과
        assert_eq!(guard_pdf_panic(|| Ok::<u8, String>(7)).unwrap(), 7);
        assert_eq!(guard_pdf_panic(|| Err::<u8, String>(ERR_EMPTY.into())).unwrap_err(), ERR_EMPTY);

        // 손상 PDF 변형: 잘린 파일 / 깨진 xref·trailer / 헤더만 / 무작위 바이트 → 모두 E25, panic 없음
        let valid = pdf_bytes(&["Corruption test page"]);
        let mut cases: Vec<Vec<u8>> = vec![
            valid[..valid.len() / 2].to_vec(),
            valid[..valid.len() - 40].to_vec(),
            b"%PDF-1.7\n".to_vec(),
            b"%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\nxref\n0 9999999\ntrailer << /Root 1 0 R /Size -5 >>\nstartxref\n999999999\n%%EOF".to_vec(),
            b"%PDF-1.4\n1 0 obj << /Length 999999 /Filter /FlateDecode >>\nstream\n\x78\x9c\xff\xff\nendstream endobj\n%%EOF".to_vec(),
        ];
        let mut seed = 0x9E37_79B9u32;
        let mut noise = b"%PDF-1.5\n".to_vec();
        for _ in 0..4096 {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            noise.push(seed as u8);
        }
        cases.push(noise);
        for (i, bytes) in cases.iter().enumerate() {
            match extract_from_bytes("pdf", bytes, 100, ZipLimits::default()) {
                Ok(d) => panic!("case {i}: 손상 PDF가 추출에 성공함 ({} 섹션)", d.sections.len()),
                Err(e) => assert!(e.starts_with("E25:"), "case {i}: {e}"),
            }
        }
    }

    #[test]
    fn zip_bomb_single_entry_and_total_are_blocked_v36() {
        // 단일 엔트리 상한 초과 (축소 상한 주입: 엔트리 1KB / 합계 3KB)
        let limits = ZipLimits { entry: 1024, total: 3 * 1024 };
        let big = format!("<w:p><w:r><w:t>{}</w:t></w:r></w:p>", "a".repeat(4096));
        assert_eq!(extract_from_bytes("docx", &docx_bytes(&big), 100, limits).unwrap_err(), ERR_CORRUPT);
        // 엔트리마다 상한 이내지만 합계가 넘는 경우
        let row = format!(r#"<row r="1"><c r="A1" t="inlineStr"><is><t>{}</t></is></c></row>"#, "b".repeat(700));
        let xlsx = xlsx_bytes(&[("S1", &row), ("S2", &row), ("S3", &row), ("S4", &row)]);
        assert_eq!(extract_from_bytes("xlsx", &xlsx, 100, limits).unwrap_err(), ERR_CORRUPT);
        // 기본 상한에서는 정상 처리
        assert!(extract_from_bytes("xlsx", &xlsx, 100, ZipLimits::default()).is_ok());
        assert_eq!(MAX_XML_ENTRY_BYTES, 20 * 1024 * 1024);
        assert_eq!(MAX_ZIP_TOTAL_BYTES, 50 * 1024 * 1024);

        // 실제 20MB 초과 고압축 엔트리(압축본은 수십 KB)도 스트리밍으로 차단
        let huge = vec![b'z'; (MAX_XML_ENTRY_BYTES + 16) as usize];
        let bomb = make_zip(&[("word/document.xml", &huge)]);
        assert!((bomb.len() as u64) < MAX_OFFICE_FILE_BYTES);
        assert_eq!(extract_from_bytes("docx", &bomb, 100, ZipLimits::default()).unwrap_err(), ERR_CORRUPT);
    }

    #[test]
    fn e23_for_macro_oversize_and_missing_files_v36() {
        let dir = temp_dir("e23");
        for ext in MACRO_EXTENSIONS {
            let f = dir.join(format!("m.{ext}"));
            fs::write(&f, b"PK").unwrap();
            assert_eq!(check_office_file(&f).unwrap_err(), "E23:UNSUPPORTED_FILE_TYPE");
        }
        let big = dir.join("big.pdf");
        let f = fs::File::create(&big).unwrap();
        f.set_len(MAX_OFFICE_FILE_BYTES + 1).unwrap();
        drop(f);
        assert_eq!(extract_from_path(&big, 100).unwrap_err(), "E23:FILE_TOO_LARGE");
        assert_eq!(check_office_file(&dir.join("none.docx")).unwrap_err(), "E23:FILE_NOT_FOUND");
        assert_eq!(check_office_file(&dir.join("a.pptx")).unwrap_err(), "E23:UNSUPPORTED_FILE_TYPE");
        let ok = dir.join("ok.docx");
        fs::write(&ok, docx_bytes("<w:p><w:r><w:t>ok</w:t></w:r></w:p>")).unwrap();
        assert_eq!(extract_from_path(&ok, 100).unwrap().sections[0].text, "ok");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn knowledge_cache_hit_invalidate_evict_and_recover_v36() {
        let dir = temp_dir("cache");
        let kb = dir.join("kb");
        fs::create_dir_all(&kb).unwrap();
        let doc = kb.join("plan.docx");
        fs::write(&doc, docx_bytes("<w:p><w:r><w:t>budget plan</w:t></w:r></w:p>")).unwrap();
        fs::write(kb.join("scan.pdf"), pdf_bytes(&[""])).unwrap();
        fs::write(kb.join("macro.xlsm"), b"PK").unwrap();
        fs::write(kb.join("note.md"), "hello").unwrap();
        let folders = vec![kb.to_string_lossy().to_string()];

        let mut cache = KnowledgeCacheFile::default();
        let (summary, docs, changed) = index_folders(&folders, &mut cache);
        assert!(changed);
        assert_eq!(summary.office_files, 1);
        assert_eq!(summary.total_files, 2); // note.md + plan.docx
        assert_eq!(summary.skipped_no_text_files, 1);
        assert_eq!(summary.skipped_other_files, 1);
        assert_eq!(docs.len(), 1);
        assert_eq!(cache.entries.len(), 2);

        // 두 번째 색인은 캐시 히트(변경 없음)
        let (_, _, changed2) = index_folders(&folders, &mut cache);
        assert!(!changed2);
        let key = cache_key(&fs::canonicalize(&doc).unwrap());
        assert!(matches!(get_or_extract(&mut cache, &doc), CacheLookup::Hit(_)));

        // 크기 변경 → 무효화 후 재추출
        fs::write(&doc, docx_bytes("<w:p><w:r><w:t>budget plan v2 updated</w:t></w:r></w:p>")).unwrap();
        match get_or_extract(&mut cache, &doc) {
            CacheLookup::Extracted(e) => assert!(e.sections[0].text.contains("v2")),
            other => panic!("재추출 기대: {other:?}"),
        }
        // 파일 삭제 → 엔트리 제거
        fs::remove_file(&doc).unwrap();
        let (s3, _, changed3) = index_folders(&folders, &mut cache);
        assert!(changed3);
        assert!(!cache.entries.contains_key(&key));
        assert_eq!(s3.office_files, 0);

        // 저장·로드 왕복 + 20MB(축소 상한) 초과 시 오래된 순 축출
        let path = dir.join(KNOWLEDGE_CACHE_FILE);
        let mut big = KnowledgeCacheFile::default();
        for i in 0..5u64 {
            big.entries.insert(
                format!("k{i}"),
                CachedDocEntry {
                    canonical_path: format!("c:/k{i}.pdf"),
                    sections: vec![CachedDocSection { location: "p.1".into(), text: "x".repeat(1000) }],
                    cached_at: 100 + i,
                    ..Default::default()
                },
            );
        }
        save_cache_with_limit(&path, &mut big, 3500).unwrap();
        assert!(fs::metadata(&path).unwrap().len() <= 3500);
        assert!(!big.entries.contains_key("k0"));
        assert!(big.entries.contains_key("k4"));
        assert!(!path.with_file_name("knowledge_cache.json.tmp").exists());
        let loaded = load_cache_from(&path);
        assert_eq!(loaded.entries, big.entries);

        // 손상 파일은 크래시 없이 빈 캐시로 초기화되고 덮어써진다
        fs::write(&path, b"{broken").unwrap();
        let recovered = load_cache_from(&path);
        assert_eq!(recovered, KnowledgeCacheFile::default());
        let reparsed: KnowledgeCacheFile = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(reparsed.version, 1);
        // 버전 불일치도 초기화
        fs::write(&path, br#"{"version":7,"entries":{}}"#).unwrap();
        assert_eq!(load_cache_from(&path).version, 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
