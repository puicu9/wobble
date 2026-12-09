mod ai;
mod app_icon;
mod clipboard_util;
mod dpapi;
mod ed25519;
mod fullscreen;
mod images;
mod license;
mod mouse;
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

use std::sync::Mutex;

use tauri::{Emitter, Manager, WindowEvent};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

struct InstanceGuardState(Mutex<Option<single_instance::SingleInstanceGuard>>);

/// 현재 등록된 펫 AI 말풍선 전역 단축키 (동적 재등록·해제용)
static REGISTERED_BUBBLE_SHORTCUT: Mutex<Option<String>> = Mutex::new(None);
/// 현재 등록된 고스트 모드 전역 단축키 (동적 재등록·해제용)
static REGISTERED_GHOST_SHORTCUT: Mutex<Option<String>> = Mutex::new(None);

/// `AiSettings.ghost_shortcut` 기반으로 고스트 모드 전역 단축키를 등록하거나 해제한다.
pub fn register_ghost_shortcut(app: &tauri::AppHandle, shortcut: &str) -> Result<(), String> {
    let trimmed = shortcut.trim();
    if settings::is_reserved_spotlight_shortcut(trimmed) {
        return Err("단독 Esc 키는 단축키로 지정할 수 없습니다.".into());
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
    if settings::is_reserved_spotlight_shortcut(trimmed) {
        return Err("단독 Esc 키는 단축키로 지정할 수 없습니다.".into());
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
        .invoke_handler(tauri::generate_handler![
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
