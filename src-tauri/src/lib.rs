mod ai;
mod app_context;
mod app_icon;
mod chat_sessions;
mod clipboard_util;
mod dpapi;
mod error_i18n;
mod ed25519;
mod fullscreen;
mod images;
mod knowledge_index;
mod license;
mod local_ocr;
mod mcp;
mod mouse;
/// `main.rs`의 `--extract-office` 격리 추출 분기에서 호출하므로 공개한다. (v0.7 F47)
pub mod office_doc;
mod overlay;
mod pet;
mod pomodoro;
mod preset;
mod ripple;
mod screen_capture;
mod settings;
mod shake;
mod single_instance;
mod spotlight;
mod system_cursor;
mod tray;
mod voice;
mod wobble_pack;

use std::sync::Mutex;

use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

struct InstanceGuardState(Mutex<Option<single_instance::SingleInstanceGuard>>);

/// 현재 등록된 펫 AI 말풍선 전역 단축키 (동적 재등록·해제용)
static REGISTERED_BUBBLE_SHORTCUT: Mutex<Option<String>> = Mutex::new(None);
/// 현재 등록된 고스트 모드 전역 단축키 (동적 재등록·해제용)
static REGISTERED_GHOST_SHORTCUT: Mutex<Option<String>> = Mutex::new(None);
/// 현재 등록된 전역 클립보드 AX 단축키 (동적 재등록·해제용)
static REGISTERED_QUICK_CLIPBOARD_SHORTCUT: Mutex<Option<String>> = Mutex::new(None);
/// v0.6 F44: 현재 등록된 전역 음성 입력 단축키 (Pro 전용, 동적 재등록·해제용)
static REGISTERED_VOICE_SHORTCUT: Mutex<Option<String>> = Mutex::new(None);
/// v0.7 F51: 현재 등록된 워크플로우 전역 단축키 목록 (Pro 전용, 동적 재등록·해제용)
static REGISTERED_WORKFLOW_SHORTCUTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// `quick-clipboard-ax` 이벤트 페이로드 (N3: 리스너 등록 전 유실 대비 id 포함)
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct QuickClipboardAxPayload {
    /// 단조 증가 이벤트 id (프론트 dedup 키)
    pub id: u64,
    /// 발생 시각 (UNIX ms) — 오래된 버퍼 재실행 방지
    pub created_at_ms: u64,
    pub text: String,
    pub action: String,
    pub is_empty: bool,
}

/// N3: 최초 부팅 직후 말풍선 리스너가 아직 없을 때 첫 이벤트가 유실되지 않도록 마지막 1건을 보관한다.
#[derive(Default)]
pub struct PendingQuickClipboardAx(Mutex<Option<QuickClipboardAxPayload>>);

impl PendingQuickClipboardAx {
    /// 새 페이로드로 슬롯을 덮어쓴다. (1슬롯 — 최신 1건만 유지)
    fn store(&self, payload: QuickClipboardAxPayload) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(payload);
    }

    /// 보관된 페이로드를 1회 소비한다. (이후 None)
    fn take(&self) -> Option<QuickClipboardAxPayload> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// 1회 소비하되 `max_age_ms`보다 오래된 페이로드는 버린다. (창 재로드 시 오래된 단축키 재실행 방지)
    fn take_fresh(&self, now_ms: u64, max_age_ms: u64) -> Option<QuickClipboardAxPayload> {
        self.take()
            .filter(|p| now_ms.saturating_sub(p.created_at_ms) <= max_age_ms)
    }
}

/// 버퍼 페이로드 유효 시간 (말풍선 창 최초 로드 대기 상한)
const QUICK_CLIPBOARD_AX_MAX_AGE_MS: u64 = 15_000;

fn now_unix_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// v0.6 F44: `quick-voice-input` 이벤트 페이로드 (Pro 전역 음성 단축키 발동)
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct QuickVoiceInputPayload {
    /// 단조 증가 dedup 키
    pub id: u64,
    /// 발생 시각 (UNIX ms, 15초 TTL)
    pub created_at_ms: u64,
}

/// v0.6 F44: 말풍선 리스너 등록 전 음성 단축키 이벤트 유실 방지용 1슬롯 버퍼 (`PendingQuickClipboardAx`와 동일 구조)
#[derive(Default)]
pub struct PendingQuickVoiceInput(Mutex<Option<QuickVoiceInputPayload>>);

impl PendingQuickVoiceInput {
    /// 새 페이로드로 슬롯을 덮어쓴다. (1슬롯)
    fn store(&self, payload: QuickVoiceInputPayload) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(payload);
    }

    /// 1회 소비하되 `max_age_ms`보다 오래된 페이로드는 버린다.
    fn take_fresh(&self, now_ms: u64, max_age_ms: u64) -> Option<QuickVoiceInputPayload> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .filter(|p| now_ms.saturating_sub(p.created_at_ms) <= max_age_ms)
    }
}

/// 음성 단축키 버퍼 유효 시간 (15초)
const QUICK_VOICE_INPUT_MAX_AGE_MS: u64 = 15_000;
/// 음성 단축키 이벤트 id 발급기
static QUICK_VOICE_INPUT_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 리스너 등록 직후 1회 호출: 아직 소비되지 않은 음성 단축키 페이로드를 꺼낸다. (F44)
#[tauri::command]
fn take_pending_quick_voice_input(
    pending: tauri::State<'_, PendingQuickVoiceInput>,
) -> Option<QuickVoiceInputPayload> {
    pending.take_fresh(now_unix_ms(), QUICK_VOICE_INPUT_MAX_AGE_MS)
}

/// 음성 단축키 발동 처리: 말풍선을 열고 `quick-voice-input` 이벤트로 녹음 시작을 요청한다.
/// (마이크는 프론트가 사용자 단축키 입력 직후에만 활성화 — 상시 감시 없음, V38)
fn handle_quick_voice(handle: &tauri::AppHandle) {
    let is_pro = handle
        .try_state::<license::EntitlementState>()
        .map(|e| e.is_pro())
        .unwrap_or(false);
    if !is_pro {
        return;
    }
    let _ = pet::show_bubble_window(handle);
    let payload = QuickVoiceInputPayload {
        id: QUICK_VOICE_INPUT_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1,
        created_at_ms: now_unix_ms(),
    };
    if let Some(pending) = handle.try_state::<PendingQuickVoiceInput>() {
        pending.store(payload.clone());
    }
    let _ = handle.emit_to("pet-bubble", "quick-voice-input", payload);
}

/// `AiSettings.voice.voice_shortcut` 기반으로 전역 음성 입력 단축키를 등록하거나 해제한다. (Pro 전용 — 비Pro는 ""로 호출)
pub fn register_voice_shortcut(app: &tauri::AppHandle, shortcut: &str) -> Result<(), String> {
    let trimmed = shortcut.trim();
    if settings::is_reserved_global_shortcut(trimmed) {
        return Err("E19:SHORTCUT_RESERVED".into());
    }
    let manager = app.global_shortcut();
    if let Some(previous) = REGISTERED_VOICE_SHORTCUT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    {
        let _ = manager.unregister(previous.as_str());
    }
    if trimmed.is_empty() {
        return Ok(());
    }
    manager
        .on_shortcut(trimmed, move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    handle_quick_voice(&handle);
                });
            }
        })
        .map_err(|e| e.to_string())?;
    *REGISTERED_VOICE_SHORTCUT
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(trimmed.to_string());
    Ok(())
}

/// v0.7 F51: `workflow-trigger` 이벤트 페이로드 (단축키/예약 트리거)
#[derive(Debug, Clone, serde::Serialize, PartialEq)]
pub struct WorkflowTriggerPayload {
    /// 단조 증가 dedup 키
    pub id: u64,
    /// 발생 시각 (UNIX ms, 15초 TTL)
    pub created_at_ms: u64,
    pub workflow_id: String,
    /// "shortcut" | "schedule"
    pub source: String,
}

/// v0.7 F51: 말풍선 리스너 등록 전 워크플로우 트리거 유실 방지용 1슬롯 버퍼
#[derive(Default)]
pub struct PendingWorkflowTrigger(Mutex<Option<WorkflowTriggerPayload>>);

impl PendingWorkflowTrigger {
    /// 새 페이로드로 슬롯을 덮어쓴다. (1슬롯)
    fn store(&self, payload: WorkflowTriggerPayload) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(payload);
    }

    /// 1회 소비하되 `max_age_ms`보다 오래된 페이로드는 버린다.
    fn take_fresh(&self, now_ms: u64, max_age_ms: u64) -> Option<WorkflowTriggerPayload> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .filter(|p| now_ms.saturating_sub(p.created_at_ms) <= max_age_ms)
    }
}

/// 워크플로우 트리거 버퍼 유효 시간 (15초)
const WORKFLOW_TRIGGER_MAX_AGE_MS: u64 = 15_000;
/// 워크플로우 트리거 이벤트 id 발급기
static WORKFLOW_TRIGGER_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 리스너 등록 직후 1회 호출: 아직 소비되지 않은 워크플로우 트리거를 꺼낸다. (F51)
#[tauri::command]
fn take_pending_workflow_trigger(
    pending: tauri::State<'_, PendingWorkflowTrigger>,
) -> Option<WorkflowTriggerPayload> {
    pending.take_fresh(now_unix_ms(), WORKFLOW_TRIGGER_MAX_AGE_MS)
}

/// 워크플로우 트리거 발동: 말풍선을 열고 `workflow-trigger` 이벤트로 실행을 요청한다. (Pro 전용)
/// 실제 단계 실행(원격 시크릿 보류 알림·`mcp_tool` HIL 승인 카드)은 프론트 러너가 담당한다.
pub(crate) fn emit_workflow_trigger(handle: &tauri::AppHandle, workflow_id: &str, source: &str) {
    let is_pro = handle
        .try_state::<license::EntitlementState>()
        .map(|e| e.is_pro())
        .unwrap_or(false);
    if !is_pro {
        return;
    }
    let _ = pet::show_bubble_window(handle);
    let payload = WorkflowTriggerPayload {
        id: WORKFLOW_TRIGGER_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1,
        created_at_ms: now_unix_ms(),
        workflow_id: workflow_id.to_string(),
        source: source.to_string(),
    };
    if let Some(pending) = handle.try_state::<PendingWorkflowTrigger>() {
        pending.store(payload.clone());
    }
    let _ = handle.emit_to("pet-bubble", "workflow-trigger", payload);
}

/// v0.7 F51: 워크플로우 전역 단축키 목록을 일괄 재등록한다. (이전 목록 해제 → 새 목록 등록)
/// 중간 실패 시 이번 호출에서 등록한 단축키를 모두 해제하고 오류를 반환한다. (호출자가 N5 롤백)
pub fn register_workflow_shortcuts(
    app: &tauri::AppHandle,
    list: &[(String, String)],
) -> Result<(), String> {
    if list.iter().any(|(_, k)| settings::is_reserved_global_shortcut(k.trim())) {
        return Err("E19:SHORTCUT_RESERVED".into());
    }
    let manager = app.global_shortcut();
    let mut registered = REGISTERED_WORKFLOW_SHORTCUTS
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    for previous in registered.drain(..) {
        let _ = manager.unregister(previous.as_str());
    }
    for (workflow_id, key) in list {
        let trimmed = key.trim().to_string();
        if trimmed.is_empty() {
            continue;
        }
        let id = workflow_id.clone();
        let result = manager.on_shortcut(trimmed.as_str(), move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let handle = app.clone();
                let id = id.clone();
                let _ = app.run_on_main_thread(move || {
                    emit_workflow_trigger(&handle, &id, "shortcut");
                });
            }
        });
        if let Err(e) = result {
            for done in registered.drain(..) {
                let _ = manager.unregister(done.as_str());
            }
            return Err(e.to_string());
        }
        registered.push(trimmed);
    }
    Ok(())
}

/// 현재 설정·엔타이틀먼트 기준으로 워크플로우 단축키를 재투영한다. (비Pro는 전부 해제 — V30)
fn reproject_workflow_shortcuts(app: &tauri::AppHandle) {
    let is_pro = app
        .try_state::<license::EntitlementState>()
        .map(|e| e.is_pro())
        .unwrap_or(false);
    let Some(state) = app.try_state::<settings::SettingsState>() else {
        return;
    };
    let list = settings::effective_workflow_shortcuts(&state.ai_settings(), is_pro);
    if let Err(e) = register_workflow_shortcuts(app, &list) {
        eprintln!("워크플로우 단축키 등록 실패: {e}");
    }
}

/// 클립보드 AX 이벤트 id 발급기
static QUICK_CLIPBOARD_AX_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// 리스너 등록 직후 1회 호출: 아직 소비되지 않은 클립보드 AX 페이로드를 꺼낸다. (N3)
#[tauri::command]
fn take_pending_quick_clipboard_ax(
    pending: tauri::State<'_, PendingQuickClipboardAx>,
) -> Option<QuickClipboardAxPayload> {
    pending.take_fresh(now_unix_ms(), QUICK_CLIPBOARD_AX_MAX_AGE_MS)
}

/// 클립보드 AX 단축키 발동 처리: 말풍선을 열고 클립보드 내용을 `quick-clipboard-ax` 이벤트로 전달한다. (F41)
fn handle_quick_clipboard(handle: &tauri::AppHandle) {
    let _ = pet::show_bubble_window(handle);
    let clip = clipboard_util::read_clipboard_text().unwrap_or_default();
    let is_empty = clip.trim().is_empty();
    let is_pro = handle
        .try_state::<license::EntitlementState>()
        .map(|e| e.is_pro())
        .unwrap_or(false);
    let raw_action = handle
        .try_state::<settings::SettingsState>()
        .map(|s| s.ai_settings().quick_clipboard_action)
        .unwrap_or_else(|| "attach".to_string());
    // 비Pro는 즉시 실행 모드를 저장값과 무관하게 "attach"로 투영 (V30)
    let action = if is_pro { raw_action } else { "attach".to_string() };
    let payload = QuickClipboardAxPayload {
        id: QUICK_CLIPBOARD_AX_SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1,
        created_at_ms: now_unix_ms(),
        text: clip,
        action,
        is_empty,
    };
    // N3: 리스너가 아직 등록되지 않았을 수 있으므로 버퍼에도 저장 (프론트가 id로 중복 실행 방지)
    if let Some(pending) = handle.try_state::<PendingQuickClipboardAx>() {
        pending.store(payload.clone());
    }
    let _ = handle.emit_to("pet-bubble", "quick-clipboard-ax", payload);
}

/// `AiSettings.quick_clipboard_shortcut` 기반으로 전역 클립보드 AX 단축키를 등록하거나 해제한다.
pub fn register_quick_clipboard_shortcut(
    app: &tauri::AppHandle,
    shortcut: &str,
) -> Result<(), String> {
    let trimmed = shortcut.trim();
    if settings::is_reserved_global_shortcut(trimmed) {
        return Err("E19:SHORTCUT_RESERVED".into());
    }
    let manager = app.global_shortcut();
    if let Some(previous) = REGISTERED_QUICK_CLIPBOARD_SHORTCUT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    {
        let _ = manager.unregister(previous.as_str());
    }
    if trimmed.is_empty() {
        return Ok(());
    }
    manager
        .on_shortcut(trimmed, move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    handle_quick_clipboard(&handle);
                });
            }
        })
        .map_err(|e| e.to_string())?;
    *REGISTERED_QUICK_CLIPBOARD_SHORTCUT
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(trimmed.to_string());
    Ok(())
}

/// `AiSettings.ghost_shortcut` 기반으로 고스트 모드 전역 단축키를 등록하거나 해제한다.
pub fn register_ghost_shortcut(app: &tauri::AppHandle, shortcut: &str) -> Result<(), String> {
    let trimmed = shortcut.trim();
    if settings::is_reserved_global_shortcut(trimmed) {
        return Err("E19:SHORTCUT_RESERVED".into());
    }
    let manager = app.global_shortcut();
    if let Some(previous) = REGISTERED_GHOST_SHORTCUT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    {
        let _ = manager.unregister(previous.as_str());
    }
    if trimmed.is_empty() {
        return Ok(());
    }
    manager
        .on_shortcut(trimmed, move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let _ = pet::toggle_ghost_mode(handle);
                });
            }
        })
        .map_err(|e| e.to_string())?;
    *REGISTERED_GHOST_SHORTCUT
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(trimmed.to_string());
    Ok(())
}

/// `AiSettings.bubble_shortcut` 기반으로 펫 AI 말풍선 전역 단축키를 등록하거나 해제한다.
pub fn register_bubble_shortcut(app: &tauri::AppHandle, shortcut: &str) -> Result<(), String> {
    let trimmed = shortcut.trim();
    if settings::is_reserved_global_shortcut(trimmed) {
        return Err("E19:SHORTCUT_RESERVED".into());
    }
    let manager = app.global_shortcut();
    if let Some(previous) = REGISTERED_BUBBLE_SHORTCUT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    {
        let _ = manager.unregister(previous.as_str());
    }
    if trimmed.is_empty() {
        return Ok(());
    }
    manager
        .on_shortcut(trimmed, move |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || {
                    let _ = pet::toggle_pet_bubble(handle);
                });
            }
        })
        .map_err(|e| e.to_string())?;
    *REGISTERED_BUBBLE_SHORTCUT
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(trimmed.to_string());
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // 이미 실행 중이면 기존 인스턴스의 설정 창을 깨우고 즉시 종료 (단일 인스턴스 보장)
    let Some(guard) = single_instance::acquire() else {
        return;
    };
    let guard_state = InstanceGuardState(Mutex::new(Some(guard)));

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .manage(guard_state)
        .manage(PendingQuickClipboardAx::default())
        .manage(PendingQuickVoiceInput::default())
        .manage(PendingWorkflowTrigger::default())
        .invoke_handler(tauri::generate_handler![
            take_pending_quick_clipboard_ax,
            take_pending_quick_voice_input,
            take_pending_workflow_trigger,
            settings::get_settings,
            settings::get_runtime_settings,
            settings::save_settings,
            settings::get_pet_settings,
            settings::get_runtime_pet_settings,
            settings::save_pet_settings,
            settings::get_ai_settings,
            settings::save_ai_settings,
            settings::take_first_run_banner,
            settings::get_language,
            settings::set_language,
            settings::get_third_party_notices,
            settings::get_todos,
            settings::save_todos,
            settings::get_usage_stats,
            settings::get_app_version,
            license::get_entitlement,
            license::start_trial,
            license::activate_license,
            license::deactivate_license,
            images::save_cursor_image,
            images::save_pet_image,
            app_icon::get_app_icon,
            app_icon::set_app_icon,
            preset::export_preset,
            preset::import_preset,
            ai::ask_pet_ai,
            ai::ask_pet_ai_stream,
            ai::cancel_pet_ai,
            ai::test_webhook,
            ai::read_attachment_file,
            ai::open_local_source,
            chat_sessions::list_chat_sessions,
            chat_sessions::save_chat_session,
            chat_sessions::delete_chat_session,
            chat_sessions::clear_chat_sessions,
            chat_sessions::export_chat_session,
            chat_sessions::export_all_chat_sessions,
            office_doc::reindex_knowledge_folders,
            office_doc::get_knowledge_index_summary,
            knowledge_index::get_knowledge_index_status,
            knowledge_index::pause_knowledge_indexing,
            knowledge_index::search_knowledge_index,
            app_context::detect_foreground_app_context,
            local_ocr::check_local_ocr_languages,
            local_ocr::run_local_ocr_on_file,
            wobble_pack::export_wobble_pack,
            wobble_pack::preview_wobble_pack,
            wobble_pack::apply_wobble_pack_import,
            mcp::test_mcp_server,
            mcp::restart_mcp_server,
            mcp::respond_mcp_tool_approval,
            mcp::respond_mcp_tool_secret_decision,
            mcp::respond_mcp_batch_approval,
            mcp::list_mcp_session_allows,
            mcp::revoke_mcp_session_allow,
            mcp::preview_claude_desktop_config,
            mcp::execute_mcp_tool_direct,
            voice::transcribe_voice_audio,
            ai::test_ai_connection,
            ai::list_ai_models,
            ai::append_note_to_file,
            ai::get_note_preview_data,
            ai::open_note_location,
            ai::extract_action_items,
            ai::send_note_to_webhook,
            pomodoro::get_pomodoro_state,
            pomodoro::start_pomodoro,
            pomodoro::pause_pomodoro,
            pomodoro::reset_pomodoro,
            pet::set_pet_mood,
            pet::show_pet_bubble,
            pet::hide_pet_bubble,
            pet::toggle_pet_bubble,
            pet::set_pet_bubble_pinned,
            pet::set_pet_bubble_size,
            pet::set_pet_bubble_side_panel,
            pet::get_ghost_mode,
            pet::set_ghost_mode,
            pet::toggle_ghost_mode,
            pet::read_dropped_file_for_pet,
            clipboard_util::get_clipboard_text,
            clipboard_util::set_clipboard_text,
            screen_capture::capture_screen,
            screen_capture::list_capture_targets,
            screen_capture::capture_target,
            screen_capture::open_region_selector,
            screen_capture::finish_region_selection,
            screen_capture::finish_window_selection,
            screen_capture::hit_test_window,
            screen_capture::cancel_region_selection,
            tray::toggle_pause,
            tray::open_settings_window,
            spotlight::toggle_spotlight
        ])
        .setup(|app| {
            // macOS: Dock 아이콘 없이 메뉴 바에만 상주
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // 저장된 설정·언어·엔타이틀먼트를 불러와 전역 상태로 등록 (창/오버레이 초기화보다 먼저)
            let loaded = settings::load(app.handle());
            let pet_loaded = settings::load_pet(app.handle());
            let ai_loaded = settings::load_ai(app.handle());
            let lang_loaded = settings::load_language(app.handle());
            let todos_loaded = settings::load_todos(app.handle());
            let usage_stats_loaded = settings::load_usage_stats(app.handle());
            let first_run = settings::is_first_run(app.handle());
            let work_min = pet_loaded.pomodoro_work_min;
            let bubble_shortcut = ai_loaded.bubble_shortcut.clone();
            let ghost_shortcut = ai_loaded.ghost_shortcut.clone();
            let quick_clipboard_shortcut = ai_loaded.quick_clipboard_shortcut.clone();
            let voice_shortcut_saved = ai_loaded.voice.voice_shortcut.clone();
            let settings_state = settings::SettingsState::new(
                loaded,
                pet_loaded,
                ai_loaded,
                lang_loaded,
                todos_loaded,
                usage_stats_loaded,
            );
            let initial_lang = settings_state.language_info().resolved;
            app.manage(settings_state);
            app.manage(pomodoro::PomodoroState::new(work_min));
            app.manage(settings::FirstRunBannerState::new(first_run));
            app.manage(license::EntitlementState::load(app.handle()));

            // 설정 상태 등록 후 창 생성 (창의 첫 invoke가 상태 등록보다 먼저 도착하지 않도록)
            for window_config in app.config().app.windows.clone() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), &window_config)?.build()?;
            }
            if let Some(window) = app.get_webview_window("settings") {
                let title = if initial_lang == "ko" {
                    "Wobble 설정"
                } else {
                    "Wobble Settings"
                };
                let _ = window.set_title(title);
            }

            // 실제 커서 숨김 잔여 상태 정리 및 패닉 시 복원 훅 등록 (오버레이 스레드 시작 전)
            system_cursor::init();
            // 오버레이 창 클릭 통과 설정 및 커서 추적 스레드 시작
            overlay::init(app.handle())?;
            // 데스크톱 펫 창 클릭 통과 설정 및 이동 스레드 시작
            pet::init(app.handle())?;
            // 포모도로 타이머 스레드 시작
            pomodoro::init(app.handle());
            // 펫 AI 말풍선 전역 단축키 등록 (빈 문자열이면 비활성화)
            if let Err(e) = register_bubble_shortcut(app.handle(), &bubble_shortcut) {
                eprintln!("펫 AI 말풍선 단축키({bubble_shortcut}) 등록 실패: {e}");
            }
            // 고스트 모드 전역 단축키 등록
            if let Err(e) = register_ghost_shortcut(app.handle(), &ghost_shortcut) {
                eprintln!("고스트 모드 단축키({ghost_shortcut}) 등록 실패: {e}");
            }
            // 전역 클립보드 AX 단축키 등록 (F41, 빈 문자열이면 비활성화)
            if let Err(e) =
                register_quick_clipboard_shortcut(app.handle(), &quick_clipboard_shortcut)
            {
                eprintln!("클립보드 AX 단축키({quick_clipboard_shortcut}) 등록 실패: {e}");
            }
            // v0.6 F44: 전역 음성 입력 단축키 등록 (Pro 전용 — 비Pro는 해제 상태로 투영, V30)
            let voice_shortcut = if app.state::<license::EntitlementState>().is_pro() {
                voice_shortcut_saved
            } else {
                String::new()
            };
            if let Err(e) = register_voice_shortcut(app.handle(), &voice_shortcut) {
                eprintln!("음성 입력 단축키({voice_shortcut}) 등록 실패: {e}");
            }
            // 엔타이틀먼트 변경(체험 시작·활성화·해제) 시 음성 단축키를 Pro 여부에 맞춰 재투영 (V30)
            {
                use tauri::Listener;
                let handle = app.handle().clone();
                app.listen_any("entitlement-changed", move |_| {
                    let h = handle.clone();
                    let _ = handle.run_on_main_thread(move || {
                        let is_pro = h.state::<license::EntitlementState>().is_pro();
                        let saved = h.state::<settings::SettingsState>().ai_settings().voice.voice_shortcut;
                        let target = if is_pro { saved } else { String::new() };
                        if let Err(e) = register_voice_shortcut(&h, &target) {
                            eprintln!("음성 입력 단축키({target}) 재등록 실패: {e}");
                        }
                        // v0.7 F51: 워크플로우 단축키도 Pro 여부에 맞춰 재투영 (V30)
                        reproject_workflow_shortcuts(&h);
                        // v0.7 F47: 지식 폴더 색인 대상 재구성 (Pro 전환/해제)
                        knowledge_index::request_reconfigure();
                    });
                });
                // v0.7 F47: AI 설정(지식 폴더·OCR 옵션) 변경 시 색인 대상 재구성
                app.listen_any("ai-settings-changed", move |_| {
                    knowledge_index::request_reconfigure();
                });
            }
            // v0.7 F51: 워크플로우 전역 단축키 초기 등록 (Pro 전용)
            reproject_workflow_shortcuts(app.handle());
            // v0.7 F47: 백그라운드 지식 역색인 워커 시작 (스트림 직렬화 큐 밖 전용 스레드)
            knowledge_index::init(app.handle());
            // 스포트라이트 단축키 등록 및 추적 스레드 시작
            spotlight::init(app.handle())?;
            // 클릭 물결 효과 감지 스레드 시작
            ripple::init(app.handle())?;
            // 시스템 트레이 등록
            tray::init(app.handle())?;
            // 단일 인스턴스 깨우기 신호 대기 스레드 시작
            if let Some(guard_state) = app.try_state::<InstanceGuardState>() {
                if let Some(guard) = guard_state
                    .0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_mut()
                {
                    guard.start_listener(app.handle().clone());
                }
            }
            // 첫 실행이면 설정 창을 1회 열고 곧바로 완료 상태를 저장 (배너를 닫지 않고 창을 닫아도 재실행 시 열리지 않음)
            if first_run {
                tray::show_settings(app.handle());
                if let Err(e) = settings::mark_first_run_done(app.handle()) {
                    eprintln!("첫 실행 상태 저장 실패: {e}");
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // 설정 창을 닫으면 앱을 끄지 않고 숨김 처리 (트레이에서 다시 열 수 있음)
            if window.label() == "settings" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    let _ = window.emit("settings-hidden", ());
                    let _ = window.hide();
                }
            } else if window.label() == "pet-bubble" {
                // 말풍선 창은 고정(pin) 상태가 아닐 때만 포커스를 잃으면 자동으로 숨긴다
                if let WindowEvent::Focused(false) = event {
                    if !pet::is_bubble_pinned() {
                        let _ = window.hide();
                    }
                } else if let WindowEvent::Moved(pos) = event {
                    // 고정된 상태에서 사용자가 직접 말풍선을 옮길 때만 펫이 그 아래로 달려가 앉는다
                    if !pet::is_bubble_follow_suppressed() && window.is_visible().unwrap_or(false) {
                        pet::emit_bubble_tail_offset(window.app_handle());
                        if pet::is_bubble_pinned() {
                            if let Ok(size) = window.outer_size() {
                                let center_x = pos.x as f64 + (size.width as f64 / 2.0);
                                let bottom_y = (pos.y + size.height as i32) as f64;
                                pet::follow_bubble_to(center_x, bottom_y);
                            }
                        }
                    }
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // 앱 종료 시 숨겨 둔 실제 커서·스포트라이트 단축키·단일 인스턴스 핸들을 반드시 정리
            if let tauri::RunEvent::Exit = event {
                // v0.6 F43: 실행 중인 MCP 자식 프로세스를 모두 kill + wait (고아 프로세스 0건)
                mcp::shutdown_all();
                // v0.7 F47: 지식 역색인 워커·폴더 감시 정지
                knowledge_index::shutdown();
                system_cursor::restore();
                spotlight::cleanup(app);
                if let Some(guard_state) = app.try_state::<InstanceGuardState>() {
                    if let Some(mut guard) = guard_state
                        .0
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .take()
                    {
                        guard.shutdown();
                    }
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_quick_clipboard_ax_is_consumed_once_n3() {
        let pending = PendingQuickClipboardAx::default();
        assert_eq!(pending.take(), None);
        let first = QuickClipboardAxPayload {
            id: 1,
            created_at_ms: 1_000,
            text: "first".into(),
            action: "attach".into(),
            is_empty: false,
        };
        pending.store(first.clone());
        // 1회 소비 → 이후 None
        assert_eq!(pending.take(), Some(first));
        assert_eq!(pending.take(), None);
        // 1슬롯: 연속 저장 시 최신 1건만 유지
        let second = QuickClipboardAxPayload { id: 2, created_at_ms: 2_000, text: "second".into(), action: "attach".into(), is_empty: false };
        let third = QuickClipboardAxPayload { id: 3, created_at_ms: 3_000, text: "third".into(), action: "summarize".into(), is_empty: false };
        pending.store(second);
        pending.store(third.clone());
        assert_eq!(pending.take(), Some(third.clone()));
        assert_eq!(pending.take(), None);
        // 유효 시간 내 소비는 성공, 이후 None
        pending.store(third.clone());
        assert_eq!(pending.take_fresh(3_000 + QUICK_CLIPBOARD_AX_MAX_AGE_MS, QUICK_CLIPBOARD_AX_MAX_AGE_MS), Some(third.clone()));
        assert_eq!(pending.take_fresh(3_000, QUICK_CLIPBOARD_AX_MAX_AGE_MS), None);
        // 오래된 페이로드는 버려지고 슬롯도 비워진다
        pending.store(third);
        assert_eq!(pending.take_fresh(3_001 + QUICK_CLIPBOARD_AX_MAX_AGE_MS, QUICK_CLIPBOARD_AX_MAX_AGE_MS), None);
        assert_eq!(pending.take(), None);
    }

    #[test]
    fn pending_quick_voice_input_one_slot_ttl_v38() {
        let pending = PendingQuickVoiceInput::default();
        assert_eq!(pending.take_fresh(0, QUICK_VOICE_INPUT_MAX_AGE_MS), None);
        let a = QuickVoiceInputPayload { id: 1, created_at_ms: 1_000 };
        let b = QuickVoiceInputPayload { id: 2, created_at_ms: 2_000 };
        // 1슬롯: 최신 1건만 유지, 1회 소비 후 None
        pending.store(a);
        pending.store(b.clone());
        assert_eq!(pending.take_fresh(2_000 + QUICK_VOICE_INPUT_MAX_AGE_MS, QUICK_VOICE_INPUT_MAX_AGE_MS), Some(b.clone()));
        assert_eq!(pending.take_fresh(2_000, QUICK_VOICE_INPUT_MAX_AGE_MS), None);
        // 15초 TTL 만료 시 버려지고 슬롯도 비워진다
        pending.store(b);
        assert_eq!(pending.take_fresh(2_001 + QUICK_VOICE_INPUT_MAX_AGE_MS, QUICK_VOICE_INPUT_MAX_AGE_MS), None);
        assert_eq!(pending.take_fresh(2_000, QUICK_VOICE_INPUT_MAX_AGE_MS), None);
        assert_eq!(QUICK_VOICE_INPUT_MAX_AGE_MS, 15_000);
    }
}
