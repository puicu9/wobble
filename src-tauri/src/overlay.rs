use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewWindow};

use crate::pet;
use crate::settings::SettingsState;
use crate::shake::ShakeDetector;
use crate::system_cursor;

const OVERLAY_LABEL: &str = "overlay";
/// 커서 좌표 확인 주기 (약 125Hz)
const POLL_INTERVAL: Duration = Duration::from_millis(8);
/// 축소 애니메이션 시간 (overlay.css의 사라질 때 transition과 맞춤)
const HIDE_DELAY: Duration = Duration::from_millis(200);
/// 오버레이 창 한 변 길이 (논리 px, tauri.conf.json과 맞춤)
const OVERLAY_SIZE: f64 = 512.0;

/// 일시정지 여부 (트레이 메뉴에서 변경)
static PAUSED: AtomicBool = AtomicBool::new(false);

/// 흔들기 감지 일시정지 여부를 설정한다.
pub fn set_paused(paused: bool) {
    PAUSED.store(paused, Ordering::Relaxed);
}

/// 현재 흔들기 감지 일시정지 여부를 반환한다.
pub fn is_paused() -> bool {
    PAUSED.load(Ordering::Relaxed)
}

/// 오버레이 표시 상태
enum OverlayState {
    Idle,
    Active { last_shake: Instant },
    Hiding { since: Instant },
}

/// 오버레이 창을 클릭 통과로 설정하고 커서 추적 스레드를 시작한다.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let overlay = app
        .get_webview_window(OVERLAY_LABEL)
        .expect("overlay 창이 tauri.conf.json에 정의되어 있어야 합니다");
    overlay.set_ignore_cursor_events(true)?;

    let app_handle = app.clone();
    thread::spawn(move || run_loop(app_handle, overlay));
    Ok(())
}

/// 커서 좌표를 주기적으로 읽어 흔들기를 판별하고 오버레이를 표시/이동/숨김 처리한다.
fn run_loop(app: AppHandle, overlay: WebviewWindow) {
    let mut detector = ShakeDetector::new(app.state::<SettingsState>().shake_params().0);
    let mut state = OverlayState::Idle;

    loop {
        thread::sleep(POLL_INTERVAL);
        // 일시정지 중이거나 펫을 잡고 흔드는 중에는 표시 중인 오버레이를 즉시 숨기고 감지를 중단
        if PAUSED.load(Ordering::Relaxed) || pet::is_held() {
            // 일시정지 시 숨겨 둔 실제 커서를 즉시 복원
            system_cursor::restore();
            if !matches!(state, OverlayState::Idle) {
                let _ = app.emit_to(OVERLAY_LABEL, "shake-ended", ());
                let _ = overlay.hide();
                detector.reset();
                state = OverlayState::Idle;
            }
            continue;
        }
        // 설정 창에서 바뀐 민감도와 유지 시간을 매 주기 반영
        let (shake_config, hold_duration) = app.state::<SettingsState>().shake_params();
        let hide_real_cursor = app.state::<SettingsState>().hides_real_cursor();
        detector.set_config(shake_config);

        let Ok(cursor) = app.cursor_position() else {
            continue;
        };
        let now = Instant::now();
        let shaking = detector.push(now, cursor.x, cursor.y);
        // 흔드는 동안 계속 펫에게 위치 전달 (달려오는 중 흔들면 빨라지고 목적지도 따라감)
        if shaking {
            pet::notify_shake(cursor);
        }

        state = match state {
            OverlayState::Idle => {
                if shaking {
                    move_to_cursor(&app, &overlay, cursor);
                    let _ = overlay.show();
                    let _ = app.emit_to(OVERLAY_LABEL, "shake-detected", ());
                    OverlayState::Active { last_shake: now }
                } else {
                    OverlayState::Idle
                }
            }
            OverlayState::Active { last_shake } => {
                move_to_cursor(&app, &overlay, cursor);
                if shaking {
                    OverlayState::Active { last_shake: now }
                } else if now.duration_since(last_shake) >= hold_duration {
                    let _ = app.emit_to(OVERLAY_LABEL, "shake-ended", ());
                    OverlayState::Hiding { since: now }
                } else {
                    OverlayState::Active { last_shake }
                }
            }
            OverlayState::Hiding { since } => {
                move_to_cursor(&app, &overlay, cursor);
                if shaking {
                    let _ = app.emit_to(OVERLAY_LABEL, "shake-detected", ());
                    OverlayState::Active { last_shake: now }
                } else if now.duration_since(since) >= HIDE_DELAY {
                    let _ = overlay.hide();
                    detector.reset();
                    OverlayState::Idle
                } else {
                    OverlayState::Hiding { since }
                }
            }
        };
        // 강조 중(Active·Hiding)에는 실제 커서를 숨기고, Idle 복귀(창 숨김과 같은 시점)에 복원
        system_cursor::sync(hide_real_cursor && !matches!(state, OverlayState::Idle));
    }
}

/// 오버레이 창 중심을 커서 위치에 맞춘다.
fn move_to_cursor(app: &AppHandle, overlay: &WebviewWindow, cursor: PhysicalPosition<f64>) {
    center_on_cursor(app, overlay, cursor, OVERLAY_SIZE);
}

/// 정사각형 창(논리 px 한 변) 중심을 커서 위치에 맞춘다. (물리 픽셀 기준, 오버레이·클릭 물결 공통)
/// 커서가 있는 모니터 배율로 창 크기를 계산해, 배율이 다른 모니터로 넘어갈 때도 중심이 어긋나지 않게 한다.
pub(crate) fn center_on_cursor(
    app: &AppHandle,
    window: &WebviewWindow,
    cursor: PhysicalPosition<f64>,
    logical_side: f64,
) {
    let scale = app
        .monitor_from_point(cursor.x, cursor.y)
        .ok()
        .flatten()
        .map(|monitor| monitor.scale_factor())
        .unwrap_or_else(|| window.scale_factor().unwrap_or(1.0));
    let side = (logical_side * scale).round() as u32;
    // 크기가 다를 때만 변경 (매 주기 불필요한 OS 호출 방지)
    if window.outer_size().map_or(true, |size| size.width != side) {
        let _ = window.set_size(PhysicalSize::new(side, side));
    }
    let pos_x = cursor.x as i32 - side as i32 / 2;
    let pos_y = cursor.y as i32 - side as i32 / 2;
    let _ = window.set_position(PhysicalPosition::new(pos_x, pos_y));
}
