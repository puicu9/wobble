//! 클릭 물결 효과: 왼쪽 버튼을 누르는 순간 커서 위치에 퍼지는 원을 잠깐 표시한다.
//! 물결 창은 효과가 켜진 동안 계속 띄워 두고 위치만 옮긴다. (클릭 순간 창을 새로 띄우면 트레이 팝업 메뉴가 닫힘)
//! Windows: GetAsyncKeyState로 누름 감지, 그 외: 감지 불가 → 동작하지 않음

use std::thread;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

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

/// 왼쪽 버튼이 눌리는 순간(이전 확인 때 떼어져 있던 경우)마다 물결을 재생한다.
fn run_loop(app: AppHandle, window: WebviewWindow) {
    let mut was_down = false;
    // 물결 창 표시 여부 (효과가 켜져 있는 동안 계속 표시, 클릭할 때 새로 띄우지 않음)
    let mut shown = false;

    loop {
        if !app.state::<SettingsState>().ripple_enabled() {
            if shown {
                let _ = window.hide();
                shown = false;
            }
            was_down = false;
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
        let Some(down) = mouse::is_left_down() else {
            continue;
        };
        if down && !was_down {
            if let Ok(cursor) = app.cursor_position() {
                // 창을 새로 띄우지 않고 위치만 옮겨 재생 (팝업 메뉴가 닫히지 않도록)
                overlay::center_on_cursor(&app, &window, cursor, RIPPLE_SIZE);
                let _ = app.emit_to(RIPPLE_LABEL, "ripple", ());
            }
        }
        was_down = down;
    }
}
