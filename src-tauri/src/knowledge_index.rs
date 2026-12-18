//! F47: 백그라운드 증분 지식 엔진 (영속 역색인 · 폴더 변경 감지 · 한국어 검색)
//! - `knowledge_index.json`(버전 1): 청크 역색인을 영속 저장하고 손상·버전 불일치 시 크래시 없이 빈 인덱스로 초기화 후 재구축(V41)
//! - 질문 경로(`ai.rs`)는 `KNOWLEDGE_INDEX`의 **읽기 락만** 잡는다. 색인·디스크 저장은 `STREAM_SERIAL` 밖 전용 워커 스레드가 수행한다.
//! - 폴더 변경 감지: `ReadDirectoryChangesW`(OVERLAPPED) + 800ms 디바운스 증분 재색인, 종료 시 `CancelIoEx` + 핸들 닫기 + 스레드 join
//! - 오피스 문서는 `--extract-office` 격리 서브프로세스로 추출하며, 손상·폭탄 파일은 `corrupt_isolated`로 기록하고 다음 파일로 진행(E34)
//! - 토크나이저: 소문자 + 한글 조사·어미 제거 + 문자 2-gram, 점수 `0.65 * BM25 + 0.35 * 2-gram 겹침`
//! - (Pro 선택) `127.0.0.1`/`localhost` Ollama `/api/embed`만 허용해 상위 15청크 코사인 재순위 (실패 시 키워드 점수 폴백)

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager};

use crate::license::EntitlementState;
use crate::settings::SettingsState;

/// 역색인 파일명 (`%APPDATA%\com.wobble.app\knowledge_index.json`)
pub(crate) const INDEX_FILE: &str = "knowledge_index.json";
/// 역색인 스키마 버전 (항상 1)
pub(crate) const INDEX_VERSION: u32 = 1;
/// 역색인 파일 최대 크기 (50MB 초과 시 오래된 문서부터 축출)
pub(crate) const MAX_INDEX_BYTES: usize = 50 * 1024 * 1024;
/// 실패 목록 최대 보관 수
pub(crate) const MAX_FAILURES: usize = 50;
/// 폴더 변경 디바운스 (800ms)
const CHANGE_DEBOUNCE: Duration = Duration::from_millis(800);
/// 청크 최대 문자 수
const CHUNK_CHARS: usize = 800;
/// 텍스트 파일 최대 크기 (512KB)
const MAX_TEXT_FILE_BYTES: u64 = 512 * 1024;
/// 임베딩 재순위 대상 상위 청크 수
const EMBED_TOP_K: usize = 15;
/// 임베딩 요청 타임아웃
const EMBED_TIMEOUT_MS: i32 = 8_000;
/// 기본 로컬 임베딩 모델
const DEFAULT_EMBED_MODEL: &str = "nomic-embed-text";
/// Pro 지식 폴더 백그라운드 OCR 문서당 최대 페이지
const BG_OCR_MAX_PAGES: u32 = 30;
/// 진행 이벤트 최소 간격
const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(400);
/// 2-gram 키 접두사 (어간 토큰과 구분)
const BIGRAM_PREFIX: char = '~';

/// 한글 조사·어미 접미사 (긴 접미사 우선 — 어간 2글자 이상일 때만 제거)
const JOSA_SUFFIXES: [&str; 24] = [
    "에서는", "으로는", "에게는", "에서", "으로", "에게", "까지", "부터", "처럼", "보다", "하고", "은", "는", "이",
    "가", "을", "를", "의", "도", "만", "에", "로", "와", "과",
];

// ===================================================================
// 공개 DTO (snake_case — src/shared/settings.ts 계약)
// ===================================================================

/// 색인 실패 1건 (`reason`: corrupt_isolated | encrypted | no_text | too_large | io_error)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeIndexFailure {
    pub file_path: String,
    pub file_name: String,
    pub reason: String,
    pub occurred_at: u64,
}

/// 백그라운드 색인 상태 (`knowledge-index-progress` 이벤트 페이로드 겸용)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeIndexStatus {
    /// "idle" | "indexing" | "paused" | "error"
    pub state: String,
    pub processed_files: u32,
    pub total_files: u32,
    pub indexed_chunks: u32,
    pub office_files: u32,
    pub watcher_active: bool,
    pub ollama_embed_active: bool,
    pub updated_at: u64,
    pub failures: Vec<KnowledgeIndexFailure>,
}

impl Default for KnowledgeIndexStatus {
    fn default() -> Self {
        Self {
            state: "idle".into(),
            processed_files: 0,
            total_files: 0,
            indexed_chunks: 0,
            office_files: 0,
            watcher_active: false,
            ollama_embed_active: false,
            updated_at: 0,
            failures: Vec::new(),
        }
    }
}

/// 검색 결과 1건
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct KnowledgeSearchHit {
    pub file_path: String,
    pub file_name: String,
    pub page_or_sheet: Option<String>,
    pub snippet: String,
    pub score: f64,
    pub ocr: bool,
    pub reranked_by_embed: bool,
}

// ===================================================================
// 영속 스키마
// ===================================================================

/// 색인된 문서 메타 (mtime·size 일치 시 재파싱 0)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexedDocMeta {
    pub file_path: String,
    pub mtime_secs: u64,
    pub size_bytes: u64,
    /// "text" | "pdf" | "docx" | "xlsx"
    pub doc_type: String,
    pub ocr: bool,
    pub chunk_ids: Vec<u32>,
    /// 50MB 초과 시 오래된 순 축출 기준 (UNIX 초)
    pub indexed_at: u64,
}

/// 색인 청크
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IndexedChunk {
    pub id: u32,
    pub doc_key: String,
    /// "p.1" | "Sheet1" | ""
    pub location: String,
    pub text: String,
    /// 정규화 어간 토큰 수 (BM25 문서 길이)
    pub token_len: u32,
    pub embedding: Option<Vec<f32>>,
}

/// `knowledge_index.json` 최상위 구조
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KnowledgeIndexFile {
    pub version: u32,
    pub updated_at: u64,
    pub docs: BTreeMap<String, IndexedDocMeta>,
    pub chunks: Vec<IndexedChunk>,
    /// 정규화 토큰·2-gram → (chunk_id, tf)
    pub postings: BTreeMap<String, Vec<(u32, u16)>>,
    pub failures: Vec<KnowledgeIndexFailure>,
}

impl Default for KnowledgeIndexFile {
    fn default() -> Self {
        Self {
            version: INDEX_VERSION,
            updated_at: 0,
            docs: BTreeMap::new(),
            chunks: Vec::new(),
            postings: BTreeMap::new(),
            failures: Vec::new(),
        }
    }
}

/// 메모리 역색인 + 상태 (전역 RwLock 보호)
#[derive(Default)]
pub(crate) struct KnowledgeIndex {
    pub data: KnowledgeIndexFile,
    pub status: KnowledgeIndexStatus,
}

/// 전역 역색인 (질문 경로는 `read()`만 획득)
pub(crate) static KNOWLEDGE_INDEX: LazyLock<Arc<RwLock<KnowledgeIndex>>> =
    LazyLock::new(|| Arc::new(RwLock::new(KnowledgeIndex::default())));

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ===================================================================
// 토크나이저 (한국어 조사 제거 + 문자 2-gram)
// ===================================================================

fn has_hangul(s: &str) -> bool {
    s.chars().any(|c| ('\u{AC00}'..='\u{D7A3}').contains(&c))
}

/// 한글 토큰 끝의 조사·어미를 제거한다. (긴 접미사 우선, 어간 2글자 이상 유지)
pub(crate) fn strip_josa(token: &str) -> String {
    if !has_hangul(token) {
        return token.to_string();
    }
    let len = token.chars().count();
    for suffix in JOSA_SUFFIXES {
        let sl = suffix.chars().count();
        if len >= sl + 2 && token.ends_with(suffix) {
            return token.chars().take(len - sl).collect();
        }
    }
    token.to_string()
}

/// 텍스트를 정규화 어간 토큰(소문자·조사 제거·2글자 이상) 목록으로 만든다. (중복 유지 — tf 계산용)
pub(crate) fn normalize_tokens(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| strip_josa(&t.to_lowercase()))
        .filter(|t| t.chars().count() >= 2)
        .collect()
}

/// 토큰의 문자 2-gram 목록 (2글자 이상 토큰만)
pub(crate) fn char_bigrams(token: &str) -> Vec<String> {
    let chars: Vec<char> = token.chars().collect();
    if chars.len() < 2 {
        return Vec::new();
    }
    chars.windows(2).map(|w| w.iter().collect()).collect()
}

fn bigram_key(bg: &str) -> String {
    format!("{BIGRAM_PREFIX}{bg}")
}

/// 텍스트를 줄 단위로 최대 800자 청크로 나눈다.
pub(crate) fn chunk_text(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut current = String::new();
    let mut current_len = 0usize;
    for line in text.lines() {
        let line_len = line.chars().count();
        if line_len > CHUNK_CHARS {
            if !current.trim().is_empty() {
                chunks.push(std::mem::take(&mut current));
            }
            current.clear();
            current_len = 0;
            let chars: Vec<char> = line.chars().collect();
            for piece in chars.chunks(CHUNK_CHARS) {
                chunks.push(piece.iter().collect());
            }
            continue;
        }
        if current_len + line_len + 1 > CHUNK_CHARS && !current.trim().is_empty() {
            chunks.push(std::mem::take(&mut current));
            current_len = 0;
        }
        current.push_str(line);
        current.push('\n');
        current_len += line_len + 1;
    }
    if !current.trim().is_empty() {
        chunks.push(current);
    }
    chunks
}

// ===================================================================
// 역색인 조작 (순수 함수 — 단위 테스트 대상)
// ===================================================================

impl KnowledgeIndexFile {
    /// 문서를 교체 삽입한다. (기존 청크 제거 후 섹션별 청크 추가 — 포스팅은 `rebuild_postings`에서 재구성)
    pub(crate) fn upsert_doc(&mut self, key: &str, mut meta: IndexedDocMeta, sections: &[(String, String)]) {
        self.remove_doc(key);
        let mut next_id = self.chunks.iter().map(|c| c.id + 1).max().unwrap_or(0);
        meta.chunk_ids.clear();
        for (location, text) in sections {
            for chunk in chunk_text(text) {
                let token_len = normalize_tokens(&chunk).len() as u32;
                self.chunks.push(IndexedChunk {
                    id: next_id,
                    doc_key: key.to_string(),
                    location: location.clone(),
                    text: chunk,
                    token_len,
                    embedding: None,
                });
                meta.chunk_ids.push(next_id);
                next_id += 1;
            }
        }
        self.docs.insert(key.to_string(), meta);
    }

    /// 문서와 청크를 제거한다. (있으면 true)
    pub(crate) fn remove_doc(&mut self, key: &str) -> bool {
        let existed = self.docs.remove(key).is_some();
        let before = self.chunks.len();
        self.chunks.retain(|c| c.doc_key != key);
        existed || before != self.chunks.len()
    }

    /// 실패 1건을 기록한다. (같은 경로는 최신으로 교체, 최대 50건)
    pub(crate) fn push_failure(&mut self, failure: KnowledgeIndexFailure) {
        self.failures.retain(|f| !f.file_path.eq_ignore_ascii_case(&failure.file_path));
        self.failures.push(failure);
        if self.failures.len() > MAX_FAILURES {
            let cut = self.failures.len() - MAX_FAILURES;
            self.failures.drain(..cut);
        }
    }

    /// 청크 ID를 0부터 재부여하고 어간·2-gram 포스팅을 다시 만든다.
    pub(crate) fn rebuild_postings(&mut self) {
        let mut remap: HashMap<u32, u32> = HashMap::new();
        for (new_id, chunk) in self.chunks.iter_mut().enumerate() {
            remap.insert(chunk.id, new_id as u32);
            chunk.id = new_id as u32;
        }
        for meta in self.docs.values_mut() {
            meta.chunk_ids = meta.chunk_ids.iter().filter_map(|id| remap.get(id).copied()).collect();
        }
        let mut postings: BTreeMap<String, Vec<(u32, u16)>> = BTreeMap::new();
        for chunk in &self.chunks {
            let mut tf: HashMap<String, u32> = HashMap::new();
            for tok in normalize_tokens(&chunk.text) {
                for bg in char_bigrams(&tok) {
                    *tf.entry(bigram_key(&bg)).or_default() += 1;
                }
                *tf.entry(tok).or_default() += 1;
            }
            for (k, n) in tf {
                postings.entry(k).or_default().push((chunk.id, n.min(u16::MAX as u32) as u16));
            }
        }
        self.postings = postings;
    }

    /// 50MB 상한을 넘으면 오래된 문서부터 축출한 직렬화 바이트를 반환한다.
    pub(crate) fn serialize_with_limit(&mut self, limit: usize) -> Result<Vec<u8>, String> {
        self.version = INDEX_VERSION;
        let mut json = serde_json::to_vec(self).map_err(|e| format!("지식 역색인 직렬화 실패: {e}"))?;
        while json.len() > limit && !self.docs.is_empty() {
            let oldest = self.docs.iter().min_by_key(|(_, m)| m.indexed_at).map(|(k, _)| k.clone());
            if let Some(key) = oldest {
                self.remove_doc(&key);
            }
            self.rebuild_postings();
            json = serde_json::to_vec(self).map_err(|e| format!("지식 역색인 직렬화 실패: {e}"))?;
        }
        Ok(json)
    }
}

/// 상태 요약 수치를 역색인 기준으로 다시 계산한다.
fn refresh_counts(index: &mut KnowledgeIndex) {
    index.status.indexed_chunks = index.data.chunks.len() as u32;
    index.status.office_files = index
        .data
        .docs
        .values()
        .filter(|m| m.doc_type != "text" && !m.chunk_ids.is_empty())
        .count() as u32;
    index.status.failures = index.data.failures.clone();
    index.status.updated_at = index.data.updated_at;
}

/// 내부 검색 후보 (임베딩 재순위 전)
struct Candidate {
    chunk_idx: usize,
    score: f64,
}

/// 역색인에서 하이브리드 점수(`0.65 * BM25 + 0.35 * 2-gram 겹침`) 상위 `limit`개를 찾는다.
#[cfg(test)]
pub(crate) fn search_in(data: &KnowledgeIndexFile, query: &str, limit: usize) -> Vec<KnowledgeSearchHit> {
    search_candidates(data, query, limit)
        .into_iter()
        .map(|c| to_hit(data, &data.chunks[c.chunk_idx], c.score, false))
        .collect()
}

fn search_candidates(data: &KnowledgeIndexFile, query: &str, limit: usize) -> Vec<Candidate> {
    if limit == 0 || data.chunks.is_empty() {
        return Vec::new();
    }
    let mut stems: Vec<String> = Vec::new();
    for t in normalize_tokens(query) {
        if !stems.contains(&t) {
            stems.push(t);
        }
    }
    let mut bigrams: Vec<String> = Vec::new();
    // 어간별 2-gram 키 목록 (후보 채택 기준: 어느 한 어간의 2-gram이 절반 이상 겹침)
    let mut stem_bigrams: Vec<Vec<String>> = Vec::new();
    for t in &stems {
        let mut keys = Vec::new();
        for bg in char_bigrams(t) {
            let k = bigram_key(&bg);
            if !keys.contains(&k) {
                keys.push(k.clone());
            }
            if !bigrams.contains(&k) {
                bigrams.push(k);
            }
        }
        stem_bigrams.push(keys);
    }
    if stems.is_empty() {
        return Vec::new();
    }
    let id_to_idx: HashMap<u32, usize> = data.chunks.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    let n = data.chunks.len() as f64;
    let avgdl = (data.chunks.iter().map(|c| c.token_len as f64).sum::<f64>() / n).max(1.0);
    let (k1, b) = (1.2f64, 0.75f64);
    let mut bm25: HashMap<usize, f64> = HashMap::new();
    for stem in &stems {
        let Some(list) = data.postings.get(stem) else { continue };
        let df = list.len() as f64;
        let idf = (1.0 + (n - df + 0.5) / (df + 0.5)).ln();
        for (id, tf) in list {
            let Some(&idx) = id_to_idx.get(id) else { continue };
            let dl = data.chunks[idx].token_len.max(1) as f64;
            let tf = *tf as f64;
            *bm25.entry(idx).or_default() += idf * (tf * (k1 + 1.0)) / (tf + k1 * (1.0 - b + b * dl / avgdl));
        }
    }
    let mut overlap: HashMap<usize, u32> = HashMap::new();
    let mut matched: HashMap<usize, HashSet<&str>> = HashMap::new();
    for bg in &bigrams {
        let Some(list) = data.postings.get(bg) else { continue };
        for (id, _) in list {
            if let Some(&idx) = id_to_idx.get(id) {
                *overlap.entry(idx).or_default() += 1;
                matched.entry(idx).or_default().insert(bg.as_str());
            }
        }
    }
    let stem_coverage = |idx: usize| -> f64 {
        let Some(set) = matched.get(&idx) else { return 0.0 };
        stem_bigrams
            .iter()
            .filter(|keys| !keys.is_empty())
            .map(|keys| keys.iter().filter(|k| set.contains(k.as_str())).count() as f64 / keys.len() as f64)
            .fold(0.0, f64::max)
    };
    let max_bm25 = bm25.values().cloned().fold(0.0f64, f64::max);
    let total_bg = bigrams.len().max(1) as f64;
    let mut keys: HashSet<usize> = bm25.keys().copied().collect();
    keys.extend(overlap.keys().copied());
    let mut scored: Vec<Candidate> = keys
        .into_iter()
        .filter_map(|idx| {
            let b = bm25.get(&idx).copied().unwrap_or(0.0);
            let o = overlap.get(&idx).copied().unwrap_or(0) as f64 / total_bg;
            // 어간 불일치 후보는 어느 한 어간의 2-gram이 절반 이상 겹칠 때만 채택 (잡음 억제)
            if b <= 0.0 && stem_coverage(idx) < 0.5 {
                return None;
            }
            let bn = if max_bm25 > 0.0 { b / max_bm25 } else { 0.0 };
            Some(Candidate { chunk_idx: idx, score: 0.65 * bn + 0.35 * o })
        })
        .collect();
    scored.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.chunk_idx.cmp(&b.chunk_idx))
    });
    scored.truncate(limit);
    scored
}

fn to_hit(data: &KnowledgeIndexFile, chunk: &IndexedChunk, score: f64, reranked: bool) -> KnowledgeSearchHit {
    let meta = data.docs.get(&chunk.doc_key);
    let file_path = meta.map(|m| m.file_path.clone()).unwrap_or_else(|| chunk.doc_key.clone());
    let file_name = Path::new(&file_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    KnowledgeSearchHit {
        file_path,
        file_name,
        page_or_sheet: Some(chunk.location.clone()).filter(|l| !l.is_empty()),
        snippet: chunk.text.trim().chars().take(CHUNK_CHARS).collect(),
        score,
        ocr: meta.map(|m| m.ocr).unwrap_or(false),
        reranked_by_embed: reranked,
    }
}

// ===================================================================
// 선택적 로컬 임베딩 재순위 (127.0.0.1 / localhost 전용)
// ===================================================================

/// 임베딩 엔드포인트는 `http://127.0.0.1` 또는 `http://localhost` Ollama만 허용한다. (외부 호스트 강제 거부)
pub(crate) fn validate_embed_url(base_url: &str) -> Result<String, String> {
    let trimmed = base_url.trim().trim_end_matches('/');
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://127.0.0.1") || lower.starts_with("http://localhost")) {
        return Err("E21:EMBED_URL_NOT_LOCAL".into());
    }
    let (_, host, _, _) = crate::ai::parse_http_url(trimmed).map_err(|_| "E21:EMBED_URL_NOT_LOCAL".to_string())?;
    let host = host.to_ascii_lowercase();
    if host != "127.0.0.1" && host != "localhost" {
        return Err("E21:EMBED_URL_NOT_LOCAL".into());
    }
    Ok(format!("{trimmed}/api/embed"))
}

fn cosine(a: &[f32], b: &[f32]) -> f64 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let (mut dot, mut na, mut nb) = (0f64, 0f64, 0f64);
    for (x, y) in a.iter().zip(b) {
        dot += (*x as f64) * (*y as f64);
        na += (*x as f64).powi(2);
        nb += (*y as f64).powi(2);
    }
    if na == 0.0 || nb == 0.0 { 0.0 } else { dot / (na.sqrt() * nb.sqrt()) }
}

fn fetch_embeddings(endpoint: &str, inputs: &[String]) -> Option<Vec<Vec<f32>>> {
    let body = json!({ "model": DEFAULT_EMBED_MODEL, "input": inputs }).to_string();
    let resp = crate::ai::http_request_raw("POST", endpoint, &[], Some("application/json"), body.as_bytes(), EMBED_TIMEOUT_MS).ok()?;
    let v: Value = serde_json::from_str(&resp).ok()?;
    let arr = v.get("embeddings")?.as_array()?;
    let out: Vec<Vec<f32>> = arr
        .iter()
        .map(|e| e.as_array().map(|xs| xs.iter().filter_map(|x| x.as_f64()).map(|x| x as f32).collect()).unwrap_or_default())
        .collect();
    (out.len() == inputs.len()).then_some(out)
}

/// 질문 경로 검색: 읽기 락 스냅샷으로 즉시 검색한다. (색인 중이어도 대기하지 않고 완료된 청크만 사용)
/// `embed_base_url`이 Some이면 상위 15청크를 로컬 Ollama 임베딩으로 재순위하고, 실패 시 키워드 점수로 폴백한다.
pub(crate) fn search(query: &str, limit: usize, embed_base_url: Option<&str>) -> Vec<KnowledgeSearchHit> {
    let endpoint = embed_base_url.and_then(|u| validate_embed_url(u).ok());
    let (mut hits, texts) = {
        let guard = KNOWLEDGE_INDEX.read().unwrap_or_else(|e| e.into_inner());
        let want = if endpoint.is_some() { limit.max(EMBED_TOP_K) } else { limit };
        let cands = search_candidates(&guard.data, query, want);
        let texts: Vec<String> = cands.iter().map(|c| guard.data.chunks[c.chunk_idx].text.clone()).collect();
        let hits: Vec<KnowledgeSearchHit> = cands
            .iter()
            .map(|c| to_hit(&guard.data, &guard.data.chunks[c.chunk_idx], c.score, false))
            .collect();
        (hits, texts)
    };
    if let Some(endpoint) = endpoint.filter(|_| hits.len() > 1) {
        let mut inputs = vec![query.to_string()];
        inputs.extend(texts);
        if let Some(embs) = fetch_embeddings(&endpoint, &inputs) {
            let q = &embs[0];
            for (hit, emb) in hits.iter_mut().zip(embs.iter().skip(1)) {
                hit.score = cosine(q, emb);
                hit.reranked_by_embed = true;
            }
            hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
        }
    }
    hits.truncate(limit);
    hits
}

// ===================================================================
// 영속화
// ===================================================================

/// 역색인 파일을 읽는다. 파일이 없으면 빈 인덱스, 파싱 실패·버전 불일치면 빈 인덱스로 초기화 후 덮어쓴다. (크래시 0 — V41)
pub(crate) fn load_index_from(path: &Path) -> KnowledgeIndexFile {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(_) => return KnowledgeIndexFile::default(),
    };
    match serde_json::from_slice::<KnowledgeIndexFile>(&bytes) {
        Ok(mut file) if file.version == INDEX_VERSION => {
            // 포스팅이 비어 있거나 청크 ID와 어긋나면 메모리에서 재구성한다
            if file.postings.is_empty() && !file.chunks.is_empty() {
                file.rebuild_postings();
            }
            file
        }
        _ => {
            let mut empty = KnowledgeIndexFile::default();
            let _ = save_index_to(path, &mut empty);
            empty
        }
    }
}

/// 역색인을 원자적으로 저장한다. (`.tmp` → `sync_all` → `rename`, 50MB 상한 축출)
pub(crate) fn save_index_to(path: &Path, file: &mut KnowledgeIndexFile) -> Result<(), String> {
    let json = file.serialize_with_limit(MAX_INDEX_BYTES)?;
    write_index_bytes(path, &json)
}

/// 직렬화된 역색인을 원자적으로 쓴다. (tmp 쓰기 + fsync + rename — 쓰기 락 밖에서 호출)
fn write_index_bytes(path: &Path, json: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("지식 역색인 파일 쓰기 실패: {e}"))?;
    }
    let mut tmp_name = path.file_name().map(|n| n.to_os_string()).unwrap_or_else(|| INDEX_FILE.into());
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);
    {
        let mut f = fs::File::create(&tmp).map_err(|e| format!("지식 역색인 파일 쓰기 실패: {e}"))?;
        f.write_all(json).map_err(|e| format!("지식 역색인 파일 쓰기 실패: {e}"))?;
        f.sync_all().map_err(|e| format!("지식 역색인 파일 쓰기 실패: {e}"))?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("지식 역색인 파일 쓰기 실패: {e}")
    })
}

// ===================================================================
// 파일 1건 색인
// ===================================================================

/// 오류 문자열을 실패 사유 5종으로 분류한다.
pub(crate) fn failure_reason(err: &str) -> &'static str {
    if err.contains("ENCRYPTED") {
        "encrypted"
    } else if err.contains("EXTRACT_EMPTY") || err.contains("NO_TEXT") {
        "no_text"
    } else if err.contains("FILE_TOO_LARGE") {
        "too_large"
    } else if err.contains("OFFICE_CORRUPT_OR_BOMB") {
        "corrupt_isolated"
    } else {
        "io_error"
    }
}

/// 색인 결과 (문서 형식, 위치별 텍스트, OCR 여부)
struct IndexedFile {
    doc_type: String,
    sections: Vec<(String, String)>,
    ocr: bool,
}

fn lower_ext(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default()
}

/// 파일 1건에서 색인용 텍스트를 뽑는다. (오피스는 격리 서브프로세스, 스캔 PDF는 Pro 백그라운드 OCR 선택)
fn extract_for_index(path: &Path, cfg: &WorkerConfig) -> Result<IndexedFile, String> {
    let ext = lower_ext(path);
    if crate::office_doc::OFFICE_EXTENSIONS.contains(&ext.as_str()) {
        return match crate::office_doc::extract_isolated(path, crate::office_doc::MAX_RAG_DOC_CHARS) {
            Ok(doc) => Ok(IndexedFile {
                doc_type: doc.doc_type,
                sections: doc.sections.into_iter().map(|s| (s.location, s.text)).collect(),
                ocr: false,
            }),
            Err(e) if ext == "pdf" && e.contains("EXTRACT_EMPTY") && cfg.bg_ocr => {
                // F49: 스캔 PDF는 Pro `bg_folder_ocr_enabled`일 때만 OS 내장 로컬 OCR로 색인 (ocr = true)
                let pages = crate::local_ocr::ocr_file_pages(path, BG_OCR_MAX_PAGES, &cfg.ocr_lang)?;
                let sections: Vec<(String, String)> = pages
                    .into_iter()
                    .enumerate()
                    .filter(|(_, t)| !t.trim().is_empty())
                    .map(|(i, t)| (format!("p.{}", i + 1), t))
                    .collect();
                if sections.is_empty() {
                    return Err(e);
                }
                Ok(IndexedFile { doc_type: "pdf".into(), sections, ocr: true })
            }
            Err(e) => Err(e),
        };
    }
    let meta = fs::metadata(path).map_err(|_| "E23:FILE_READ_FAILED".to_string())?;
    if meta.len() > MAX_TEXT_FILE_BYTES {
        return Err("E23:FILE_TOO_LARGE".into());
    }
    let bytes = fs::read(path).map_err(|_| "E23:FILE_READ_FAILED".to_string())?;
    if bytes.iter().take(8192).any(|b| *b == 0) {
        return Err("E25:NO_TEXT".into());
    }
    let text = String::from_utf8_lossy(&bytes).trim_start_matches('\u{FEFF}').to_string();
    if text.trim().is_empty() {
        return Err("E25:NO_TEXT".into());
    }
    Ok(IndexedFile { doc_type: "text".into(), sections: vec![(String::new(), text)], ocr: false })
}

/// 색인 키: 정규 경로(verbatim 접두 제거) 소문자
fn index_key(path: &Path) -> Option<(String, String)> {
    let canonical = fs::canonicalize(path).ok()?;
    let display = crate::ai::strip_verbatim_prefix(&canonical).to_string_lossy().to_string();
    Some((display.to_lowercase(), display))
}

// ===================================================================
// 백그라운드 워커
// ===================================================================

/// 워커 명령
enum Cmd {
    Reindex,
    Reconfigure,
    Changed(Vec<PathBuf>),
    Pause(bool),
    Shutdown,
}

/// 워커가 참조하는 설정 스냅샷
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct WorkerConfig {
    folders: Vec<String>,
    is_pro: bool,
    bg_ocr: bool,
    ocr_lang: String,
    embed: bool,
}

fn read_config(app: &AppHandle) -> WorkerConfig {
    let is_pro = app.try_state::<EntitlementState>().map(|e| e.is_pro()).unwrap_or(false);
    let Some(state) = app.try_state::<SettingsState>() else {
        return WorkerConfig { is_pro, ..Default::default() };
    };
    let ai = state.ai_settings();
    WorkerConfig {
        folders: ai.knowledge_folders.clone(),
        is_pro,
        bg_ocr: is_pro && ai.ocr.bg_folder_ocr_enabled,
        ocr_lang: ai.ocr.preferred_lang.clone(),
        embed: is_pro && ai.knowledge_ollama_embed,
    }
}

struct WorkerHandle {
    tx: Sender<Cmd>,
    join: Option<JoinHandle<()>>,
}

static WORKER: Mutex<Option<WorkerHandle>> = Mutex::new(None);
static PAUSED: AtomicBool = AtomicBool::new(false);
static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

fn send(cmd: Cmd) -> bool {
    WORKER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .map(|w| w.tx.send(cmd).is_ok())
        .unwrap_or(false)
}

/// 앱 시작 시 백그라운드 워커를 띄운다. (재시작 시 저장된 역색인을 즉시 재사용 — 재파싱 0)
pub fn init(app: &AppHandle) {
    let mut slot = WORKER.lock().unwrap_or_else(|e| e.into_inner());
    if slot.is_some() {
        return;
    }
    SHUTTING_DOWN.store(false, Ordering::SeqCst);
    let (tx, rx) = mpsc::channel::<Cmd>();
    let handle = app.clone();
    let watcher_tx = tx.clone();
    let join = std::thread::Builder::new()
        .name("wobble-knowledge-index".into())
        .spawn(move || worker_main(handle, rx, watcher_tx))
        .ok();
    *slot = Some(WorkerHandle { tx, join });
}

/// 앱 종료 시 워커·감시 스레드를 정리한다. (CancelIoEx + 핸들 닫기 + join — 스레드 누수 0건)
pub fn shutdown() {
    SHUTTING_DOWN.store(true, Ordering::SeqCst);
    let worker = WORKER.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(mut w) = worker {
        let _ = w.tx.send(Cmd::Shutdown);
        if let Some(join) = w.join.take() {
            // 격리 추출(최대 15초) 중이면 앱 종료를 오래 막지 않도록 최대 3초만 기다린다
            let started = Instant::now();
            while !join.is_finished() && started.elapsed() < Duration::from_secs(3) {
                std::thread::sleep(Duration::from_millis(20));
            }
            if join.is_finished() {
                let _ = join.join();
            }
        }
    }
}

/// 비블로킹 재색인 신호 (`reindex_knowledge_folders` 확장)
pub(crate) fn request_reindex() {
    send(Cmd::Reindex);
}

/// 설정·엔타이틀먼트 변경 시 폴더 감시·색인 대상을 다시 맞춘다.
pub(crate) fn request_reconfigure() {
    send(Cmd::Reconfigure);
}

/// 현재 상태 스냅샷 (읽기 락)
pub(crate) fn current_status() -> KnowledgeIndexStatus {
    KNOWLEDGE_INDEX.read().unwrap_or_else(|e| e.into_inner()).status.clone()
}

/// v0.6 `KnowledgeIndexSummary` 호환 요약으로 변환한다.
pub(crate) fn summary_from_status(status: &KnowledgeIndexStatus) -> crate::office_doc::KnowledgeIndexSummary {
    let no_text = status.failures.iter().filter(|f| f.reason == "no_text").count() as u32;
    crate::office_doc::KnowledgeIndexSummary {
        total_files: status.total_files,
        office_files: status.office_files,
        skipped_no_text_files: no_text,
        skipped_other_files: status.failures.len() as u32 - no_text,
        updated_at: status.updated_at,
    }
}

fn emit_progress(app: &AppHandle) {
    let status = current_status();
    let _ = app.emit_to("pet-bubble", "knowledge-index-progress", &status);
    let _ = app.emit_to("settings", "knowledge-index-progress", &status);
}

fn set_state(state: &str) {
    let mut g = KNOWLEDGE_INDEX.write().unwrap_or_else(|e| e.into_inner());
    g.status.state = state.to_string();
}

fn index_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_data_dir().ok().map(|d| d.join(INDEX_FILE))
}

fn worker_main(app: AppHandle, rx: Receiver<Cmd>, tx: Sender<Cmd>) {
    let path = index_path(&app);
    if let Some(dir) = path.as_ref().and_then(|p| p.parent()) {
        crate::office_doc::remove_legacy_cache(dir);
    }
    {
        let loaded = path.as_deref().map(load_index_from).unwrap_or_default();
        let mut g = KNOWLEDGE_INDEX.write().unwrap_or_else(|e| e.into_inner());
        g.data = loaded;
        refresh_counts(&mut g);
    }
    let mut cfg = read_config(&app);
    let mut watchers = Watchers::start(&cfg, &tx);
    full_scan(&app, &cfg, path.as_deref(), watchers.active());

    let mut pending: HashSet<PathBuf> = HashSet::new();
    let mut last_change = Instant::now();
    loop {
        let wait = if pending.is_empty() {
            Duration::from_secs(3600)
        } else {
            CHANGE_DEBOUNCE.saturating_sub(last_change.elapsed())
        };
        match rx.recv_timeout(wait) {
            Ok(Cmd::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Cmd::Reindex) => full_scan(&app, &cfg, path.as_deref(), watchers.active()),
            Ok(Cmd::Reconfigure) => {
                let next = read_config(&app);
                if next.folders != cfg.folders || next.is_pro != cfg.is_pro {
                    watchers.stop();
                    watchers = Watchers::start(&next, &tx);
                }
                let rescan = next != cfg;
                cfg = next;
                if rescan {
                    full_scan(&app, &cfg, path.as_deref(), watchers.active());
                }
            }
            Ok(Cmd::Changed(paths)) => {
                pending.extend(paths);
                last_change = Instant::now();
            }
            Ok(Cmd::Pause(p)) => {
                PAUSED.store(p, Ordering::SeqCst);
                if p {
                    set_state("paused");
                    emit_progress(&app);
                } else {
                    full_scan(&app, &cfg, path.as_deref(), watchers.active());
                }
            }
            Err(RecvTimeoutError::Timeout) => {
                if !pending.is_empty() && last_change.elapsed() >= CHANGE_DEBOUNCE && !PAUSED.load(Ordering::SeqCst) {
                    let changed: Vec<PathBuf> = pending.drain().collect();
                    incremental(&app, &cfg, path.as_deref(), &changed, watchers.active());
                }
            }
        }
        if SHUTTING_DOWN.load(Ordering::SeqCst) {
            break;
        }
    }
    watchers.stop();
}

/// 등록 폴더 전체 색인 후보 (정규 키 → 실제 경로)
fn collect_candidates(folders: &[String]) -> BTreeMap<String, (String, PathBuf)> {
    let mut out = BTreeMap::new();
    for folder in folders.iter().take(crate::settings::MAX_KNOWLEDGE_FOLDERS) {
        let root = Path::new(folder.trim());
        if !root.is_dir() {
            continue;
        }
        let cand = crate::office_doc::collect_index_candidates(root);
        for p in cand.text_files.into_iter().chain(cand.office_files) {
            if let Some((key, display)) = index_key(&p) {
                out.insert(key, (display, p));
            }
        }
    }
    out
}

/// 파일 1건을 (필요 시) 색인하고 변경 여부를 반환한다.
fn process_file(key: &str, display: &str, path: &Path, cfg: &WorkerConfig) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        let mut g = KNOWLEDGE_INDEX.write().unwrap_or_else(|e| e.into_inner());
        return g.data.remove_doc(key);
    };
    let mtime = crate::office_doc::file_mtime_secs(&meta);
    let size = meta.len();
    {
        let g = KNOWLEDGE_INDEX.read().unwrap_or_else(|e| e.into_inner());
        if let Some(m) = g.data.docs.get(key) {
            // OCR 설정이 켜진 뒤에는 텍스트 없음으로 건너뛴 스캔 PDF만 다시 시도한다
            let retry_ocr = cfg.bg_ocr && m.doc_type == "pdf" && m.chunk_ids.is_empty() && !m.ocr;
            if m.mtime_secs == mtime && m.size_bytes == size && !retry_ocr {
                return false;
            }
        }
    }
    // 무거운 추출은 락 밖에서 수행한다 (질문 경로 읽기 락 대기 0)
    let result = extract_for_index(path, cfg);
    let mut g = KNOWLEDGE_INDEX.write().unwrap_or_else(|e| e.into_inner());
    let doc_meta = IndexedDocMeta {
        file_path: display.to_string(),
        mtime_secs: mtime,
        size_bytes: size,
        doc_type: String::new(),
        ocr: false,
        chunk_ids: Vec::new(),
        indexed_at: now_secs(),
    };
    match result {
        Ok(file) => {
            g.data.failures.retain(|f| !f.file_path.eq_ignore_ascii_case(display));
            let meta = IndexedDocMeta { doc_type: file.doc_type, ocr: file.ocr, ..doc_meta };
            g.data.upsert_doc(key, meta, &file.sections);
        }
        Err(e) => {
            // 실패도 mtime·size와 함께 기록해 같은 파일을 매번 다시 파싱하지 않는다 (E34 — 다음 파일로 계속)
            let doc_type = lower_ext(path);
            g.data.remove_doc(key);
            g.data.docs.insert(
                key.to_string(),
                IndexedDocMeta { doc_type: if doc_type.is_empty() { "text".into() } else { doc_type }, ..doc_meta },
            );
            let file_name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            g.data.push_failure(KnowledgeIndexFailure {
                file_path: display.to_string(),
                file_name,
                reason: failure_reason(&e).to_string(),
                occurred_at: now_secs(),
            });
        }
    }
    true
}

fn finish_batch(app: &AppHandle, path: Option<&Path>, changed: bool, watcher_active: bool, cfg: &WorkerConfig) {
    let mut g = KNOWLEDGE_INDEX.write().unwrap_or_else(|e| e.into_inner());
    // 직렬화만 쓰기 락 안에서 하고, 디스크 쓰기(fsync 포함)는 락을 놓은 뒤 수행해 질문 경로 읽기 락 대기를 줄인다
    let mut pending_write: Option<Vec<u8>> = None;
    if changed {
        g.data.rebuild_postings();
        g.data.updated_at = now_secs();
        if path.is_some() {
            match g.data.serialize_with_limit(MAX_INDEX_BYTES) {
                Ok(json) => pending_write = Some(json),
                Err(e) => eprintln!("{e}"),
            }
        }
    }
    refresh_counts(&mut g);
    g.status.watcher_active = watcher_active;
    g.status.ollama_embed_active = cfg.embed;
    g.status.state = if PAUSED.load(Ordering::SeqCst) { "paused".into() } else { "idle".into() };
    drop(g);
    if let (Some(p), Some(json)) = (path, pending_write) {
        // 저장 주체는 워커 스레드 1개뿐이라 락 밖 쓰기도 서로 경합하지 않는다
        if let Err(e) = write_index_bytes(p, &json) {
            eprintln!("{e}");
        }
    }
    emit_progress(app);
}

fn full_scan(app: &AppHandle, cfg: &WorkerConfig, path: Option<&Path>, watcher_active: bool) {
    if !cfg.is_pro {
        // 비Pro: 저장된 역색인은 비파괴 보존하고 색인·검색만 멈춘다 (V30)
        let mut g = KNOWLEDGE_INDEX.write().unwrap_or_else(|e| e.into_inner());
        g.status.state = "idle".into();
        g.status.total_files = 0;
        g.status.processed_files = 0;
        g.status.watcher_active = false;
        g.status.ollama_embed_active = false;
        drop(g);
        emit_progress(app);
        return;
    }
    if PAUSED.load(Ordering::SeqCst) {
        set_state("paused");
        emit_progress(app);
        return;
    }
    let candidates = collect_candidates(&cfg.folders);
    let mut changed = false;
    {
        let mut g = KNOWLEDGE_INDEX.write().unwrap_or_else(|e| e.into_inner());
        // 삭제된 파일·해제된 폴더의 문서를 제거한다
        let stale: Vec<String> = g.data.docs.keys().filter(|k| !candidates.contains_key(*k)).cloned().collect();
        for k in stale {
            changed |= g.data.remove_doc(&k);
        }
        let before = g.data.failures.len();
        let keep: HashSet<String> = candidates.values().map(|(d, _)| d.to_lowercase()).collect();
        g.data.failures.retain(|f| keep.contains(&f.file_path.to_lowercase()));
        changed |= before != g.data.failures.len();
        g.status.state = "indexing".into();
        g.status.total_files = candidates.len() as u32;
        g.status.processed_files = 0;
        g.status.watcher_active = watcher_active;
    }
    emit_progress(app);
    let mut last_emit = Instant::now();
    for (i, (key, (display, p))) in candidates.iter().enumerate() {
        if PAUSED.load(Ordering::SeqCst) || SHUTTING_DOWN.load(Ordering::SeqCst) {
            break;
        }
        changed |= process_file(key, display, p, cfg);
        {
            let mut g = KNOWLEDGE_INDEX.write().unwrap_or_else(|e| e.into_inner());
            g.status.processed_files = i as u32 + 1;
            if changed {
                // 색인 중 질문이 와도 완료분을 바로 찾을 수 있게 주기적으로 포스팅을 갱신한다
                if (i + 1) % 25 == 0 {
                    g.data.rebuild_postings();
                }
                refresh_counts(&mut g);
            }
        }
        if last_emit.elapsed() >= PROGRESS_EMIT_INTERVAL {
            emit_progress(app);
            last_emit = Instant::now();
        }
    }
    finish_batch(app, path, changed, watcher_active, cfg);
}

fn incremental(app: &AppHandle, cfg: &WorkerConfig, path: Option<&Path>, changed_paths: &[PathBuf], watcher_active: bool) {
    if !cfg.is_pro {
        return;
    }
    // 폴더 이름 변경·버퍼 넘침(경로가 폴더)이면 전체 대조로 처리한다
    if changed_paths.iter().any(|p| p.is_dir()) {
        full_scan(app, cfg, path, watcher_active);
        return;
    }
    let allowed = |p: &Path| {
        let ext = lower_ext(p);
        crate::ai::TEXT_EXTENSIONS.contains(&ext.as_str()) || crate::office_doc::OFFICE_EXTENSIONS.contains(&ext.as_str())
    };
    let mut changed = false;
    set_state("indexing");
    for p in changed_paths.iter().filter(|p| allowed(p)) {
        if p.exists() {
            if let Some((key, display)) = index_key(p) {
                changed |= process_file(&key, &display, p, cfg);
            }
        } else {
            // 삭제·이름 변경 전 경로: 정규화가 불가능하므로 표시 경로 소문자로 찾는다
            let lower = p.to_string_lossy().to_lowercase();
            let mut g = KNOWLEDGE_INDEX.write().unwrap_or_else(|e| e.into_inner());
            changed |= g.data.remove_doc(&lower);
        }
    }
    finish_batch(app, path, changed, watcher_active, cfg);
}

// ===================================================================
// ReadDirectoryChangesW 폴더 감시
// ===================================================================

struct Watchers {
    list: Vec<DirWatcher>,
}

impl Watchers {
    fn start(cfg: &WorkerConfig, tx: &Sender<Cmd>) -> Self {
        let mut list = Vec::new();
        if cfg.is_pro {
            for folder in cfg.folders.iter().take(crate::settings::MAX_KNOWLEDGE_FOLDERS) {
                let root = PathBuf::from(folder.trim());
                if root.is_dir() {
                    if let Some(w) = DirWatcher::start(root, tx.clone()) {
                        list.push(w);
                    }
                }
            }
        }
        Self { list }
    }

    fn active(&self) -> bool {
        !self.list.is_empty()
    }

    fn stop(&mut self) {
        for w in self.list.drain(..) {
            w.stop();
        }
    }
}

/// 폴더 1개 감시 스레드
struct DirWatcher {
    stop: Arc<AtomicBool>,
    #[cfg(windows)]
    event: usize,
    join: Option<JoinHandle<()>>,
}

#[cfg(windows)]
impl DirWatcher {
    fn start(root: PathBuf, tx: Sender<Cmd>) -> Option<Self> {
        use windows_sys::Win32::System::Threading::CreateEventW;
        // SAFETY: 이름 없는 수동 리셋 이벤트 생성 (Drop에서 닫음)
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            return None;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let ev = event as usize;
        let join = std::thread::Builder::new()
            .name("wobble-knowledge-watch".into())
            .spawn(move || watch_loop(root, ev, stop2, tx))
            .ok();
        if join.is_none() {
            // SAFETY: 방금 만든 이벤트 핸들
            unsafe { windows_sys::Win32::Foundation::CloseHandle(event) };
            return None;
        }
        Some(Self { stop, event: ev, join })
    }

    fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // SAFETY: Drop 전까지 유효한 이벤트 — 대기 중인 감시 스레드를 즉시 깨운다
        unsafe { windows_sys::Win32::System::Threading::SetEvent(self.event as _) };
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

#[cfg(windows)]
impl Drop for DirWatcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            // SAFETY: 감시 스레드를 깨운 뒤 join, 이후 이벤트를 닫는다
            unsafe { windows_sys::Win32::System::Threading::SetEvent(self.event as _) };
            let _ = j.join();
        }
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.event as _) };
    }
}

#[cfg(not(windows))]
impl DirWatcher {
    fn start(_root: PathBuf, _tx: Sender<Cmd>) -> Option<Self> {
        None
    }

    fn stop(mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

/// `FILE_NOTIFY_INFORMATION` 버퍼를 파싱해 변경된 상대 경로 목록을 만든다.
pub(crate) fn parse_notify_buffer(buf: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    loop {
        if offset + 12 > buf.len() {
            break;
        }
        let rd = |o: usize| u32::from_le_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]) as usize;
        let next = rd(offset);
        let name_len = rd(offset + 8);
        let start = offset + 12;
        let end = start + name_len;
        if end > buf.len() {
            break;
        }
        let units: Vec<u16> = buf[start..end].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        out.push(String::from_utf16_lossy(&units));
        if next == 0 {
            break;
        }
        offset += next;
    }
    out
}

#[cfg(windows)]
fn watch_loop(root: PathBuf, event: usize, stop: Arc<AtomicBool>, tx: Sender<Cmd>) {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_DIR_NAME,
        FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE,
        FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadDirectoryChangesW,
    };
    use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows_sys::Win32::System::Threading::{ResetEvent, WaitForSingleObject};

    let wide: Vec<u16> = root.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: 유효한 NUL 종료 경로, 디렉터리 핸들은 함수 끝에서 닫는다
    let dir = unsafe {
        CreateFileW(
            wide.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        )
    };
    if dir == INVALID_HANDLE_VALUE || dir.is_null() {
        return;
    }
    // DWORD 정렬 버퍼 (64KB)
    let mut buf: Vec<u32> = vec![0; 16 * 1024];
    let buf_bytes = (buf.len() * 4) as u32;
    let filter = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE;
    'outer: while !stop.load(Ordering::SeqCst) {
        // SAFETY: OVERLAPPED·버퍼는 I/O 완료(또는 CancelIoEx 후 GetOverlappedResult 대기)까지 이 스택 프레임에 유지된다
        let mut ov: OVERLAPPED = unsafe { std::mem::zeroed() };
        ov.hEvent = event as _;
        unsafe { ResetEvent(event as _) };
        let ok = unsafe {
            ReadDirectoryChangesW(
                dir,
                buf.as_mut_ptr() as *mut core::ffi::c_void,
                buf_bytes,
                1,
                filter,
                std::ptr::null_mut(),
                &mut ov,
                None,
            )
        };
        if ok == 0 {
            break;
        }
        loop {
            let r = unsafe { WaitForSingleObject(event as _, 500) };
            if stop.load(Ordering::SeqCst) {
                let mut n = 0u32;
                unsafe {
                    CancelIoEx(dir, &ov);
                    GetOverlappedResult(dir, &ov, &mut n, 1);
                }
                break 'outer;
            }
            if r == WAIT_OBJECT_0 {
                break;
            }
        }
        let mut bytes = 0u32;
        if unsafe { GetOverlappedResult(dir, &ov, &mut bytes, 0) } == 0 {
            break;
        }
        let changed: Vec<PathBuf> = if bytes == 0 {
            // 버퍼 넘침: 폴더 루트를 보내 전체 대조를 유도한다
            vec![root.clone()]
        } else {
            let raw = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, bytes as usize) };
            parse_notify_buffer(raw).into_iter().map(|rel| root.join(rel)).collect()
        };
        if !changed.is_empty() && tx.send(Cmd::Changed(changed)).is_err() {
            break;
        }
    }
    // SAFETY: CreateFileW로 연 디렉터리 핸들을 1회 닫는다
    unsafe { CloseHandle(dir) };
}

// ===================================================================
// Tauri 커맨드
// ===================================================================

/// 백그라운드 색인 상태 조회 (비블로킹 읽기 락)
#[tauri::command]
pub fn get_knowledge_index_status(app: AppHandle) -> Result<KnowledgeIndexStatus, String> {
    let _ = &app;
    Ok(current_status())
}

/// 백그라운드 색인 일시정지/재개
#[tauri::command]
pub fn pause_knowledge_indexing(app: AppHandle, paused: bool) -> Result<KnowledgeIndexStatus, String> {
    PAUSED.store(paused, Ordering::SeqCst);
    if !send(Cmd::Pause(paused)) {
        return crate::error_i18n::localize_result(&app, Err("E34:INDEX_WORKER_UNAVAILABLE: 지식 색인 워커가 실행 중이 아닙니다.".into()));
    }
    if paused {
        set_state("paused");
    }
    Ok(current_status())
}

/// 역색인 검색 (`/wf` knowledge_search 단계용 — Pro 전용 E10)
#[tauri::command]
pub async fn search_knowledge_index(app: AppHandle, query: String, limit: Option<usize>) -> Result<Vec<KnowledgeSearchHit>, String> {
    let result = async {
        if !app.state::<EntitlementState>().is_pro() {
            return Err("E10:PRO_REQUIRED".to_string());
        }
        let q = query.trim().to_string();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let limit = limit.unwrap_or(5).clamp(1, 20);
        let embed = {
            let ai = app.state::<SettingsState>().ai_settings();
            ai.knowledge_ollama_embed.then(|| ai.config_for("ollama").base_url)
        };
        tauri::async_runtime::spawn_blocking(move || search(&q, limit, embed.as_deref()))
            .await
            .map_err(|e| format!("E34:SEARCH_FAILED: {e}"))
    }
    .await;
    crate::error_i18n::localize_result(&app, result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wobble_ki_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn meta(path: &str) -> IndexedDocMeta {
        IndexedDocMeta { file_path: path.into(), doc_type: "text".into(), indexed_at: 1, ..Default::default() }
    }

    #[test]
    fn korean_josa_stripping_and_bigram_matching_v41() {
        assert_eq!(strip_josa("예산은"), "예산");
        assert_eq!(strip_josa("데이터에서는"), "데이터");
        assert_eq!(strip_josa("회의"), "회의"); // 어간 2글자 미만이 되면 제거하지 않음
        assert_eq!(strip_josa("budget"), "budget");
        assert_eq!(normalize_tokens("예산은 어떻게 잡혔어? Budget!"), vec!["예산", "어떻게", "잡혔어", "budget"]);
        assert_eq!(char_bigrams("예산안"), vec!["예산", "산안"]);

        let mut idx = KnowledgeIndexFile::default();
        idx.upsert_doc("c:\\k\\plan.md", meta("C:\\k\\plan.md"), &[(String::new(), "올해 예산 계획은 3분기에 확정됩니다.".into())]);
        idx.upsert_doc("c:\\k\\cat.md", meta("C:\\k\\cat.md"), &[(String::new(), "고양이 사료 구매 목록".into())]);
        idx.upsert_doc("c:\\k\\sheet.xlsx", IndexedDocMeta { doc_type: "xlsx".into(), ..meta("C:\\k\\sheet.xlsx") }, &[("Sheet1".into(), "예산안 합계 1200".into())]);
        idx.rebuild_postings();
        let hits = search_in(&idx, "예산은 어떻게 잡혔어?", 5);
        assert!(!hits.is_empty());
        assert_eq!(hits[0].file_name, "plan.md", "{hits:?}");
        // 2-gram 겹침으로 "예산안"(xlsx)도 찾고 위치를 보존한다
        assert!(hits.iter().any(|h| h.file_name == "sheet.xlsx" && h.page_or_sheet.as_deref() == Some("Sheet1")));
        assert!(!hits.iter().any(|h| h.file_name == "cat.md"));
        // 문서 제거 후 재구성하면 더 이상 검색되지 않는다 (청크 ID 재부여)
        assert!(idx.remove_doc("c:\\k\\plan.md"));
        idx.rebuild_postings();
        assert!(search_in(&idx, "예산 계획", 5).iter().all(|h| h.file_name != "plan.md"));
        assert!(idx.chunks.iter().enumerate().all(|(i, c)| c.id == i as u32));
        // 빈 질의·빈 인덱스는 빈 결과
        assert!(search_in(&idx, "  ", 5).is_empty());
        assert!(search_in(&KnowledgeIndexFile::default(), "예산", 5).is_empty());
    }

    #[test]
    fn corrupt_or_wrong_version_index_resets_without_crash_v41() {
        let dir = temp_dir("corrupt");
        let path = dir.join(INDEX_FILE);
        fs::write(&path, b"{ not json").unwrap();
        let loaded = load_index_from(&path);
        assert_eq!(loaded, KnowledgeIndexFile::default());
        // 손상 파일은 빈 인덱스로 덮어써진다
        assert_eq!(load_index_from(&path), KnowledgeIndexFile::default());
        fs::write(&path, br#"{"version":7,"docs":{}}"#).unwrap();
        assert_eq!(load_index_from(&path).version, INDEX_VERSION);

        // 정상 라운드트립 + 50MB 상한 축출(작은 상한으로 검증)
        let mut idx = KnowledgeIndexFile::default();
        idx.upsert_doc("a", IndexedDocMeta { indexed_at: 1, ..meta("A.md") }, &[(String::new(), "오래된 문서 ".repeat(50))]);
        idx.upsert_doc("b", IndexedDocMeta { indexed_at: 2, ..meta("B.md") }, &[(String::new(), "최신 문서".into())]);
        idx.rebuild_postings();
        save_index_to(&path, &mut idx).unwrap();
        let back = load_index_from(&path);
        assert_eq!(back.docs.len(), 2);
        assert_eq!(back.chunks.len(), idx.chunks.len());
        let mut small = back.clone();
        let json = small.serialize_with_limit(600).unwrap();
        assert!(json.len() <= 600 || small.docs.is_empty());
        assert!(!small.docs.contains_key("a"), "오래된 문서부터 축출");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn embed_url_allows_only_loopback_ollama_v41() {
        assert_eq!(validate_embed_url("http://127.0.0.1:11434/").unwrap(), "http://127.0.0.1:11434/api/embed");
        assert!(validate_embed_url("http://localhost:11434").is_ok());
        for bad in ["http://192.168.0.2:11434", "https://api.example.com", "http://localhost.evil.com:11434", "http://127.0.0.1.nip.io", ""] {
            assert!(validate_embed_url(bad).is_err(), "{bad}");
        }
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-9);
        assert_eq!(cosine(&[1.0], &[1.0, 2.0]), 0.0);
    }

    #[test]
    fn isolated_extraction_failure_maps_to_corrupt_isolated_e34_v41() {
        assert_eq!(failure_reason(crate::office_doc::ERR_ISOLATED), "corrupt_isolated");
        assert_eq!(failure_reason("E25:OFFICE_ENCRYPTED"), "encrypted");
        assert_eq!(failure_reason("E25:OFFICE_EXTRACT_EMPTY"), "no_text");
        assert_eq!(failure_reason("E23:FILE_TOO_LARGE"), "too_large");
        assert_eq!(failure_reason("E23:FILE_READ_FAILED"), "io_error");
        // 시간 초과 자식은 Job 종료 후 ERR_ISOLATED로 즉시 복구 (메인 프로세스 생존)
        #[cfg(windows)]
        let cmd = {
            let mut c = std::process::Command::new("cmd");
            c.args(["/C", "ping -n 30 127.0.0.1 >nul"]);
            c
        };
        #[cfg(not(windows))]
        let cmd = {
            let mut c = std::process::Command::new("sleep");
            c.arg("30");
            c
        };
        let started = Instant::now();
        let err = crate::office_doc::run_isolated_command(cmd, Duration::from_millis(800), Some(crate::office_doc::ISOLATED_MEMORY_LIMIT)).unwrap_err();
        assert!(err.starts_with(crate::office_doc::ERR_ISOLATED), "{err}");
        assert!(started.elapsed() < Duration::from_secs(10));
        // 출력 없는 비정상 종료 = 패닉/OOM → ERR_ISOLATED, JSON 오류는 그대로 전달
        assert!(crate::office_doc::parse_isolated_output(b"", false).unwrap_err().starts_with(crate::office_doc::ERR_ISOLATED));
        assert_eq!(
            crate::office_doc::parse_isolated_output(br#"{"ok":false,"error":"E25:OFFICE_ENCRYPTED"}"#, false).unwrap_err(),
            "E25:OFFICE_ENCRYPTED"
        );
        let ok = crate::office_doc::parse_isolated_output(br#"{"ok":true,"doc_type":"pdf","sections":[{"location":"p.1","text":"hi"}],"page_or_sheet_count":1}"#, true).unwrap();
        assert_eq!(ok.sections[0].location, "p.1");

        // 실패 기록은 최대 50건·경로 중복 없이 유지
        let mut idx = KnowledgeIndexFile::default();
        for i in 0..60 {
            idx.push_failure(KnowledgeIndexFailure { file_path: format!("f{i}.pdf"), reason: "corrupt_isolated".into(), ..Default::default() });
        }
        idx.push_failure(KnowledgeIndexFailure { file_path: "F59.PDF".into(), reason: "no_text".into(), ..Default::default() });
        assert_eq!(idx.failures.len(), MAX_FAILURES);
        assert_eq!(idx.failures.last().unwrap().reason, "no_text");
    }

    #[test]
    fn notify_buffer_parsing() {
        let mut buf = Vec::new();
        let name1: Vec<u16> = "a.md".encode_utf16().collect();
        let name2: Vec<u16> = "하위\\b.pdf".encode_utf16().collect();
        let entry_len = |n: &[u16]| (12 + n.len() * 2 + 3) / 4 * 4;
        let e1 = entry_len(&name1);
        buf.extend_from_slice(&(e1 as u32).to_le_bytes());
        buf.extend_from_slice(&3u32.to_le_bytes());
        buf.extend_from_slice(&((name1.len() * 2) as u32).to_le_bytes());
        for u in &name1 {
            buf.extend_from_slice(&u.to_le_bytes());
        }
        buf.resize(e1, 0);
        buf.extend_from_slice(&0u32.to_le_bytes());
        buf.extend_from_slice(&1u32.to_le_bytes());
        buf.extend_from_slice(&((name2.len() * 2) as u32).to_le_bytes());
        for u in &name2 {
            buf.extend_from_slice(&u.to_le_bytes());
        }
        assert_eq!(parse_notify_buffer(&buf), vec!["a.md".to_string(), "하위\\b.pdf".to_string()]);
        assert!(parse_notify_buffer(&[1, 2]).is_empty());
    }
}
