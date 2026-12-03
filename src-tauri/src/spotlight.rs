//! 스포트라이트: 단축키로 켜고 끄며, 켜진 동안 커서 주변만 밝고 나머지 화면은 어둡게 한다.
//! 커서가 있는 모니터 전체를 덮는 투명·클릭 통과 창을 띄우고 커서 좌표만 이벤트로 보낸다.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

use crate::settings::SettingsState;

const SPOTLIGHT_LABEL: &str = "spotlight";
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
    REGISTERED.lock().unwrap().as_deref() == Some(shortcut)
}

/// 기존 단축키를 해제하고 새 단축키를 등록한다. (파싱·등록 실패 시 Err)
pub fn register(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    let manager = app.global_shortcut();
    manager.unregister_all().map_err(|e| e.to_string())?;
    *REGISTERED.lock().unwrap() = None;
    manager
        .on_shortcut(shortcut, |_app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                ACTIVE.fetch_xor(true, Ordering::Relaxed);
            }
        })
        .map_err(|e| e.to_string())?;
    *REGISTERED.lock().unwrap() = Some(shortcut.to_string());
    Ok(())
}

/// 켜진 동안 커서가 있는 모니터에 창을 맞추고 좌표를 보내며, 꺼지면 사라짐 애니메이션 후 숨긴다.
fn run_loop(app: AppHandle, window: WebviewWindow) {
    let mut last_pos: Option<SpotlightPos> = None;
    let mut hide_at: Option<Instant> = None;
    let mut visible = false;

    loop {
        if !ACTIVE.load(Ordering::Relaxed) {
            if visible {
                let _ = app.emit_to(SPOTLIGHT_LABEL, "spotlight-hide", ());
                hide_at = Some(Instant::now() + FADE_OUT);
                visible = false;
                last_pos = None;
            }
            if hide_at.is_some_and(|at| Instant::now() >= at) {
                let _ = window.hide();
                hide_at = None;
            }
            thread::sleep(if hide_at.is_some() { FOLLOW_INTERVAL } else { IDLE_INTERVAL });
            continue;
        }
        thread::sleep(FOLLOW_INTERVAL);
        hide_at = None;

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
