//! 영구 다중 대화 세션 저장소 (F40)
//! `%APPDATA%\com.wobble.app\chat_sessions.json`에 원자적 쓰기(temp → rename)로 보관하고,
//! 손상 시 `.bak` 백업 후 빈 스토어로 안전 복구한다(V34). 비Pro는 최근 1세션 뷰만 반환하되 디스크 원본은 보존한다(V30).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::license::EntitlementState;
use crate::settings::SettingsState;

const CHAT_SESSIONS_FILE: &str = "chat_sessions.json";
/// Pro 최대 보관 세션 수 (초과 시 오래된 순 FIFO)
pub const MAX_SESSIONS: usize = 20;
/// 세션당 최대 보관 메시지 수 (초과 시 앞쪽부터 트림)
pub const MAX_MESSAGES_PER_SESSION: usize = 60;
/// 자동 제목 추출 길이 (첫 사용자 질문 기준)
const AUTO_TITLE_CHARS: usize = 24;
/// 세션 제목 최대 길이
const MAX_TITLE_CHARS: usize = 40;

/// 파일 입출력 직렬화 잠금 (동시 저장 시 temp 파일 경합 방지)
static CHAT_IO_LOCK: Mutex<()> = Mutex::new(());

/// 참고 출처 배지 (F39)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceCitation {
    /// "note" | "knowledge_file" | "attachment"
    pub kind: String,
    /// UI 배지 표시명
    pub label: String,
    /// 로컬 파일 절대 경로 (open_local_source에 전달)
    pub file_path: Option<String>,
}

/// 영구 대화 메시지 레코드 (F40)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatMessageRecord {
    pub id: String,
    /// "user" | "assistant"
    pub role: String,
    pub content: String,
    /// Unix epoch 초
    pub created_at: u64,
    pub target_title: Option<String>,
    pub ai_role: Option<String>,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub aborted: bool,
    pub sources: Vec<SourceCitation>,
    pub attachment_names: Vec<String>,
}

/// 영구 대화 세션 (F40)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatSession {
    pub id: String,
    /// 첫 사용자 질문 24자 자동 추출 (최대 40자 클램핑)
    pub title: String,
    pub created_at: u64,
    pub updated_at: u64,
    /// 세션당 최대 60메시지 보관
    pub messages: Vec<ChatMessageRecord>,
}

/// chat_sessions.json 최상위 저장 구조 (F40)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatSessionsStore {
    /// 항상 1
    pub version: u32,
    pub active_session_id: Option<String>,
    /// updated_at 내림차순
    pub sessions: Vec<ChatSession>,
    /// P15: 비Pro가 새 세션 저장을 시도했으나 기존 20세션 보존을 위해 디스크 쓰기를 건너뛴 응답이면 true.
    /// 응답 전용 플래그이며 디스크에는 항상 false로 기록된다.
    #[serde(default)]
    pub skipped_save_non_destructive: bool,
}

impl Default for ChatSessionsStore {
    fn default() -> Self {
        Self {
            version: 1,
            active_session_id: None,
            sessions: Vec::new(),
            skipped_save_non_destructive: false,
        }
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn now_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// 세션 파일 경로 (`app_data_dir/chat_sessions.json`)
fn sessions_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("앱 데이터 경로를 확인할 수 없습니다: {e}"))?;
    Ok(dir.join(CHAT_SESSIONS_FILE))
}

/// `path`에 접미사를 붙인 형제 경로를 만든다. (예: chat_sessions.json → chat_sessions.json.bak)
fn sibling_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|n| n.to_os_string())
        .unwrap_or_else(|| CHAT_SESSIONS_FILE.into());
    name.push(suffix);
    path.with_file_name(name)
}

/// 스토어를 임시 파일에 쓴 뒤 rename으로 교체한다. (중간 크래시 시에도 기존 파일 보존)
pub(crate) fn write_store_atomic(path: &Path, store: &ChatSessionsStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("세션 폴더 생성 실패: {e}"))?;
        }
    }
    // P15: 응답 전용 플래그는 디스크에 true로 남기지 않는다
    let mut on_disk = store.clone();
    on_disk.skipped_save_non_destructive = false;
    let json = serde_json::to_vec_pretty(&on_disk).map_err(|e| format!("세션 직렬화 실패: {e}"))?;
    let tmp = sibling_with_suffix(path, ".tmp");
    {
        let mut file = fs::File::create(&tmp).map_err(|e| format!("세션 임시 파일 생성 실패: {e}"))?;
        file.write_all(&json)
            .map_err(|e| format!("세션 임시 파일 쓰기 실패: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("세션 임시 파일 동기화 실패: {e}"))?;
    }
    // Windows에서도 std::fs::rename은 기존 대상 파일을 교체한다 (MOVEFILE_REPLACE_EXISTING)
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("세션 파일 교체 실패: {e}")
    })
}

/// 스토어를 읽는다. 파일이 없으면 빈 스토어, 손상되었으면 `.bak` 백업 후 빈 스토어로 복구한다. (V34)
pub(crate) fn load_store_from(path: &Path) -> ChatSessionsStore {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(_) => return ChatSessionsStore::default(),
    };
    let text = String::from_utf8_lossy(&bytes);
    let text = text.trim_start_matches('\u{FEFF}');
    if text.trim().is_empty() {
        return ChatSessionsStore::default();
    }
    match serde_json::from_str::<ChatSessionsStore>(text) {
        Ok(store) => sanitize_store(store),
        Err(_) => {
            let bak = sibling_with_suffix(path, ".bak");
            let _ = fs::copy(path, &bak);
            let empty = ChatSessionsStore::default();
            let _ = write_store_atomic(path, &empty);
            empty
        }
    }
}

/// 제목을 공백 정리 후 최대 `max`자로 자른다.
fn clamp_chars(text: &str, max: usize) -> String {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(max).collect()
}

/// 세션 제목·메시지 수·ID를 정책에 맞게 보정한다.
pub(crate) fn normalize_session(mut session: ChatSession) -> ChatSession {
    session.id = session.id.trim().to_string();
    if session.id.is_empty() {
        session.id = format!("s_{}", now_millis());
    }
    let mut title = clamp_chars(&session.title, MAX_TITLE_CHARS);
    if title.is_empty() {
        if let Some(first) = session
            .messages
            .iter()
            .find(|m| m.role == "user" && !m.content.trim().is_empty())
        {
            title = clamp_chars(&first.content, AUTO_TITLE_CHARS);
        }
    }
    session.title = title;
    if session.messages.len() > MAX_MESSAGES_PER_SESSION {
        let excess = session.messages.len() - MAX_MESSAGES_PER_SESSION;
        session.messages.drain(..excess);
    }
    let now = now_secs();
    if session.created_at == 0 {
        session.created_at = now;
    }
    if session.updated_at == 0 {
        session.updated_at = session.created_at.max(now);
    }
    session
}

/// 정렬(updated_at 내림차순)·최대 20세션 FIFO·활성 세션 유효성을 보정한다.
pub(crate) fn sanitize_store(mut store: ChatSessionsStore) -> ChatSessionsStore {
    store.version = 1;
    // P15: 응답 전용 플래그는 로드/정규화 시 항상 초기화
    store.skipped_save_non_destructive = false;
    let mut seen: Vec<String> = Vec::new();
    store.sessions.retain(|s| {
        let id = s.id.trim().to_string();
        if id.is_empty() || seen.contains(&id) {
            return false;
        }
        seen.push(id);
        true
    });
    store.sessions = store
        .sessions
        .into_iter()
        .map(normalize_session)
        .collect();
    store
        .sessions
        .sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    store.sessions.truncate(MAX_SESSIONS);
    if let Some(active) = store.active_session_id.clone() {
        if !store.sessions.iter().any(|s| s.id == active) {
            store.active_session_id = store.sessions.first().map(|s| s.id.clone());
        }
    }
    store
}

/// 세션을 추가 또는 교체한다. (Pro 최대 20세션 FIFO)
pub(crate) fn upsert_session(
    mut store: ChatSessionsStore,
    session: ChatSession,
    set_active: bool,
) -> ChatSessionsStore {
    let session = normalize_session(session);
    let id = session.id.clone();
    store.sessions.retain(|s| s.id != id);
    store.sessions.push(session);
    if set_active {
        store.active_session_id = Some(id);
    }
    sanitize_store(store)
}

/// 세션을 삭제한다.
pub(crate) fn remove_session(mut store: ChatSessionsStore, session_id: &str) -> ChatSessionsStore {
    store.sessions.retain(|s| s.id != session_id);
    if store.active_session_id.as_deref() == Some(session_id) {
        store.active_session_id = None;
    }
    let mut store = sanitize_store(store);
    if store.active_session_id.is_none() {
        store.active_session_id = store.sessions.first().map(|s| s.id.clone());
    }
    store
}

/// 새 세션(기존에 없는 ID) 추가 시 최대 세션 수를 넘어 기존 세션이 FIFO로 삭제되는지 확인한다.
pub(crate) fn would_evict_existing(store: &ChatSessionsStore, session_id: &str) -> bool {
    let id = session_id.trim();
    let is_new = id.is_empty() || !store.sessions.iter().any(|s| s.id == id);
    is_new && store.sessions.len() >= MAX_SESSIONS
}

/// 비Pro 뷰: 최근 1세션만 반환한다. (원본 스토어는 변경하지 않음 — V30)
pub(crate) fn project_store(store: &ChatSessionsStore, is_pro: bool) -> ChatSessionsStore {
    if is_pro {
        return store.clone();
    }
    let latest = store.sessions.first().cloned();
    ChatSessionsStore {
        version: 1,
        active_session_id: latest.as_ref().map(|s| s.id.clone()),
        sessions: latest.into_iter().collect(),
        skipped_save_non_destructive: store.skipped_save_non_destructive,
    }
}

/// 대화 세션 목록 조회 (비Pro는 최근 1세션 뷰)
#[tauri::command]
pub fn list_chat_sessions(
    app: AppHandle,
    entitlement: State<'_, EntitlementState>,
) -> Result<ChatSessionsStore, String> {
    let path = sessions_path(&app)?;
    let _lock = CHAT_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let store = load_store_from(&path);
    Ok(project_store(&store, entitlement.is_pro()))
}

/// 대화 세션 저장 (`save_chat_history == false`면 디스크 쓰기 생략)
#[tauri::command]
pub fn save_chat_session(
    app: AppHandle,
    settings: State<'_, SettingsState>,
    entitlement: State<'_, EntitlementState>,
    session: ChatSession,
    set_active: Option<bool>,
) -> Result<ChatSessionsStore, String> {
    let path = sessions_path(&app)?;
    let pro = entitlement.is_pro();
    let _lock = CHAT_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let store = load_store_from(&path);
    let (updated, should_write) = plan_session_save(
        store,
        session,
        set_active.unwrap_or(true),
        pro,
        settings.ai_settings().save_chat_history,
    );
    if should_write {
        write_store_atomic(&path, &updated)?;
    }
    Ok(project_store(&updated, pro))
}

/// 세션 저장 계획: (갱신된 스토어, 디스크 쓰기 여부)를 돌려준다.
/// V30: 비Pro가 새 세션을 추가해 20세션 FIFO로 기존(Pro 시절) 세션이 밀려 삭제되는 것을 막고,
/// P15: 그 경우 `skipped_save_non_destructive = true`로 표시해 프론트가 안내 토스트를 띄우게 한다.
pub(crate) fn plan_session_save(
    store: ChatSessionsStore,
    session: ChatSession,
    set_active: bool,
    is_pro: bool,
    save_history: bool,
) -> (ChatSessionsStore, bool) {
    let would_evict = would_evict_existing(&store, &session.id);
    let mut updated = upsert_session(store, session, set_active);
    let skipped = save_history && !is_pro && would_evict;
    updated.skipped_save_non_destructive = skipped;
    (updated, save_history && !skipped)
}

/// 대화 세션 1건 삭제
#[tauri::command]
pub fn delete_chat_session(
    app: AppHandle,
    entitlement: State<'_, EntitlementState>,
    session_id: String,
) -> Result<ChatSessionsStore, String> {
    let path = sessions_path(&app)?;
    let _lock = CHAT_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let store = load_store_from(&path);
    let updated = remove_session(store, session_id.trim());
    write_store_atomic(&path, &updated)?;
    Ok(project_store(&updated, entitlement.is_pro()))
}

/// 모든 대화 세션 삭제 (빈 스토어로 원자적 덮어쓰기)
#[tauri::command]
pub fn clear_chat_sessions(app: AppHandle) -> Result<ChatSessionsStore, String> {
    let path = sessions_path(&app)?;
    let _lock = CHAT_IO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let empty = ChatSessionsStore::default();
    write_store_atomic(&path, &empty)?;
    Ok(empty)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wobble_test_sessions_{name}_{}", now_millis()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn msg(role: &str, content: &str) -> ChatMessageRecord {
        ChatMessageRecord {
            id: format!("m_{content}"),
            role: role.into(),
            content: content.into(),
            created_at: 1,
            ..Default::default()
        }
    }

    fn session(id: &str, updated_at: u64) -> ChatSession {
        ChatSession {
            id: id.into(),
            title: String::new(),
            created_at: 1,
            updated_at,
            messages: vec![msg("user", &format!("질문 {id}"))],
        }
    }

    #[test]
    fn atomic_write_and_load_round_trip() {
        let dir = temp_dir("roundtrip");
        let path = dir.join(CHAT_SESSIONS_FILE);
        // 파일이 없으면 빈 스토어
        assert_eq!(load_store_from(&path), ChatSessionsStore::default());

        let store = upsert_session(ChatSessionsStore::default(), session("a", 10), true);
        write_store_atomic(&path, &store).unwrap();
        assert!(!sibling_with_suffix(&path, ".tmp").exists());
        let loaded = load_store_from(&path);
        assert_eq!(loaded, store);
        assert_eq!(loaded.active_session_id.as_deref(), Some("a"));
        assert_eq!(loaded.sessions[0].title, "질문 a");

        // 덮어쓰기도 원자적으로 교체된다
        let store2 = upsert_session(loaded, session("b", 20), true);
        write_store_atomic(&path, &store2).unwrap();
        assert_eq!(load_store_from(&path).sessions.len(), 2);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupted_json_is_backed_up_and_reset_v34() {
        let dir = temp_dir("corrupt");
        let path = dir.join(CHAT_SESSIONS_FILE);
        fs::write(&path, b"{broken").unwrap();
        let loaded = load_store_from(&path);
        assert_eq!(loaded, ChatSessionsStore::default());
        let bak = sibling_with_suffix(&path, ".bak");
        assert_eq!(fs::read(&bak).unwrap(), b"{broken");
        // 원본은 유효한 빈 스토어로 교체되어 재시작 시에도 크래시 없이 로드된다
        let reparsed: ChatSessionsStore =
            serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(reparsed, ChatSessionsStore::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pro_fifo_20_sessions_and_60_message_trim() {
        let mut store = ChatSessionsStore::default();
        for i in 0..25u64 {
            store = upsert_session(store, session(&format!("s{i}"), 100 + i), true);
        }
        assert_eq!(store.sessions.len(), MAX_SESSIONS);
        // 가장 오래된 s0~s4는 FIFO로 제거되고 최신순 정렬
        assert_eq!(store.sessions[0].id, "s24");
        assert!(!store.sessions.iter().any(|s| s.id == "s4"));
        assert_eq!(store.active_session_id.as_deref(), Some("s24"));

        let mut long = session("long", 999);
        long.messages = (0..75).map(|i| msg("user", &format!("{i}"))).collect();
        long.title = "가".repeat(60);
        let norm = normalize_session(long);
        assert_eq!(norm.messages.len(), MAX_MESSAGES_PER_SESSION);
        assert_eq!(norm.messages[0].content, "15");
        assert_eq!(norm.title.chars().count(), MAX_TITLE_CHARS);
    }

    #[test]
    fn free_new_session_never_evicts_full_store_v30() {
        let mut store = ChatSessionsStore::default();
        for i in 0..MAX_SESSIONS as u64 {
            store = upsert_session(store, session(&format!("p{i}"), 10 + i), false);
        }
        assert_eq!(store.sessions.len(), MAX_SESSIONS);
        // 기존 세션 갱신은 축출 없음, 새 세션 추가는 축출 발생
        assert!(!would_evict_existing(&store, "p3"));
        assert!(would_evict_existing(&store, "free_new"));
        assert!(would_evict_existing(&store, ""));
        let mut small = ChatSessionsStore::default();
        small = upsert_session(small, session("a", 1), false);
        assert!(!would_evict_existing(&small, "b"));

        // P15: 비Pro 새 세션 → 디스크 쓰기 건너뜀 + skipped_save_non_destructive == true
        let (planned, should_write) =
            plan_session_save(store.clone(), session("free_new", 999), true, false, true);
        assert!(!should_write);
        assert!(planned.skipped_save_non_destructive);
        assert!(project_store(&planned, false).skipped_save_non_destructive);
        // 비Pro 기존 세션 갱신 / Pro 새 세션 / 히스토리 저장 꺼짐은 false
        let (p, w) = plan_session_save(store.clone(), session("p3", 999), true, false, true);
        assert!(w && !p.skipped_save_non_destructive);
        let (p, w) = plan_session_save(store.clone(), session("pro_new", 999), true, true, true);
        assert!(w && !p.skipped_save_non_destructive);
        assert_eq!(p.sessions.len(), MAX_SESSIONS);
        let (p, w) = plan_session_save(store, session("free_new", 999), true, false, false);
        assert!(!w && !p.skipped_save_non_destructive);
    }

    #[test]
    fn skipped_flag_is_never_persisted_p15() {
        let dir = std::env::temp_dir().join(format!("wobble_p15_{}", std::process::id()));
        let path = dir.join("chat_sessions.json");
        let mut store = upsert_session(ChatSessionsStore::default(), session("a", 1), true);
        store.skipped_save_non_destructive = true;
        write_store_atomic(&path, &store).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        assert!(raw.contains("\"skipped_save_non_destructive\": false"));
        assert!(!load_store_from(&path).skipped_save_non_destructive);
        // 구버전 파일(플래그 없음)도 기본값 false로 로드
        fs::write(&path, r#"{"version":1,"active_session_id":null,"sessions":[]}"#).unwrap();
        assert!(!load_store_from(&path).skipped_save_non_destructive);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn free_projection_keeps_disk_original_v30() {
        let mut store = ChatSessionsStore::default();
        for i in 0..3u64 {
            store = upsert_session(store, session(&format!("s{i}"), 10 + i), false);
        }
        let original = store.clone();
        let free_view = project_store(&store, false);
        assert_eq!(free_view.sessions.len(), 1);
        assert_eq!(free_view.sessions[0].id, "s2");
        assert_eq!(free_view.active_session_id.as_deref(), Some("s2"));
        // 원본은 변경되지 않음
        assert_eq!(store, original);
        assert_eq!(project_store(&store, true).sessions.len(), 3);

        let removed = remove_session(store, "s2");
        assert_eq!(removed.sessions.len(), 2);
        assert_eq!(removed.active_session_id.as_deref(), Some("s1"));
    }
}
