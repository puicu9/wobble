use tauri::image::Image;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::license::EntitlementState;
use crate::{settings, tray};

const STORE_KEY: &str = "app_icon";
const SETTINGS_LABEL: &str = "settings";
/// 트레이 아이콘 id (tray.rs에서 등록할 때도 사용)
pub const TRAY_ID: &str = "main";
/// 기본 아이콘 (빌드 시 exe·바로가기 아이콘과 같은 N2-a)
pub const DEFAULT_ICON: &str = "n2a";

/// 선택 가능한 아이콘 (키, 한국어 이름, 영어 이름)
pub const ICONS: [(&str, &str, &str); 4] = [
    ("n2", "뒤돌아보는 누룽이", "Peek Nurungi"),
    ("n2a", "헤헤 누룽이", "Happy Nurungi"),
    ("n2b", "붕붕 꼬리", "Wagging Tail"),
    ("n2c", "옷 입은 누룽이", "Cozy Nurungi"),
];

// 트레이 PNG: Windows 트레이는 32px, macOS 메뉴바는 64px
#[cfg(target_os = "macos")]
macro_rules! tray_png {
    ($k:literal) => {
        include_bytes!(concat!("../icons/variants/", $k, "-tray64.png"))
    };
}
#[cfg(not(target_os = "macos"))]
macro_rules! tray_png {
    ($k:literal) => {
        include_bytes!(concat!("../icons/variants/", $k, "-tray32.png"))
    };
}
// 창(작업표시줄) PNG: 배경 있는 앱 아이콘 128px
macro_rules! app_png {
    ($k:literal) => {
        include_bytes!(concat!("../icons/variants/", $k, "-app128.png"))
    };
}

/// 저장된 아이콘 키 원본을 불러온다. (Pro 해제·만료 시에도 저장값은 보존)
pub fn load_stored(app: &AppHandle) -> String {
    let icon_key = settings::read_store::<String>(app, STORE_KEY);
    if is_valid(&icon_key) {
        icon_key
    } else {
        DEFAULT_ICON.into()
    }
}

/// 엔타이틀먼트에 따라 실제로 표시할 아이콘 키를 반환한다. (비Pro 시 n2a 폴백, V19)
pub fn effective_icon(app: &AppHandle, is_pro: bool) -> String {
    if is_pro {
        load_stored(app)
    } else {
        DEFAULT_ICON.into()
    }
}

/// 현재 저장된 아이콘 키 조회 (S10 미리보기·선택 카드용)
#[tauri::command]
pub fn get_app_icon(app: AppHandle) -> String {
    load_stored(&app)
}

/// 아이콘 변경 (Pro 전용, 설정 창에서 호출)
#[tauri::command(rename_all = "snake_case")]
pub fn set_app_icon(
    app: AppHandle,
    entitlement: State<'_, EntitlementState>,
    icon_key: String,
) -> Result<String, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<String, String> {
        if !entitlement.is_pro() {
            return Err("PRO_REQUIRED:app_icon".into());
        }
        select(&app, &icon_key)?;
        Ok(icon_key)
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 엔타이틀먼트 변동 시 트레이·설정 창 아이콘을 즉시 동기화한다.
pub fn sync_icon(app: &AppHandle, is_pro: bool) {
    let icon_key = effective_icon(app, is_pro);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(image) = tray_image(&icon_key) {
            let _ = tray.set_icon(Some(image));
        }
    }
    apply_window(app, &icon_key);
    tray::check_icon(app, &icon_key);
}

/// 아이콘을 바꿔 저장하고 트레이·설정 창·트레이 메뉴 체크에 즉시 반영한다. (트레이 메뉴·설정 창 공통)
pub fn select(app: &AppHandle, icon_key: &str) -> Result<(), String> {
    if !is_valid(icon_key) {
        return Err(format!("알 수 없는 아이콘: {icon_key}"));
    }
    settings::write_store(app, STORE_KEY, &icon_key)?;

    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let image = tray_image(icon_key).map_err(|e| e.to_string())?;
        tray.set_icon(Some(image)).map_err(|e| e.to_string())?;
    }
    apply_window(app, icon_key);
    tray::check_icon(app, icon_key);
    // 열려 있는 설정 창의 선택 표시도 맞추도록 알림
    let _ = app.emit("app-icon-changed", icon_key);
    Ok(())
}

/// 트레이용 이미지(배경 없음)를 만든다.
pub fn tray_image(icon_key: &str) -> tauri::Result<Image<'static>> {
    let bytes: &'static [u8] = match icon_key {
        "n2" => tray_png!("n2"),
        "n2b" => tray_png!("n2b"),
        "n2c" => tray_png!("n2c"),
        _ => tray_png!("n2a"),
    };
    Image::from_bytes(bytes)
}

/// 설정 창(작업표시줄) 아이콘을 바꾼다. 실패해도 앱 동작에는 영향이 없으므로 무시한다.
pub fn apply_window(app: &AppHandle, icon_key: &str) {
    let bytes: &'static [u8] = match icon_key {
        "n2" => app_png!("n2"),
        "n2b" => app_png!("n2b"),
        "n2c" => app_png!("n2c"),
        _ => app_png!("n2a"),
    };
    if let (Some(window), Ok(image)) = (
        app.get_webview_window(SETTINGS_LABEL),
        Image::from_bytes(bytes),
    ) {
        let _ = window.set_icon(image);
    }
}

/// 선택 가능한 아이콘 키인지 검사한다.
fn is_valid(icon_key: &str) -> bool {
    ICONS.iter().any(|(key, _, _)| *key == icon_key)
}
