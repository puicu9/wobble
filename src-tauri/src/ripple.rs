//! 클릭 물결 효과: 마우스 버튼을 누르는 순간 커서 위치에 퍼지는 원을 잠깐 표시한다.
//! 물결 창은 효과가 켜진 동안 계속 띄워 두고(클릭 순간 창을 새로 띄우면 트레이 팝업 메뉴가 닫힘),
//! 버튼이 떼어져 있을 때 커서를 따라가 대기하고, 누르는 순간에는 재생만 한다.
//! Pro 상태에서는 왼쪽·오른쪽·가운데(휠) 버튼별 색상을 구분해 표시한다.
//! Windows: GetAsyncKeyState로 누름 감지, 그 외: 감지 불가 → 동작하지 않음

use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewWindow};

use crate::license::EntitlementState;
use crate::mouse;
use crate::overlay;
use crate::settings::SettingsState;

const RIPPLE_LABEL: &str = "ripple";
/// 켜진 동안 버튼 상태 확인 주기 (약 125Hz)
const POLL_INTERVAL: Duration = Duration::from_millis(8);
/// 꺼진 동안 설정 확인 주기
const IDLE_INTERVAL: Duration = Duration::from_millis(200);
/// 물결 창 한 변 길이 (논리 px, tauri.conf.json과 맞춤)
const RIPPLE_SIZE: f64 = 160.0;
/// 물결 애니메이션 길이 (ripple.css와 맞춤, 재생 중에는 물결이 커서를 따라 미끄러지지 않도록 창 고정)
const RIPPLE_DURATION: Duration = Duration::from_millis(450);
/// 누르는 순간 창 중심과 커서가 이 거리(물리 px) 안이면 그대로 재생
const PRESS_TOLERANCE: f64 = 16.0;

/// 클릭 물결 창에 전달하는 버튼별 색상 페이로드
#[derive(Clone, Serialize)]
struct RippleEvent {
    button: &'static str,
    color: String,
}

/// 물결 창을 클릭 통과로 설정하고 버튼 감지 스레드를 시작한다.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let window = app
        .get_webview_window(RIPPLE_LABEL)
        .expect("ripple 창이 tauri.conf.json에 정의되어 있어야 합니다");
    window.set_ignore_cursor_events(true)?;

    let app_handle = app.clone();
    thread::spawn(move || run_loop(app_handle, window));
    Ok(())
}

/// 버튼이 떼어져 있는 동안 창을 커서 아래로 미리 옮겨 두고, 누르는 순간에는 재생만 한다.
/// 누르고 있는 동안 창을 옮기면 일부 앱(GitHub Desktop 닫기 버튼 등)에서 클릭이 취소되기 때문이다.
fn run_loop(app: AppHandle, window: WebviewWindow) {
    let mut was_left = false;
    let mut was_right = false;
    let mut was_middle = false;
    // 물결 창 표시 여부 (효과가 켜져 있는 동안 계속 표시, 클릭할 때 새로 띄우지 않음)
    let mut shown = false;
    // 창 중심을 맞춰 둔 커서 위치 (None이면 아직 맞추지 않음)
    let mut placed: Option<PhysicalPosition<f64>> = None;
    // 마지막 물결 재생 시각
    let mut played_at: Option<Instant> = None;

    loop {
        let is_pro = app.state::<EntitlementState>().is_pro();
        let settings = app.state::<SettingsState>().effective_app_settings(is_pro);
        if settings.click_ripple != "on" {
            if shown {
                let _ = window.hide();
                shown = false;
            }
            was_left = false;
            was_right = false;
            was_middle = false;
            placed = None;
            thread::sleep(IDLE_INTERVAL);
            continue;
        }
        // 효과를 켤 때 한 번만 표시 (투명·클릭 통과라 애니메이션이 없을 때는 보이지 않음)
        if !shown {
            let _ = window.show();
            shown = true;
        }
        thread::sleep(POLL_INTERVAL);

        // 버튼 상태를 알 수 없는 OS에서는 동작하지 않음
        let Some(left_down) = mouse::is_left_down() else {
            continue;
        };
        let right_down = mouse::is_right_down().unwrap_or(false);
        let middle_down = mouse::is_middle_down().unwrap_or(false);

        let Ok(cursor) = app.cursor_position() else {
            was_left = left_down;
            was_right = right_down;
            was_middle = middle_down;
            continue;
        };
        let playing = played_at.is_some_and(|at| at.elapsed() < RIPPLE_DURATION);

        let enable_left = settings.ripple_buttons.iter().any(|b| b == "left");
        let enable_right = is_pro && settings.ripple_buttons.iter().any(|b| b == "right");
        let enable_middle = is_pro && settings.ripple_buttons.iter().any(|b| b == "middle");

        let triggered = if enable_left && left_down && !was_left {
            Some(("left", settings.ripple_color.clone()))
        } else if enable_right && right_down && !was_right {
            Some(("right", settings.ripple_right_color.clone()))
        } else if enable_middle && middle_down && !was_middle {
            Some(("middle", settings.ripple_middle_color.clone()))
        } else {
            None
        };

        if let Some((button, color)) = triggered {
            // 이미 커서 아래에 있을 때만 재생 (재생 중 먼 곳을 다시 누른 경우는 생략)
            let near = placed
                .is_some_and(|at| (at.x - cursor.x).hypot(at.y - cursor.y) <= PRESS_TOLERANCE);
            if near {
                let _ = app.emit_to(RIPPLE_LABEL, "ripple", RippleEvent { button, color });
                played_at = Some(Instant::now());
            }
        } else if !left_down && !right_down && !middle_down && !playing && placed != Some(cursor) {
            // 모든 버튼이 떼어져 있고 재생 중이 아닐 때만 커서를 따라가 다음 클릭에 대기
            overlay::center_on_cursor(&app, &window, cursor, RIPPLE_SIZE);
            placed = Some(cursor);
        }
        was_left = left_down;
        was_right = right_down;
        was_middle = middle_down;
    }
}
