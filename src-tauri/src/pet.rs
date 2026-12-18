use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Listener, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewWindow,
};

use crate::fullscreen;
use crate::license::EntitlementState;
use crate::mouse;
use crate::settings::{self, SettingsState};
use crate::shake::{ShakeConfig, ShakeDetector};

const PET_LABEL: &str = "pet";
const BUBBLE_LABEL: &str = "pet-bubble";
/// 말풍선 창 논리 크기 (기본값 및 최소/최대 제한)
const BUBBLE_LOGICAL_WIDTH: f64 = 400.0;
const BUBBLE_LOGICAL_HEIGHT: f64 = 520.0;
const BUBBLE_MIN_WIDTH: f64 = 320.0;
const BUBBLE_MAX_WIDTH: f64 = 900.0;
const BUBBLE_MIN_HEIGHT: f64 = 360.0;
const BUBBLE_MAX_HEIGHT: f64 = 900.0;
const BUBBLE_GAP_LOGICAL: f64 = 8.0;
const BUBBLE_MARGIN_LOGICAL: f64 = 8.0;
/// 놓아 둔 위치 저장 키 (다시 켜거나 재시작해도 같은 모니터에 나타나도록)
const HOME_STORE_KEY: &str = "pet_home";
/// 펫 이동 주기 (약 30fps, 걷는 동작 자체는 CSS 애니메이션이 담당)
const TICK: Duration = Duration::from_millis(33);
/// 펫이 꺼져 있을 때 설정 확인 주기 (켜면 최대 0.25초 뒤 나타남)
const OFF_TICK: Duration = Duration::from_millis(250);
/// 창 높이 비율 (점프 여유를 위해 너비보다 20% 높게)
const HEIGHT_RATIO: f64 = 1.2;
/// 한 번에 걸어갈 거리 범위 (논리 px)
const WALK_MIN: f64 = 120.0;
const WALK_MAX: f64 = 480.0;
/// 대기 시간 범위 (ms)
const IDLE_MIN_MS: u64 = 2000;
const IDLE_MAX_MS: u64 = 6000;
/// 절전·디버깅 등으로 주기가 크게 밀렸을 때 순간 이동을 막기 위한 최대 경과 시간 (초)
const MAX_DT: f64 = 0.1;
/// 앉아 쉬는 시간 범위 (ms)
const SIT_MIN_MS: u64 = 4000;
const SIT_MAX_MS: u64 = 10000;
/// 대기가 끝났을 때 걷기를 고를 확률(%) — 나머지는 앉기
const WALK_CHANCE: u64 = 60;
/// 앉아 있다가 잠들 확률(%)
const SLEEP_CHANCE: u64 = 30;
/// 달리기 속도 배율 (걷기 대비)
const RUN_MULTIPLIER: f64 = 3.0;
/// 흔드는 중으로 보는 시간 (마지막 흔들기 알림 이후)
const DASH_WINDOW: Duration = Duration::from_millis(300);
/// 흔드는 동안 달리기 추가 배율 (달리기 3배 × 2 = 걷기의 6배)
const DASH_MULTIPLIER: f64 = 2.0;
/// 환호(점프) 시간 (pet.css pet-jump 0.5s × 2회와 맞춤)
const CHEER_DURATION: Duration = Duration::from_millis(1000);
/// 잠든 펫을 깨우는 커서 거리 (펫 너비 배수)
const WAKE_DISTANCE_RATIO: f64 = 1.5;
/// 전체 화면 확인 주기 (매 주기 호출하지 않도록)
const FULLSCREEN_CHECK: Duration = Duration::from_secs(1);
/// 낙하 가속도 (논리 px/s², 모니터 배율을 곱해 사용)
const GRAVITY: f64 = 3000.0;
/// 착지 눌림 시간 (pet.css pet-land와 맞춤)
const LAND_DURATION: Duration = Duration::from_millis(300);
/// 잡았을 때 커서가 닿는 위치 (창 위에서부터의 비율, 목덜미)
const HOLD_ANCHOR: f64 = 0.3;
/// 잡은 채 흔든 뒤 휘청임 유지 시간
const DIZZY_HOLD: Duration = Duration::from_millis(400);
/// 잡기 판정 영역 (창 너비 대비 좌우 절반 폭, 창 높이 대비 아래에서부터 높이)
const HIT_HALF_WIDTH: f64 = 0.35;
const HIT_HEIGHT: f64 = 0.75;

/// 펫 창이 다시 로드되어 현재 상태를 다시 보내야 하는지 여부
static RESYNC: AtomicBool = AtomicBool::new(false);
/// 말풍선 창 고정 여부 (true면 포커스를 잃어도 자동으로 숨기지 않음)
static BUBBLE_PINNED: AtomicBool = AtomicBool::new(false);
/// overlay.rs가 전달한 흔들기 위치 (물리 px, 펫 루프가 take()로 소비)
static SHAKE_AT: Mutex<Option<PhysicalPosition<f64>>> = Mutex::new(None);
/// 펫을 잡고 있는지 여부 (overlay.rs가 커서 흔들기 감지를 멈추는 데 사용)
static HELD: AtomicBool = AtomicBool::new(false);
/// 펫 창에서 온 잡기·놓기 요청 (펫 루프가 swap으로 소비)
static GRAB: AtomicBool = AtomicBool::new(false);
static RELEASE: AtomicBool = AtomicBool::new(false);
/// 외부(AI·포모도로·프론트엔드)에서 요청한 펫 표정 전환
static MOOD_REQUEST: Mutex<Option<PetMood>> = Mutex::new(None);
/// 고정된 말풍선 창 이동 시 펫이 따라갈 목표 좌표 (물리 px)
static BUBBLE_FOLLOW: Mutex<Option<PhysicalPosition<f64>>> = Mutex::new(None);
/// 말풍선 배치용 현재 펫 화면 좌표·크기 (물리 px)
static PET_RECT: Mutex<Option<PetScreenRect>> = Mutex::new(None);
/// 사용자가 조절한 말풍선 기본 논리 크기 (사이드 패널 제외)
static BUBBLE_BASE_SIZE: Mutex<(f64, f64)> =
    Mutex::new((BUBBLE_LOGICAL_WIDTH, BUBBLE_LOGICAL_HEIGHT));
/// 노트 사이드 패널 상태: (열림 여부, 패널 논리 너비, 좌측 확장 여부)
static BUBBLE_SIDE_PANEL: Mutex<(bool, f64, bool)> = Mutex::new((false, 0.0, false));
/// 프로그래밍적 리사이즈/확장 중 WindowEvent::Moved의 펫 추격을 일시 억제하는 플래그
static BUBBLE_SUPPRESS_FOLLOW: AtomicBool = AtomicBool::new(false);
/// 고스트 모드 (true면 펫과 말풍선이 반투명 + 클릭 통과 상태가 됨)
static GHOST_MODE: AtomicBool = AtomicBool::new(false);

/// AI·포모도로 등에서 제어하는 펫 표정
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PetMood {
    Idle,
    Thinking,
    Focus,
    Stretch,
    Cheer,
}

impl PetMood {
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "idle" => Some(Self::Idle),
            "thinking" => Some(Self::Thinking),
            "focus" => Some(Self::Focus),
            "stretch" => Some(Self::Stretch),
            "cheer" => Some(Self::Cheer),
            _ => None,
        }
    }
}

/// 펫 현재 화면 영역 및 모니터 작업 영역 (물리 px)
#[derive(Clone, Copy)]
struct PetScreenRect {
    center_x: f64,
    top_y: f64,
    bottom_y: f64,
    scale: f64,
    work_x: i32,
    work_y: i32,
    work_w: i32,
    work_h: i32,
}

/// 외부 모듈(ai.rs, pomodoro.rs)에서 펫 표정을 전환한다.
pub fn apply_mood(mood: PetMood) {
    *MOOD_REQUEST.lock().unwrap_or_else(|e| e.into_inner()) = Some(mood);
}

/// 펫 표정을 전환하는 Tauri 커맨드
#[tauri::command]
pub fn set_pet_mood(app: tauri::AppHandle, mood: String) -> Result<(), String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<(), String> {
        let parsed = PetMood::parse(&mood)
            .ok_or_else(|| format!("지원하지 않는 펫 표정입니다: {mood}"))?;
        apply_mood(parsed);
        Ok(())
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 펫 현재 화면 좌표 바로 위에 `pet-bubble` 창을 배치하고 표시한다.
#[tauri::command]
pub fn show_pet_bubble(app: AppHandle) -> Result<(), String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<(), String> {
        show_bubble_window(&app)
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// `pet-bubble` 창을 숨긴다.
#[tauri::command]
pub fn hide_pet_bubble(app: AppHandle) -> Result<(), String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<(), String> {
        if let Some(bubble) = app.get_webview_window(BUBBLE_LABEL) {
            bubble.hide().map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// `pet-bubble` 창 표시 상태를 토글하고 최종 표시 여부를 반환한다.
#[tauri::command]
pub fn toggle_pet_bubble(app: AppHandle) -> Result<bool, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<bool, String> {
        let Some(bubble) = app.get_webview_window(BUBBLE_LABEL) else {
            return Err("pet-bubble 창을 찾을 수 없습니다.".into());
        };
        if bubble.is_visible().unwrap_or(false) {
            bubble.hide().map_err(|e| e.to_string())?;
            Ok(false)
        } else {
            show_bubble_window(&app)?;
            Ok(true)
        }
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 말풍선 창 고정 여부를 반환한다.
pub fn is_bubble_pinned() -> bool {
    BUBBLE_PINNED.load(Ordering::Relaxed)
}

/// 프로그래밍적 리사이즈/패널 확장 중 펫 추격 억제 여부를 반환한다.
pub fn is_bubble_follow_suppressed() -> bool {
    BUBBLE_SUPPRESS_FOLLOW.load(Ordering::Relaxed)
}

/// 고스트 모드 활성화 여부를 반환한다.
#[tauri::command]
pub fn get_ghost_mode() -> bool {
    GHOST_MODE.load(Ordering::Relaxed)
}

/// 고스트 모드를 설정하고 `pet-bubble` 클릭 통과 및 전역 이벤트를 동기화한다.
#[tauri::command]
pub fn set_ghost_mode(app: AppHandle, enabled: bool) -> bool {
    GHOST_MODE.store(enabled, Ordering::Relaxed);
    if let Some(bubble) = app.get_webview_window(BUBBLE_LABEL) {
        let _ = bubble.set_ignore_cursor_events(enabled);
    }
    let _ = app.emit("ghost-mode-changed", enabled);
    enabled
}

/// 고스트 모드를 토글한다.
#[tauri::command]
pub fn toggle_ghost_mode(app: AppHandle) -> bool {
    let next = !GHOST_MODE.load(Ordering::Relaxed);
    set_ghost_mode(app, next)
}

/// 현재 펫 중심 좌표와 `pet-bubble` 창 중심의 차이를 계산해 꼬리 오프셋(논리 px)을 전달한다.
pub fn emit_bubble_tail_offset(app: &AppHandle) {
    let Some(rect) = *PET_RECT.lock().unwrap_or_else(|e| e.into_inner()) else {
        return;
    };
    let Some(bubble) = app.get_webview_window(BUBBLE_LABEL) else {
        return;
    };
    let (Ok(pos), Ok(size)) = (bubble.outer_position(), bubble.outer_size()) else {
        return;
    };
    let scale = bubble
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor().max(1.0))
        .unwrap_or_else(|| rect.scale.max(1.0));
    let logical_w = (size.width as f64 / scale).max(120.0);
    let max_offset = (logical_w / 2.0 - 26.0).max(0.0);
    let bubble_center_x = pos.x as f64 + size.width as f64 / 2.0;
    let offset = ((rect.center_x - bubble_center_x) / scale)
        .round()
        .clamp(-max_offset, max_offset);
    let _ = app.emit_to(BUBBLE_LABEL, "pet-bubble-tail-offset", offset);
}

struct SuppressFollowGuard;

impl SuppressFollowGuard {
    fn enter() -> Self {
        BUBBLE_SUPPRESS_FOLLOW.store(true, Ordering::Relaxed);
        Self
    }
}

impl Drop for SuppressFollowGuard {
    fn drop(&mut self) {
        BUBBLE_SUPPRESS_FOLLOW.store(false, Ordering::Relaxed);
    }
}

/// 현재 펫(또는 말풍선 창)의 물리 화면 기준 중심 좌표를 반환한다. (모니터 판별용)
pub fn current_pet_anchor_point(app: &AppHandle) -> Option<(i32, i32)> {
    if let Some(rect) = *PET_RECT.lock().unwrap_or_else(|e| e.into_inner()) {
        let cx = rect.center_x.round() as i32;
        let cy = ((rect.top_y + rect.bottom_y) / 2.0).round() as i32;
        return Some((cx, cy));
    }
    if let Some(bubble) = app.get_webview_window(BUBBLE_LABEL) {
        if let (Ok(pos), Ok(size)) = (bubble.outer_position(), bubble.outer_size()) {
            let cx = pos.x + (size.width as i32 / 2);
            let cy = pos.y + (size.height as i32 / 2);
            return Some((cx, cy));
        }
    }
    None
}

/// 말풍선 창 고정 여부를 설정하는 Tauri 커맨드
#[tauri::command]
pub fn set_pet_bubble_pinned(pinned: bool) {
    BUBBLE_PINNED.store(pinned, Ordering::Relaxed);
}

/// 현재 말풍선이 위치한 모니터의 작업 영역 및 배율을 반환한다.
fn current_bubble_monitor_area(
    app: &AppHandle,
    bubble: &WebviewWindow,
) -> Result<(i32, i32, i32, i32, f64), String> {
    if let Ok(Some(mon)) = bubble.current_monitor() {
        let area = mon.work_area();
        return Ok((
            area.position.x,
            area.position.y,
            area.size.width as i32,
            area.size.height as i32,
            mon.scale_factor().max(1.0),
        ));
    }
    if let Some(rect) = *PET_RECT.lock().unwrap_or_else(|e| e.into_inner()) {
        return Ok((
            rect.work_x,
            rect.work_y,
            rect.work_w,
            rect.work_h,
            rect.scale.max(1.0),
        ));
    }
    let fb = fallback_pet_rect(app)?;
    Ok((fb.work_x, fb.work_y, fb.work_w, fb.work_h, fb.scale.max(1.0)))
}

/// 펫 위로 드롭된 파일 페이로드
#[derive(Clone, Debug, Serialize)]
pub struct DroppedPetPayload {
    pub kind: String,
    pub title: String,
    pub text: Option<String>,
    pub base64_png: Option<String>,
}

/// 펫 창 위로 드롭된 파일(이미지 또는 텍스트/코드)을 읽어 말풍선 전달용으로 변환한다.
#[tauri::command]
pub fn read_dropped_file_for_pet(app: tauri::AppHandle, path: String) -> Result<DroppedPetPayload, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<DroppedPetPayload, String> {
        let p = std::path::Path::new(path.trim());
        if !p.is_file() {
            return Err("지원되는 파일이 아닙니다.".into());
        }
        let title = p
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "Dropped File".to_string());
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_default();

        let meta = std::fs::metadata(p).map_err(|e| format!("파일 정보 조회 실패: {e}"))?;
        if matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp"
        ) {
            if meta.len() > 10 * 1024 * 1024 {
                return Err("이미지는 10MB 이하만 지원합니다.".into());
            }
            let bytes = std::fs::read(p).map_err(|e| format!("이미지 읽기 실패: {e}"))?;
            let mime = match ext.as_str() {
                "jpg" | "jpeg" => "image/jpeg",
                "webp" => "image/webp",
                "gif" => "image/gif",
                "bmp" => "image/bmp",
                _ => "image/png",
            };
            let b64 = format!("data:{mime};base64,{}", crate::preset::base64_encode(&bytes));
            return Ok(DroppedPetPayload {
                kind: "image".to_string(),
                title,
                text: None,
                base64_png: Some(b64),
            });
        }

        if meta.len() > 256 * 1024 {
            return Err("텍스트 파일은 256KB 이하만 지원합니다.".into());
        }
        let bytes = std::fs::read(p).map_err(|e| format!("파일 읽기 실패: {e}"))?;
        let mut text = String::from_utf8_lossy(&bytes).to_string();
        if text.chars().count() > 6000 {
            text = text.chars().take(6000).collect::<String>() + "\n…(이하 생략)";
        }
        Ok(DroppedPetPayload {
            kind: "text".to_string(),
            title,
            text: Some(text),
            base64_png: None,
        })
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 사용자가 말풍선 기본 크기(사이드 패널 제외)를 조절할 때 호출하는 Tauri 커맨드
#[tauri::command]
pub fn set_pet_bubble_size(
    app: AppHandle,
    width: f64,
    height: f64,
    anchor_right_bottom: Option<bool>,
) -> Result<(f64, f64), String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<(f64, f64), String> {
        let clamped_w = width.clamp(BUBBLE_MIN_WIDTH, BUBBLE_MAX_WIDTH).round();
        let clamped_h = height.clamp(BUBBLE_MIN_HEIGHT, BUBBLE_MAX_HEIGHT).round();

        *BUBBLE_BASE_SIZE.lock().unwrap_or_else(|e| e.into_inner()) = (clamped_w, clamped_h);

        let Some(bubble) = app.get_webview_window(BUBBLE_LABEL) else {
            return Ok((clamped_w, clamped_h));
        };

        let (work_x, work_y, work_w, work_h, scale) = current_bubble_monitor_area(&app, &bubble)?;
        let (panel_open, panel_w, _) = *BUBBLE_SIDE_PANEL.lock().unwrap_or_else(|e| e.into_inner());
        let margin = (BUBBLE_MARGIN_LOGICAL * scale).round() as i32;
        let max_phys_w = (work_w - margin * 2).max(320);
        let max_phys_h = (work_h - margin * 2).max(360);

        let total_logical_w = if panel_open {
            clamped_w + panel_w
        } else {
            clamped_w
        };
        let target_phys_w = ((total_logical_w * scale).round() as i32).min(max_phys_w);
        let target_phys_h = ((clamped_h * scale).round() as i32).min(max_phys_h);

        let old_pos = bubble.outer_position().ok();
        let old_size = bubble.outer_size().ok();

        let _guard = SuppressFollowGuard::enter();
        bubble
            .set_size(PhysicalSize::new(target_phys_w as u32, target_phys_h as u32))
            .map_err(|e| e.to_string())?;

        if let Some(pos) = old_pos {
            let min_x = work_x + margin;
            let max_x = (work_x + work_w - target_phys_w - margin).max(min_x);
            let min_y = work_y + margin;
            let max_y = (work_y + work_h - target_phys_h - margin).max(min_y);

            let (desired_x, desired_y) = if anchor_right_bottom.unwrap_or(false) {
                if let Some(sz) = old_size {
                    (
                        pos.x + sz.width as i32 - target_phys_w,
                        pos.y + sz.height as i32 - target_phys_h,
                    )
                } else {
                    (pos.x, pos.y)
                }
            } else {
                (pos.x, pos.y)
            };

            let nx = desired_x.clamp(min_x, max_x);
            let ny = desired_y.clamp(min_y, max_y);
            if nx != pos.x || ny != pos.y {
                let _ = bubble.set_position(PhysicalPosition::new(nx, ny));
            }
        }

        let final_base_w = if panel_open {
            ((target_phys_w as f64 / scale) - panel_w).max(BUBBLE_MIN_WIDTH)
        } else {
            target_phys_w as f64 / scale
        };
        let final_base_h = target_phys_h as f64 / scale;
        *BUBBLE_BASE_SIZE.lock().unwrap_or_else(|e| e.into_inner()) = (final_base_w, final_base_h);
        emit_bubble_tail_offset(&app);
        Ok((final_base_w, final_base_h))
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 노트 미리보기 사이드 패널 열기/닫기에 맞춰 말풍선 창 너비를 스마트하게 확장·복원한다.
#[tauri::command]
pub fn set_pet_bubble_side_panel(
    app: AppHandle,
    open: bool,
    panel_width: f64,
) -> Result<String, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<String, String> {
        let panel_w = panel_width.clamp(240.0, 480.0).round();
        let Some(bubble) = app.get_webview_window(BUBBLE_LABEL) else {
            return Err("pet-bubble 창을 찾을 수 없습니다.".into());
        };

        let (base_w, base_h) = *BUBBLE_BASE_SIZE.lock().unwrap_or_else(|e| e.into_inner());
        let (prev_open, prev_panel_w, prev_left) =
            *BUBBLE_SIDE_PANEL.lock().unwrap_or_else(|e| e.into_inner());
        let (work_x, work_y, work_w, work_h, scale) = current_bubble_monitor_area(&app, &bubble)?;

        let margin = (BUBBLE_MARGIN_LOGICAL * scale).round() as i32;
        let max_phys_w = (work_w - margin * 2).max(320);
        let max_phys_h = (work_h - margin * 2).max(360);
        let base_phys_w = ((base_w * scale).round() as i32).min(max_phys_w);
        let panel_phys_w = (panel_w * scale).round() as i32;
        let target_phys_h = ((base_h * scale).round() as i32).min(max_phys_h);

        let pos = bubble
            .outer_position()
            .unwrap_or(PhysicalPosition::new(work_x + margin, work_y + margin));

        let _guard = SuppressFollowGuard::enter();

        if open {
            let total_phys_w = (base_phys_w + panel_phys_w).min(max_phys_w);
            let right_edge = work_x + work_w - margin;
            let fits_right = pos.x + total_phys_w <= right_edge;

            let (side, new_x) = if prev_open {
                // 이미 열려 있는 상태면 기존 방향 유지
                if prev_left {
                    ("left", pos.x.clamp(work_x + margin, (right_edge - total_phys_w).max(work_x + margin)))
                } else {
                    ("right", pos.x.clamp(work_x + margin, (right_edge - total_phys_w).max(work_x + margin)))
                }
            } else if fits_right {
                ("right", pos.x)
            } else {
                // 우측 공간이 부족하면 창을 왼쪽으로 밀고 패널을 좌측에 배치해 본체 위치를 최대한 유지
                let shifted_x = (pos.x - (total_phys_w - base_phys_w))
                    .clamp(work_x + margin, (right_edge - total_phys_w).max(work_x + margin));
                ("left", shifted_x)
            };

            let min_y = work_y + margin;
            let max_y = (work_y + work_h - target_phys_h - margin).max(min_y);
            let new_y = pos.y.clamp(min_y, max_y);

            *BUBBLE_SIDE_PANEL.lock().unwrap_or_else(|e| e.into_inner()) =
                (true, panel_w, side == "left");

            if side == "left" && new_x != pos.x {
                let _ = bubble.set_position(PhysicalPosition::new(new_x, new_y));
            }
            bubble
                .set_size(PhysicalSize::new(total_phys_w as u32, target_phys_h as u32))
                .map_err(|e| e.to_string())?;
            if side == "right" && new_y != pos.y {
                let _ = bubble.set_position(PhysicalPosition::new(new_x, new_y));
            }
            emit_bubble_tail_offset(&app);
            Ok(side.to_string())
        } else {
            *BUBBLE_SIDE_PANEL.lock().unwrap_or_else(|e| e.into_inner()) = (false, 0.0, false);
            let restore_x = if prev_open && prev_left {
                let prev_panel_phys = (prev_panel_w * scale).round() as i32;
                let right_edge = work_x + work_w - margin;
                (pos.x + prev_panel_phys).clamp(work_x + margin, (right_edge - base_phys_w).max(work_x + margin))
            } else {
                let right_edge = work_x + work_w - margin;
                pos.x.clamp(work_x + margin, (right_edge - base_phys_w).max(work_x + margin))
            };

            bubble
                .set_size(PhysicalSize::new(base_phys_w as u32, target_phys_h as u32))
                .map_err(|e| e.to_string())?;
            if restore_x != pos.x {
                let _ = bubble.set_position(PhysicalPosition::new(restore_x, pos.y));
            }
            emit_bubble_tail_offset(&app);
            Ok("closed".to_string())
        }
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// `pet-bubble` 창을 펫 머리 위(공간 부족 시 아래)에 클램핑해 띄운다.
pub fn show_bubble_window(app: &AppHandle) -> Result<(), String> {
    let Some(bubble) = app.get_webview_window(BUBBLE_LABEL) else {
        return Err("pet-bubble 창을 찾을 수 없습니다.".into());
    };
    // v0.7 F49 치명 함정 #2: show()/set_focus()로 포그라운드가 wobble.exe로 바뀌기 전에 1회만 앱 인식 (OFF면 조회 0회)
    crate::app_context::detect_and_emit_on_open(app);

    let rect = *PET_RECT.lock().unwrap_or_else(|e| e.into_inner());
    let rect = match rect {
        Some(r) => r,
        None => fallback_pet_rect(app)?,
    };

    let _guard = SuppressFollowGuard::enter();
    let (base_w, base_h) = *BUBBLE_BASE_SIZE.lock().unwrap_or_else(|e| e.into_inner());
    let (panel_open, panel_w, _) = *BUBBLE_SIDE_PANEL.lock().unwrap_or_else(|e| e.into_inner());
    let scale = rect.scale.max(1.0);
    let margin = (BUBBLE_MARGIN_LOGICAL * scale).round();
    let max_phys_w = (rect.work_w as f64 - margin * 2.0).max(320.0);
    let max_phys_h = (rect.work_h as f64 - margin * 2.0).max(360.0);
    let total_w = if panel_open { base_w + panel_w } else { base_w };
    let bubble_w = (total_w * scale).round().min(max_phys_w);
    let bubble_h = (base_h * scale).round().min(max_phys_h);

    let _ = bubble.set_size(PhysicalSize::new(bubble_w as u32, bubble_h as u32));
    let (pos_x, pos_y) = compute_bubble_position(&rect, bubble_w, bubble_h);
    let _ = bubble.set_position(PhysicalPosition::new(pos_x, pos_y));
    bubble.show().map_err(|e| e.to_string())?;
    let _ = bubble.set_focus();
    emit_bubble_tail_offset(app);
    Ok(())
}

fn fallback_pet_rect(app: &AppHandle) -> Result<PetScreenRect, String> {
    let monitor = app
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "주 모니터 정보를 가져올 수 없습니다.".to_string())?;
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    let pet_h = (96.0 * scale * HEIGHT_RATIO).round();
    Ok(PetScreenRect {
        center_x: area.position.x as f64 + area.size.width as f64 / 2.0,
        top_y: area.position.y as f64 + area.size.height as f64 - pet_h,
        bottom_y: area.position.y as f64 + area.size.height as f64,
        scale,
        work_x: area.position.x,
        work_y: area.position.y,
        work_w: area.size.width as i32,
        work_h: area.size.height as i32,
    })
}

/// 모니터 작업 영역 안에서 말풍선이 잘리지 않도록 좌표를 계산한다.
fn compute_bubble_position(rect: &PetScreenRect, bubble_w: f64, bubble_h: f64) -> (i32, i32) {
    let scale = rect.scale.max(1.0);
    let gap = (BUBBLE_GAP_LOGICAL * scale).round();
    let margin = (BUBBLE_MARGIN_LOGICAL * scale).round();

    let min_x = rect.work_x as f64 + margin;
    let max_x = (rect.work_x as f64 + rect.work_w as f64 - bubble_w - margin).max(min_x);
    let x = (rect.center_x - bubble_w / 2.0).round().clamp(min_x, max_x);

    let min_y = rect.work_y as f64 + margin;
    let max_y = (rect.work_y as f64 + rect.work_h as f64 - bubble_h - margin).max(min_y);
    let above_y = (rect.top_y - bubble_h - gap).round();
    let y = if above_y >= min_y {
        above_y.clamp(min_y, max_y)
    } else {
        // 위쪽 공간이 부족하면 펫 아래쪽으로 플립
        (rect.bottom_y + gap).round().clamp(min_y, max_y)
    };

    (x as i32, y as i32)
}

/// 흔들기 감지 시 커서 위치를 전달한다. (overlay.rs에서 호출)
pub fn notify_shake(cursor: PhysicalPosition<f64>) {
    *SHAKE_AT.lock().unwrap() = Some(cursor);
}

/// 펫을 잡고 있으면 true
pub fn is_held() -> bool {
    HELD.load(Ordering::Relaxed)
}

/// 고정된 말풍선 창이 이동한 위치로 펫이 따라가 앉도록 요청한다.
pub fn follow_bubble_to(x: f64, y: f64) {
    *BUBBLE_FOLLOW.lock().unwrap_or_else(|e| e.into_inner()) = Some(PhysicalPosition::new(x, y));
}

/// 펫 행동 상태
#[derive(Clone, Copy, PartialEq)]
enum Action {
    Idle {
        until: Instant,
    },
    Walk {
        target_x: f64,
    },
    Sit {
        until: Instant,
    },
    Sleep,
    Run {
        target_x: f64,
    },
    /// 고정된 말풍선 창 아래로 달려간 뒤 앉아서 대기
    FollowBubble {
        target_x: f64,
    },
    Cheer {
        until: Instant,
    },
    /// 마우스로 잡힌 상태 (last_shake: 잡은 채 마지막으로 흔든 시각)
    Held {
        last_shake: Option<Instant>,
    },
    /// 놓아서 떨어지는 중 (velocity: 아래 방향 속도, 물리 px/s)
    Fall {
        velocity: f64,
    },
    Land {
        until: Instant,
    },
    /// AI 응답 대기 중
    Thinking,
    /// 포모도로 집중 중
    Focus,
    /// 포모도로 휴식 스트레칭
    Stretch,
}

/// 펫 창에 보내는 표시 상태 (상태 이름과 바라보는 방향)
#[derive(Clone, Copy, PartialEq, Serialize)]
struct PetView {
    state: &'static str,
    facing: i8,
}

/// 대상 모니터 기준 이동 범위 (물리 px)
#[derive(Clone, Copy)]
struct Bounds {
    min_x: f64,
    max_x: f64,
    /// 바닥선 Y (작업 영역 아래 끝)
    floor_y: f64,
    /// 모니터 배율
    scale: f64,
}

/// 바닥선 위에서 움직이는 펫 (좌표는 물리 px)
struct Pet {
    action: Action,
    /// 펫 중심 X
    x: f64,
    /// 펫 발끝 Y (평소에는 바닥선, 잡히거나 떨어질 때만 달라짐)
    y: f64,
    /// 바라보는 방향 (-1 왼쪽, 1 오른쪽)
    facing: i8,
    rng: XorShift,
}

impl Pet {
    /// 바닥선 범위 안의 무작위 위치에서 대기 상태로 시작한다.
    fn new(now: Instant, bounds: &Bounds) -> Self {
        let mut rng = XorShift::seeded();
        let x = rng.range(bounds.min_x, bounds.max_x);
        let until = now + rng.duration_ms(IDLE_MIN_MS, IDLE_MAX_MS);
        Self {
            action: Action::Idle { until },
            x,
            y: bounds.floor_y,
            facing: 1,
            rng,
        }
    }

    /// 잡혀 있거나 떨어지는 중인지 (바닥선 위가 아닌 상태)
    fn is_airborne(&self) -> bool {
        matches!(self.action, Action::Held { .. } | Action::Fall { .. })
    }

    /// 상태 기계를 한 주기 진행한다. 위치가 바뀌었으면 true를 반환한다.
    /// (speed: 초당 물리 px, shake_x: 흔들기 위치, cursor_near: 잠든 펫 근처에 커서가 있는지)
    fn update(
        &mut self,
        now: Instant,
        dt: f64,
        speed: f64,
        bounds: &Bounds,
        shake_x: Option<f64>,
        cursor_near: bool,
    ) -> bool {
        // 흔들기가 오면 커서 아래로 달려간다 (잡혀 있거나 떨어지는 중에는 무시)
        if let Some(x) = shake_x {
            if !self.is_airborne() {
                self.action = Action::Run {
                    target_x: x.clamp(bounds.min_x, bounds.max_x),
                };
            }
        }
        match self.action {
            Action::Idle { until } => {
                if now >= until {
                    self.action = if self.rng.chance(WALK_CHANCE) {
                        Action::Walk {
                            target_x: self.walk_target(bounds),
                        }
                    } else {
                        Action::Sit {
                            until: now + self.rng.duration_ms(SIT_MIN_MS, SIT_MAX_MS),
                        }
                    };
                }
                false
            }
            Action::Sit { until } => {
                if now >= until {
                    self.action = if self.rng.chance(SLEEP_CHANCE) {
                        Action::Sleep
                    } else {
                        self.idle(now)
                    };
                }
                false
            }
            Action::Sleep => {
                if cursor_near {
                    self.action = self.idle(now);
                }
                false
            }
            Action::Walk { target_x } => {
                if self.step_toward(target_x, speed * dt) {
                    self.action = self.idle(now);
                }
                true
            }
            Action::Run { target_x } => {
                if self.step_toward(target_x, speed * RUN_MULTIPLIER * dt) {
                    self.action = Action::Cheer {
                        until: now + CHEER_DURATION,
                    };
                }
                true
            }
            Action::FollowBubble { target_x } => {
                if self.step_toward(target_x, speed * RUN_MULTIPLIER * dt) {
                    self.action = Action::Sit {
                        until: now + Duration::from_secs(30),
                    };
                }
                true
            }
            Action::Cheer { until } => {
                if now >= until {
                    self.action = self.idle(now);
                }
                false
            }
            // 잡힌 위치는 run_loop에서 커서를 따라 갱신
            Action::Held { .. } => true,
            Action::Fall { velocity } => {
                let velocity = velocity + GRAVITY * bounds.scale * dt;
                self.y += velocity * dt;
                self.action = if self.y >= bounds.floor_y {
                    self.y = bounds.floor_y;
                    Action::Land {
                        until: now + LAND_DURATION,
                    }
                } else {
                    Action::Fall { velocity }
                };
                true
            }
            Action::Land { until } => {
                if now >= until {
                    self.action = self.idle(now);
                }
                false
            }
            Action::Thinking | Action::Focus | Action::Stretch => false,
        }
    }

    /// 목표 X로 한 걸음 이동한다. 도착하면 true를 반환한다.
    fn step_toward(&mut self, target_x: f64, step: f64) -> bool {
        let remaining = target_x - self.x;
        if remaining.abs() <= step {
            self.x = target_x;
            return true;
        }
        self.facing = if remaining < 0.0 { -1 } else { 1 };
        self.x += remaining.signum() * step;
        false
    }

    /// 무작위 시간만큼 대기하는 상태를 만든다.
    fn idle(&mut self, now: Instant) -> Action {
        Action::Idle {
            until: now + self.rng.duration_ms(IDLE_MIN_MS, IDLE_MAX_MS),
        }
    }

    /// 현재 위치에서 좌우 무작위 방향으로 일정 거리만큼 걸어갈 목표 X
    fn walk_target(&mut self, bounds: &Bounds) -> f64 {
        let distance = self.rng.range(WALK_MIN, WALK_MAX) * bounds.scale;
        let direction = if self.rng.next() % 2 == 0 { -1.0 } else { 1.0 };
        let mut target_x = self.x + direction * distance;
        // 화면 끝을 넘으면 반대 방향으로 돌아선다
        if target_x < bounds.min_x || target_x > bounds.max_x {
            target_x = self.x - direction * distance;
        }
        target_x.clamp(bounds.min_x, bounds.max_x)
    }

    /// 커서 위치가 펫 몸통(잡기 판정 영역) 안인지 (width/height: 창 크기)
    fn hit(&self, cursor: PhysicalPosition<f64>, width: f64, height: f64) -> bool {
        (cursor.x - self.x).abs() <= width * HIT_HALF_WIDTH
            && cursor.y <= self.y
            && cursor.y >= self.y - height * HIT_HEIGHT
    }

    /// 현재 표시 상태 (dashing: 달리는 중 계속 흔들리고 있는지)
    fn view(&self, now: Instant, dashing: bool) -> PetView {
        PetView {
            state: match self.action {
                Action::Idle { .. } => "idle",
                Action::Walk { .. } => "walk",
                Action::Sit { .. } => "sit",
                Action::Sleep => "sleep",
                Action::Run { .. } | Action::FollowBubble { .. } => {
                    if dashing {
                        "dash"
                    } else {
                        "run"
                    }
                }
                Action::Cheer { .. } => "cheer",
                // 잡은 채 흔든 직후에는 휘청임 표시
                Action::Held { last_shake } => {
                    if last_shake.is_some_and(|shaken| now.duration_since(shaken) < DIZZY_HOLD) {
                        "dizzy"
                    } else {
                        "held"
                    }
                }
                Action::Fall { .. } => "fall",
                Action::Land { .. } => "land",
                Action::Thinking => "thinking",
                Action::Focus => "focus",
                Action::Stretch => "stretch",
            },
            facing: self.facing,
        }
    }
}

/// 외부 crate 없이 쓰는 간단한 의사 난수 생성기 (행동 무작위화 용도)
struct XorShift(u64);

impl XorShift {
    /// 현재 시각으로 시드를 만든다.
    fn seeded() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(nanos | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    /// [min, max) 범위의 실수
    fn range(&mut self, min: f64, max: f64) -> f64 {
        if max <= min {
            return min;
        }
        let unit = (self.next() >> 11) as f64 / (1u64 << 53) as f64;
        min + (max - min) * unit
    }

    /// percent% 확률로 true
    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    /// [min_ms, max_ms) 범위의 시간
    fn duration_ms(&mut self, min_ms: u64, max_ms: u64) -> Duration {
        Duration::from_millis(self.range(min_ms as f64, max_ms as f64) as u64)
    }
}

/// 모니터 작업 영역 기준 이동 범위와 펫 창 크기(물리 px 너비·높이)를 계산한다.
fn monitor_bounds(monitor: &Monitor, pet_size: u32) -> (Bounds, f64, f64) {
    let scale = monitor.scale_factor();
    let area = monitor.work_area();
    // 창 크기: 설정 크기(논리 px) × 배율, 높이는 점프 여유 포함
    let width = (pet_size as f64 * scale).round();
    let height = (width * HEIGHT_RATIO).round();
    // 바닥선: 작업 영역(작업표시줄 제외)의 아래 끝, X는 창이 화면 밖으로 나가지 않는 범위
    let bounds = Bounds {
        min_x: area.position.x as f64 + width / 2.0,
        max_x: area.position.x as f64 + area.size.width as f64 - width / 2.0,
        floor_y: area.position.y as f64 + area.size.height as f64,
        scale,
    };
    (bounds, width, height)
}

/// 두 모니터 작업 영역이 가로로 겹치는지 (위아래로 놓인 배치)
fn overlaps_x(a: &Monitor, b: &Monitor) -> bool {
    let (a, b) = (a.work_area(), b.work_area());
    let a_end = a.position.x + a.size.width as i32;
    let b_end = b.position.x + b.size.width as i32;
    a.position.x < b_end && b.position.x < a_end
}

/// 옆 모니터의 들어오는 쪽 가장자리에 펫을 놓고 흔든 곳까지 계속 달려가게 한다.
fn enter_monitor(pet: &mut Pet, target: &Monitor, point: PhysicalPosition<f64>, pet_size: u32) {
    let (bounds, _, _) = monitor_bounds(target, pet_size);
    let toward_right = target.position().x as f64 > pet.x;
    pet.x = if toward_right { bounds.min_x } else { bounds.max_x };
    pet.y = bounds.floor_y;
    pet.facing = if toward_right { 1 } else { -1 };
    pet.action = Action::Run {
        target_x: point.x.clamp(bounds.min_x, bounds.max_x),
    };
}

/// 위아래로 놓인 모니터는 걸어갈 길이 없으므로, 대상 모니터 위쪽 흔든 곳에서 떨어지게 한다.
fn drop_in(pet: &mut Pet, target: &Monitor, point: PhysicalPosition<f64>, pet_size: u32) {
    let (bounds, _, height) = monitor_bounds(target, pet_size);
    pet.x = point.x.clamp(bounds.min_x, bounds.max_x);
    pet.y = target.work_area().position.y as f64 + height;
    pet.action = Action::Fall { velocity: 0.0 };
}

/// 놓아 둔 위치를 저장한다. (실패해도 동작에는 영향 없음)
fn save_home(app: &AppHandle, point: PhysicalPosition<f64>) {
    let _ = settings::write_store(app, HOME_STORE_KEY, &(point.x, point.y));
}

/// 펫 창을 클릭 통과로 설정하고 이동 스레드를 시작한다.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let window = app
        .get_webview_window(PET_LABEL)
        .expect("pet 창이 tauri.conf.json에 정의되어 있어야 합니다");
    window.set_ignore_cursor_events(true)?;

    // 펫 창 화면이 준비되면(새로고침 포함) 현재 상태를 다시 보낸다
    app.listen_any("pet-ready", |_| RESYNC.store(true, Ordering::Relaxed));
    // 펫 창에서 누르면 잡기, 떼면 놓기
    app.listen_any("pet-grab", |_| GRAB.store(true, Ordering::Relaxed));
    app.listen_any("pet-release", |_| RELEASE.store(true, Ordering::Relaxed));

    let app_handle = app.clone();
    thread::spawn(move || run_loop(app_handle, window));
    Ok(())
}

/// 펫 설정을 주기적으로 확인하고, 켜져 있으면 대상 모니터 작업 영역 바닥선 위에서 펫을 움직인다.
/// 대상 모니터: 마지막으로 놓은(또는 걸어가 도착한) 모니터, 없으면 주 모니터.
/// 펫 몸통에 커서가 올라가면 클릭 통과를 풀어 잡을 수 있게 하고, 전체 화면 앱 실행 중에는 숨긴다.
fn run_loop(app: AppHandle, window: WebviewWindow) {
    let mut pet: Option<Pet> = None; // None = 숨김 상태
    let mut last_view: Option<PetView> = None;
    let mut last_size: Option<PhysicalSize<u32>> = None;
    let mut last_tick = Instant::now();
    let mut fullscreen = false;
    let mut fullscreen_checked: Option<Instant> = None;
    // 잡은 채 흔드는지 판별 (민감도는 커서 흔들기 설정을 그대로 사용)
    let mut shaker = ShakeDetector::new(ShakeConfig::from_sensitivity(5));
    // 클릭을 받는 중인지 (false = 클릭 통과)
    let mut interactive = false;
    // 마지막으로 놓은 위치 (해당 모니터에 머물기 위함, 저장해 두고 재시작 후에도 사용)
    let mut home_point = settings::read_store::<Option<(f64, f64)>>(&app, HOME_STORE_KEY)
        .map(|(x, y)| PhysicalPosition::new(x, y));
    // 다른 모니터로 가는 중일 때의 목적지 (흔든 위치)
    let mut trip: Option<PhysicalPosition<f64>> = None;
    // 마지막으로 흔들기 알림을 받은 시각 (전력 질주 판단용)
    let mut last_shake_at: Option<Instant> = None;
    let mut tick = TICK;

    loop {
        thread::sleep(tick);
        let now = Instant::now();
        let dt = now.duration_since(last_tick).as_secs_f64().min(MAX_DT);
        last_tick = now;
        // 펫이 꺼져 있을 때 들어온 흔들기·잡기·놓기·말풍선 추적 요청은 버린다 (주기 시작 시 항상 소비)
        let shake = SHAKE_AT.lock().unwrap().take();
        let bubble_follow = BUBBLE_FOLLOW.lock().unwrap_or_else(|e| e.into_inner()).take();
        let grab = GRAB.swap(false, Ordering::Relaxed);
        let release = RELEASE.swap(false, Ordering::Relaxed);

        let is_pro = app.state::<EntitlementState>().is_pro();
        let settings = app.state::<SettingsState>().effective_pet_settings(is_pro);
        // 전체 화면 앱 실행 중이면 펫을 숨김 (펫이 켜져 있을 때만 1초마다 확인)
        if settings.pet_enabled && settings.pet_hide_fullscreen {
            if fullscreen_checked
                .is_none_or(|checked| now.duration_since(checked) >= FULLSCREEN_CHECK)
            {
                fullscreen = fullscreen::is_active();
                fullscreen_checked = Some(now);
            }
        } else {
            fullscreen = false;
            // 다시 켜면 바로 확인하도록 시각 초기화
            fullscreen_checked = None;
        }
        if !settings.pet_enabled || fullscreen {
            // 꺼져 있으면 느리게 확인 (전체 화면으로 숨긴 동안은 복귀 확인을 위해 기본 주기 유지)
            tick = if settings.pet_enabled { TICK } else { OFF_TICK };
            if pet.take().is_some() {
                let _ = window.hide();
                last_view = None;
                *PET_RECT.lock().unwrap_or_else(|e| e.into_inner()) = None;
            }
            // 잡기 상태·클릭 통과·이동 계획 초기화 (머물던 모니터는 유지)
            HELD.store(false, Ordering::Relaxed);
            trip = None;
            if interactive {
                let _ = window.set_ignore_cursor_events(true);
                interactive = false;
            }
            continue;
        }
        tick = TICK;

        let cursor = app.cursor_position().ok();
        // 펫을 둘 모니터 (놓아 둔 모니터, 못 찾으면 주 모니터)
        let monitor = home_point
            .and_then(|point| app.monitor_from_point(point.x, point.y).ok().flatten())
            .or_else(|| app.primary_monitor().ok().flatten());
        let Some(monitor) = monitor else {
            continue;
        };
        let (bounds, width, height) = monitor_bounds(&monitor, settings.pet_size);
        let scale = bounds.scale;
        let size = PhysicalSize::new(width as u32, height as u32);
        let resized = last_size != Some(size);
        if resized {
            let _ = window.set_size(size);
            last_size = Some(size);
        }

        let appeared = pet.is_none();
        let current = pet.get_or_insert_with(|| Pet::new(now, &bounds));

        // 잡기 요청: 어떤 상태든 잡힘으로 전환 (드래그 중 말풍선은 일시 숨김)
        if grab && !matches!(current.action, Action::Held { .. }) {
            current.action = Action::Held { last_shake: None };
            HELD.store(true, Ordering::Relaxed);
            shaker.reset();
            trip = None;
            let _ = hide_pet_bubble(app.clone());
        }

        // 외부 표정 전환 요청 반영 (잡혀 있거나 낙하 중에는 무시)
        if let Some(mood) = MOOD_REQUEST.lock().unwrap_or_else(|e| e.into_inner()).take() {
            if !current.is_airborne() {
                current.action = match mood {
                    PetMood::Idle => current.idle(now),
                    PetMood::Thinking => Action::Thinking,
                    PetMood::Focus => Action::Focus,
                    PetMood::Stretch => Action::Stretch,
                    PetMood::Cheer => Action::Cheer {
                        until: now + CHEER_DURATION,
                    },
                };
            }
        }

        let mut jumped = false;
        if let Action::Held { last_shake } = current.action {
            if let Some(cursor) = cursor {
                // 놓기: 놓기 이벤트가 왔거나 버튼이 떼어진 것이 확인되면 그 자리에서 낙하
                if release || mouse::is_button_down() == Some(false) {
                    current.action = Action::Fall { velocity: 0.0 };
                    HELD.store(false, Ordering::Relaxed);
                    home_point = Some(cursor);
                    save_home(&app, cursor);
                } else {
                    // 목덜미를 잡힌 듯 커서에 매달려 따라감 (화면 경계 제한 없음)
                    current.x = cursor.x;
                    current.y = cursor.y + height * (1.0 - HOLD_ANCHOR);
                    shaker.set_config(app.state::<SettingsState>().shake_params().0);
                    let shaking = shaker.push(now, cursor.x, cursor.y);
                    current.action = Action::Held {
                        last_shake: if shaking { Some(now) } else { last_shake },
                    };
                }
            }
        } else {
            // X는 모니터 범위 안으로, 바닥 위 상태면 Y는 바닥선으로 맞춤 (모니터·작업 영역이 바뀐 경우)
            let clamped_x = current.x.clamp(bounds.min_x, bounds.max_x);
            jumped = clamped_x != current.x;
            current.x = clamped_x;
            if !current.is_airborne() && current.y != bounds.floor_y {
                current.y = bounds.floor_y;
                jumped = true;
            }
        }

        let shake = shake.filter(|_| settings.pet_follow_shake && !current.is_airborne());
        if shake.is_some() {
            last_shake_at = Some(now);
        }
        // 달려오는 중 계속 흔들면 전력 질주 (흔들기를 멈추면 원래 달리기 속도)
        let dashing = last_shake_at.is_some_and(|at| now.duration_since(at) < DASH_WINDOW);
        let speed = (40.0 + 16.0 * settings.pet_speed as f64)
            * scale
            * if dashing { DASH_MULTIPLIER } else { 1.0 };
        let mut shake_x = shake.map(|point| point.x);
        if let Some(point) = shake {
            trip = None;
            // 다른 모니터에서 흔들면 그 모니터로 이동
            let target = app
                .monitor_from_point(point.x, point.y)
                .ok()
                .flatten()
                .filter(|target| target.position() != monitor.position());
            if let Some(target) = target {
                if overlaps_x(&target, &monitor) {
                    // 위아래 배치: 대상 모니터 위쪽에서 떨어짐 (다음 주기부터 대상 모니터 기준으로 계산)
                    drop_in(current, &target, point, settings.pet_size);
                    home_point = Some(point);
                    save_home(&app, point);
                    continue;
                }
                // 좌우 배치: 이 모니터의 그쪽 끝까지 달려간 뒤 옆 모니터로 넘어감
                let toward_right = target.position().x > monitor.position().x;
                shake_x = Some(if toward_right { bounds.max_x } else { bounds.min_x });
                trip = Some(point);
            }
        }
        if let Some(point) = bubble_follow.filter(|_| !current.is_airborne()) {
            let target = app
                .monitor_from_point(point.x, point.y)
                .ok()
                .flatten()
                .filter(|t| t.position() != monitor.position());
            if let Some(target) = target {
                let (t_bounds, _, _) = monitor_bounds(&target, settings.pet_size);
                current.x = point.x.clamp(t_bounds.min_x, t_bounds.max_x);
                current.y = t_bounds.floor_y;
                current.action = Action::Sit {
                    until: now + Duration::from_secs(30),
                };
                home_point = Some(point);
                save_home(&app, point);
                continue;
            }
            current.action = Action::FollowBubble {
                target_x: point.x.clamp(bounds.min_x, bounds.max_x),
            };
        }
        // 잠들어 있을 때 커서가 가까이 오면 깨움
        let cursor_near = matches!(current.action, Action::Sleep)
            && cursor.is_some_and(|cursor| {
                (cursor.x - current.x).abs() < width * WAKE_DISTANCE_RATIO
                    && cursor.y > bounds.floor_y - height * 2.0
            });
        let moved = current.update(now, dt, speed, &bounds, shake_x, cursor_near);

        // 화면 끝에 도착하면(달리기 완료 → 환호) 옆 모니터 가장자리로 넘어가 계속 달림
        if let Some(point) = trip {
            if matches!(current.action, Action::Cheer { .. }) {
                trip = None;
                if let Some(target) = app.monitor_from_point(point.x, point.y).ok().flatten() {
                    enter_monitor(current, &target, point, settings.pet_size);
                    home_point = Some(point);
                    save_home(&app, point);
                    // 창 크기·위치는 다음 주기에 대상 모니터 기준으로 맞춤
                    continue;
                }
            }
        }

        // 정지 중에는 창 이동을 생략해 부하를 줄인다
        if moved || appeared || resized || jumped {
            let pos_x = (current.x - width / 2.0).round() as i32;
            let pos_y = (current.y - height).round() as i32;
            let _ = window.set_position(PhysicalPosition::new(pos_x, pos_y));
        }
        // 말풍선 자동 배치용 현재 펫 화면 좌표 갱신
        let area = monitor.work_area();
        *PET_RECT.lock().unwrap_or_else(|e| e.into_inner()) = Some(PetScreenRect {
            center_x: current.x,
            top_y: current.y - height,
            bottom_y: current.y,
            scale,
            work_x: area.position.x,
            work_y: area.position.y,
            work_w: area.size.width as i32,
            work_h: area.size.height as i32,
        });
        if appeared {
            let _ = window.show();
        }

        // 고스트 모드면 항상 클릭 통과, 아니면 펫 몸통 위이거나 잡고 있을 때만 클릭 수신
        let want_interactive = !GHOST_MODE.load(Ordering::Relaxed)
            && (is_held() || cursor.is_some_and(|cursor| current.hit(cursor, width, height)));
        if want_interactive != interactive {
            let _ = window.set_ignore_cursor_events(!want_interactive);
            interactive = want_interactive;
        }

        // 표시 상태는 바뀌었을 때(또는 창이 다시 준비됐을 때)만 보낸다
        let view = current.view(now, dashing);
        if last_view != Some(view) || RESYNC.swap(false, Ordering::Relaxed) {
            let _ = app.emit_to(PET_LABEL, "pet-state", view);
            last_view = Some(view);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_bubble_position_places_above_and_flips_or_clamps_within_work_area() {
        // 일반 위치: 펫 머리 위(top_y - bubble_h - gap)에 중앙 정렬
        let normal = PetScreenRect {
            center_x: 960.0,
            top_y: 900.0,
            bottom_y: 1000.0,
            scale: 1.0,
            work_x: 0,
            work_y: 0,
            work_w: 1920,
            work_h: 1040,
        };
        assert_eq!(compute_bubble_position(&normal, 400.0, 480.0), (760, 412));

        // 상단 공간 부족 시 펫 아래쪽으로 플립 (bottom_y + gap)
        let near_top = PetScreenRect {
            center_x: 960.0,
            top_y: 120.0,
            bottom_y: 220.0,
            scale: 1.0,
            work_x: 0,
            work_y: 0,
            work_w: 1920,
            work_h: 1040,
        };
        assert_eq!(compute_bubble_position(&near_top, 400.0, 480.0), (760, 228));

        // 우측 가장자리 클램핑: max_x = 1920 - 400 - 8 = 1512
        let near_right = PetScreenRect {
            center_x: 1880.0,
            top_y: 900.0,
            bottom_y: 1000.0,
            scale: 1.0,
            work_x: 0,
            work_y: 0,
            work_w: 1920,
            work_h: 1040,
        };
        assert_eq!(compute_bubble_position(&near_right, 400.0, 480.0), (1512, 412));
    }
}
