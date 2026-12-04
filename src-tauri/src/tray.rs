use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Listener, Manager};
use tauri_plugin_autostart::ManagerExt;

use crate::app_icon;
use crate::overlay;
use crate::settings::{self, SettingsState};

const SETTINGS_LABEL: &str = "settings";

/// 트레이 아이콘과 메뉴(설정 열기, 일시정지, 펫 보이기, 자동 실행, 종료)를 등록한다.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    let settings_item = MenuItem::with_id(app, "settings", "설정 열기", true, None::<&str>)?;
    let pause_item = CheckMenuItem::with_id(app, "pause", "일시정지", true, false, None::<&str>)?;
    let pet_enabled = app.state::<SettingsState>().pet_settings().pet_enabled;
    let pet_item =
        CheckMenuItem::with_id(app, "pet", "펫 보이기", true, pet_enabled, None::<&str>)?;
    // 설정 창에서 펫 표시를 바꿔도 트레이 체크 표시를 맞춤
    let pet_sync_item = pet_item.clone();
    let pet_sync_app = app.clone();
    app.listen_any("pet-settings-changed", move |_| {
        let enabled = pet_sync_app.state::<SettingsState>().pet_settings().pet_enabled;
        let _ = pet_sync_item.set_checked(enabled);
    });
    // 자동 실행 여부는 OS 등록 상태를 그대로 읽어 표시 (기본 꺼짐)
    let autostart_on = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart_item = CheckMenuItem::with_id(
        app,
        "autostart",
        "시작 시 자동 실행",
        true,
        autostart_on,
        None::<&str>,
    )?;
    let icon_key = app_icon::load(app);
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "종료", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &settings_item,
            &pause_item,
            &pet_item,
            &autostart_item,
            &separator,
            &quit_item,
        ],
    )?;

    let builder = TrayIconBuilder::with_id(app_icon::TRAY_ID)
        .tooltip("Wobble")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "settings" => show_settings(app),
            // 체크 상태는 클릭 시 자동으로 바뀌므로 바뀐 값을 그대로 반영
            "pause" => overlay::set_paused(pause_item.is_checked().unwrap_or(false)),
            "pet" => {
                // 체크 표시가 아니라 실제 상태를 기준으로 전환 (어긋나 있어도 한 번에 바뀌도록)
                let enabled = !app.state::<SettingsState>().pet_settings().pet_enabled;
                let _ = settings::set_pet_enabled(app, enabled);
                let _ = pet_item.set_checked(enabled);
            }
            "autostart" => set_autostart(app, autostart_item.is_checked().unwrap_or(false)),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            // 트레이 아이콘을 왼쪽 클릭하면 설정 창 열기
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_settings(tray.app_handle());
            }
        });

    builder.icon(app_icon::tray_image(&icon_key)?).build(app)?;
    // 설정 창(작업표시줄)도 저장된 아이콘으로 맞춤
    app_icon::apply_window(app, &icon_key);
    Ok(())
}

/// 아이콘 메뉴에서 선택된 항목만 체크한다. (v0.1에서는 트레이 아이콘 하위 메뉴를 숨겨 미사용)
pub fn check_icon(_app: &AppHandle, _icon_key: &str) {}

/// OS 시작 시 자동 실행을 켜거나 끈다. (실패 시 로그만 남김)
fn set_autostart(app: &AppHandle, enabled: bool) {
    let autolaunch = app.autolaunch();
    let result = if enabled {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    if let Err(error) = result {
        eprintln!("자동 실행 설정 실패: {error}");
    }
}

/// 설정 창을 표시하고 앞으로 가져온다.
pub fn show_settings(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(SETTINGS_LABEL) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
