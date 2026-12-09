//! 스포트라이트: 단축키로 켜고 끄며, 켜진 동안 커서 주변만 밝고 나머지 화면은 어둡게 한다.
//! 커서가 있는 모니터 전체를 덮는 투명·클릭 통과 창을 띄우고 커서 좌표만 이벤트로 보낸다.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::mouse;
use crate::settings::SettingsState;

const SPOTLIGHT_LABEL: &str = "spotlight";
/// 스포트라이트를 끄기 위해 활성 중에만 동적 등록하는 Esc 단축키
const ESCAPE_SHORTCUT: &str = "Escape";
/// 켜진 동안 커서 추적 주기 (약 60Hz)
const FOLLOW_INTERVAL: Duration = Duration::from_millis(16);
/// 꺼진 동안 상태 확인 주기
const IDLE_INTERVAL: Duration = Duration::from_millis(100);
/// 사라지는 애니메이션 시간 (spotlight.css transition과 맞춤)
const FADE_OUT: Duration = Duration::from_millis(200);

/// 스포트라이트 켜짐 여부 (단축키로 전환)
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// 실제 등록에 성공한 단축키 (실패 시 None)
static REGISTERED: Mutex<Option<String>> = Mutex::new(None);
/// 동적 Esc 전역 단축키가 현재 OS에 등록되어 있는지 여부
static ESC_REGISTERED: AtomicBool = AtomicBool::new(false);
/// 전역 Esc 등록 실패 시 GetAsyncKeyState 에지 감지 폴백 사용 여부
static ESC_FALLBACK: AtomicBool = AtomicBool::new(false);
/// 메인 스레드 Esc 등록/해제 직렬화 락 (on_shortcut 콜백 내부에서는 절대 잡지 않음)
static ESC_SYNC_LOCK: Mutex<()> = Mutex::new(());

/// 스포트라이트 창 기준 커서 좌표 (CSS px)
#[derive(Clone, Copy, PartialEq, Serialize)]
struct SpotlightPos {
    x: f64,
    y: f64,
}

/// 스포트라이트 창을 클릭 통과로 설정하고 저장된 단축키를 등록한 뒤 추적 스레드를 시작한다.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let window = app
        .get_webview_window(SPOTLIGHT_LABEL)
        .expect("spotlight 창이 tauri.conf.json에 정의되어 있어야 합니다");
    window.set_ignore_cursor_events(true)?;

    // 단축키 등록 실패(다른 앱이 사용 중 등)는 앱 실행을 막지 않음
    let shortcut = app.state::<SettingsState>().spotlight_shortcut();
    if let Err(e) = register(app, &shortcut) {
        eprintln!("스포트라이트 단축키 등록 실패: {e}");
    }

    let app_handle = app.clone();
    thread::spawn(move || run_loop(app_handle, window));
    Ok(())
}

/// 해당 단축키가 현재 등록되어 있는지 확인한다.
pub fn is_registered(shortcut: &str) -> bool {
    REGISTERED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_deref()
        == Some(shortcut)
}

/// 스포트라이트 활성 여부를 반전한다. (순수 상태 전이 헬퍼)
fn toggle_active(active: &AtomicBool) -> bool {
    !active.fetch_xor(true, Ordering::AcqRel)
}

/// 스포트라이트를 무조건 끈다. 이미 꺼져 있으면 false를 반환한다. (순수 상태 전이 헬퍼)
fn turn_off_active(active: &AtomicBool) -> bool {
    active.swap(false, Ordering::AcqRel)
}

/// 직전 상태(was_down) 대비 새로 눌린 순간(rising edge)인지 판별하고 상태를 갱신한다.
/// 이미 누른 채 유지 중이거나 떼는 순간에는 false를 반환한다. (3-2e)
fn should_turn_off_on_edge(was_down: &mut bool, is_down: bool) -> bool {
    let triggered = is_down && !*was_down;
    *was_down = is_down;
    triggered
}

/// 사용자 토글 단축키 입력 시 활성 상태를 전환하고 Esc 단축키 동기화를 예약한다.
fn toggle(app: &AppHandle) {
    toggle_active(&ACTIVE);
    schedule_escape_sync(app);
}

/// 프론트엔드 퀵 액션 바에서 스포트라이트를 토글하고 새 활성 상태를 반환한다.
#[tauri::command]
pub fn toggle_spotlight(app: AppHandle) -> bool {
    let next = toggle_active(&ACTIVE);
    schedule_escape_sync(&app);
    next
}

/// Esc 또는 클릭 입력 시 스포트라이트를 무조건 끄고 Esc 단축키 해제를 예약한다.
fn turn_off(app: &AppHandle) {
    if turn_off_active(&ACTIVE) {
        schedule_escape_sync(app);
    }
}

/// on_shortcut 콜백 내부 데드락과 Win32 메시지 루프 스레드 불일치를 피하기 위해 메인 스레드에서 동기화를 실행한다.
fn schedule_escape_sync(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || sync_escape(&app_handle));
}

/// 현재 ACTIVE 상태에 맞춰 전역 Esc 단축키 등록·해제를 동기화한다.
fn sync_escape(app: &AppHandle) {
    let _guard = ESC_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let active = ACTIVE.load(Ordering::Acquire);
    let manager = app.global_shortcut();

    if active {
        if ESC_REGISTERED.load(Ordering::Acquire) {
            return;
        }
        let app_handle = app.clone();
        match manager.on_shortcut(ESCAPE_SHORTCUT, move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                turn_off(&app_handle);
            }
        }) {
            Ok(()) => {
                ESC_REGISTERED.store(true, Ordering::Release);
                ESC_FALLBACK.store(false, Ordering::Release);
            }
            Err(e) => {
                // 다른 앱이 전역 Esc를 선점한 경우 스포트라이트가 갇히지 않도록 폴백 감지로 전환
                eprintln!("스포트라이트 Esc 단축키 등록 실패 (폴백 감지로 전환): {e}");
                ESC_REGISTERED.store(false, Ordering::Release);
                ESC_FALLBACK.store(true, Ordering::Release);
            }
        }
    } else {
        ESC_FALLBACK.store(false, Ordering::Release);
        if ESC_REGISTERED.swap(false, Ordering::AcqRel) {
            if let Err(e) = manager.unregister(ESCAPE_SHORTCUT) {
                eprintln!("스포트라이트 Esc 단축키 해제 실패: {e}");
            }
        }
    }
}

/// 기존 단축키를 해제하고 새 단축키를 등록한다. (파싱·등록 실패 시 Err)
pub fn register(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    if crate::settings::is_reserved_spotlight_shortcut(shortcut) {
        return Err("단독 Esc 키는 스포트라이트 단축키로 지정할 수 없습니다.".into());
    }
    let manager = app.global_shortcut();
    if let Some(previous) = REGISTERED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take()
    {
        // 활성 중인 동적 Esc 단축키는 유지하기 위해 토글 단축키만 개별 해제
        let _ = manager.unregister(previous.as_str());
    }
    let app_handle = app.clone();
    manager
        .on_shortcut(shortcut, move |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                toggle(&app_handle);
            }
        })
        .map_err(|e| e.to_string())?;
    *REGISTERED.lock().unwrap_or_else(|e| e.into_inner()) = Some(shortcut.to_string());
    Ok(())
}

/// 앱 종료 시 스포트라이트 상태와 등록된 전역 단축키를 모두 정리한다.
pub fn cleanup(app: &AppHandle) {
    let _guard = ESC_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ACTIVE.store(false, Ordering::Release);
    ESC_FALLBACK.store(false, Ordering::Release);
    ESC_REGISTERED.store(false, Ordering::Release);
    *REGISTERED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let _ = app.global_shortcut().unregister_all();
}

/// 켜진 동안 커서가 있는 모니터에 창을 맞추고 좌표를 보내며, 꺼지면 사라짐 애니메이션 후 숨긴다.
fn run_loop(app: AppHandle, window: WebviewWindow) {
    let mut last_pos: Option<SpotlightPos> = None;
    let mut hide_at: Option<Instant> = None;
    let mut visible = false;
    let mut window_shown = false;
    let mut was_active = false;
    let mut was_button_down = false;
    let mut was_esc_down = false;
    let mut esc_fallback_synced = false;

    loop {
        if !ACTIVE.load(Ordering::Acquire) {
            was_active = false;
            was_button_down = false;
            was_esc_down = false;
            esc_fallback_synced = false;
            if visible {
                let _ = app.emit_to(SPOTLIGHT_LABEL, "spotlight-hide", ());
                hide_at = Some(Instant::now() + FADE_OUT);
                visible = false;
                last_pos = None;
            } else if window_shown && hide_at.is_none() {
                // 페이드아웃 중 재점등 직후 클릭 등으로 즉시 꺼진 경우에도 창 숨김 보장
                hide_at = Some(Instant::now() + FADE_OUT);
            }
            if hide_at.is_some_and(|at| Instant::now() >= at) {
                let _ = window.hide();
                window_shown = false;
                hide_at = None;
            }
            thread::sleep(if hide_at.is_some() { FOLLOW_INTERVAL } else { IDLE_INTERVAL });
            continue;
        }
        if !was_active {
            // OFF → ON 진입 시 이미 눌린 버튼은 해제 트리거로 보지 않도록 현재 상태로 동기화 (3-2e)
            was_active = true;
            was_button_down = mouse::is_button_down().unwrap_or(false);
        }
        thread::sleep(FOLLOW_INTERVAL);
        hide_at = None;

        if let Some(button_down) = mouse::is_button_down() {
            if should_turn_off_on_edge(&mut was_button_down, button_down) {
                turn_off(&app);
                continue;
            }
        }

        if ESC_FALLBACK.load(Ordering::Acquire) {
            let esc_down = mouse::is_escape_down().unwrap_or(false);
            if !esc_fallback_synced {
                was_esc_down = esc_down;
                esc_fallback_synced = true;
            } else if should_turn_off_on_edge(&mut was_esc_down, esc_down) {
                turn_off(&app);
                continue;
            }
        } else {
            esc_fallback_synced = false;
            was_esc_down = false;
        }

        let Ok(cursor) = app.cursor_position() else {
            continue;
        };
        let Some(monitor) = app.monitor_from_point(cursor.x, cursor.y).ok().flatten() else {
            continue;
        };
        // 커서가 있는 모니터 전체를 덮도록 위치·크기 조정 (바뀔 때만)
        let (pos, size) = (*monitor.position(), *monitor.size());
        if window.outer_position().ok() != Some(pos) {
            let _ = window.set_position(pos);
        }
        if window.outer_size().ok() != Some(size) {
            let _ = window.set_size(size);
        }
        if !visible {
            let _ = window.show();
            visible = true;
            window_shown = true;
        }

        let scale = monitor.scale_factor();
        let spot = SpotlightPos {
            x: (cursor.x - pos.x as f64) / scale,
            y: (cursor.y - pos.y as f64) / scale,
        };
        if last_pos != Some(spot) {
            let _ = app.emit_to(SPOTLIGHT_LABEL, "spotlight-move", spot);
            last_pos = Some(spot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esc_turn_off_never_toggles_back_on_and_allows_single_toggle_on() {
        let active = AtomicBool::new(false);
        assert!(!turn_off_active(&active));
        assert!(!active.load(Ordering::Acquire));

        assert!(toggle_active(&active));
        assert!(turn_off_active(&active));
        assert!(!turn_off_active(&active));
        assert!(!active.load(Ordering::Acquire));

        assert!(toggle_active(&active));
        assert!(active.load(Ordering::Acquire));
    }

    #[test]
    fn edge_detection_triggers_only_on_press_and_ignores_hold_or_release() {
        let mut was_down = false;
        assert!(!should_turn_off_on_edge(&mut was_down, false));
        assert!(should_turn_off_on_edge(&mut was_down, true));
        assert!(!should_turn_off_on_edge(&mut was_down, true));
        assert!(!should_turn_off_on_edge(&mut was_down, false));
        assert!(should_turn_off_on_edge(&mut was_down, true));

        // 드래그 중(이미 눌린 상태) OFF → ON 진입 시 떼기 전·떼는 순간에는 꺼지지 않고 다음 클릭에서만 꺼짐 (3-2e)
        let mut dragging = true;
        assert!(!should_turn_off_on_edge(&mut dragging, true));
        assert!(!should_turn_off_on_edge(&mut dragging, false));
        assert!(should_turn_off_on_edge(&mut dragging, true));
    }
}
