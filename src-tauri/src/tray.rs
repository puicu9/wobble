use std::sync::Mutex;

use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Listener, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

use crate::app_icon;
use crate::license::{self, EntitlementState};
use crate::overlay;
use crate::pet;
use crate::settings::{self, SettingsState};

const SETTINGS_LABEL: &str = "settings";
const ICON_ID_PREFIX: &str = "icon:";

/// 현재 활성 트레이 메뉴 항목 핸들 (언어·엔타이틀먼트 변경 시 재구성, 상태 변경 시 체크 동기화)
struct TrayHandles {
    pause_item: CheckMenuItem<Wry>,
    pet_item: CheckMenuItem<Wry>,
    ghost_item: CheckMenuItem<Wry>,
    autostart_item: CheckMenuItem<Wry>,
    icon_items: Vec<CheckMenuItem<Wry>>,
}

struct TrayMenuState(Mutex<Option<TrayHandles>>);

struct TrayLabels {
    settings: &'static str,
    pause: &'static str,
    pet: &'static str,
    ghost: &'static str,
    autostart: &'static str,
    icon_menu: &'static str,
    quit: &'static str,
    tooltip: &'static str,
}

fn labels_for(lang: &str, is_pro: bool) -> TrayLabels {
    if lang == "ko" {
        TrayLabels {
            settings: "설정 열기",
            pause: "일시정지",
            pet: "펫 보이기",
            ghost: "고스트 모드 (Ctrl+Shift+G)",
            autostart: "시작 시 자동 실행",
            icon_menu: "아이콘",
            quit: "종료",
            tooltip: if is_pro { "Wobble Pro" } else { "Wobble" },
        }
    } else {
        TrayLabels {
            settings: "Open Settings",
            pause: "Pause",
            pet: "Show Pet",
            ghost: "Ghost Mode (Ctrl+Shift+G)",
            autostart: "Launch at Startup",
            icon_menu: "Icon",
            quit: "Exit",
            tooltip: if is_pro { "Wobble Pro" } else { "Wobble" },
        }
    }
}

/// 현재 언어와 Pro 여부에 맞는 트레이 메뉴와 핸들을 생성한다.
fn build_menu(app: &AppHandle) -> tauri::Result<(Menu<Wry>, TrayHandles, &'static str)> {
    let lang = app.state::<SettingsState>().language_info().resolved;
    // 고스트 모드 변경 시 트레이 체크 표시 동기화
    let ghost_sync_app = app.clone();
    app.listen_any("ghost-mode-changed", move |_| {
        let on = pet::get_ghost_mode();
        if let Some(state) = ghost_sync_app.try_state::<TrayMenuState>() {
            if let Some(handles) = state.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                let _ = handles.ghost_item.set_checked(on);
            }
        }
    });

    let is_pro = app.state::<EntitlementState>().is_pro();
    // 라이선스 기능 OFF이면 툴팁에 "Pro" 표기를 하지 않는다
    let labels = labels_for(&lang, is_pro && license::LICENSING_ENABLED);

    let settings_item = MenuItem::with_id(app, "settings", labels.settings, true, None::<&str>)?;
    let pause_item = CheckMenuItem::with_id(
        app,
        "pause",
        labels.pause,
        true,
        overlay::is_paused(),
        None::<&str>,
    )?;
    let pet_enabled = app.state::<SettingsState>().pet_settings().pet_enabled;
    let pet_item = CheckMenuItem::with_id(app, "pet", labels.pet, true, pet_enabled, None::<&str>)?;
    let ghost_item = CheckMenuItem::with_id(
        app,
        "ghost",
        labels.ghost,
        true,
        pet::get_ghost_mode(),
        None::<&str>,
    )?;
    let autostart_on = app.autolaunch().is_enabled().unwrap_or(false);
    let autostart_item = CheckMenuItem::with_id(
        app,
        "autostart",
        labels.autostart,
        true,
        autostart_on,
        None::<&str>,
    )?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", labels.quit, true, None::<&str>)?;

    let icon_key = app_icon::effective_icon(app, is_pro);
    let mut icon_items = Vec::new();

    let menu = if is_pro {
        let mut icon_refs: Vec<&dyn IsMenuItem<Wry>> = Vec::with_capacity(app_icon::ICONS.len());
        for (key, ko_name, en_name) in app_icon::ICONS {
            let name = if lang == "ko" { ko_name } else { en_name };
            let item = CheckMenuItem::with_id(
                app,
                format!("{ICON_ID_PREFIX}{key}"),
                name,
                true,
                key == icon_key,
                None::<&str>,
            )?;
            icon_items.push(item);
        }
        for item in &icon_items {
            icon_refs.push(item);
        }
        let icon_submenu = Submenu::with_items(app, labels.icon_menu, true, &icon_refs)?;
        Menu::with_items(
            app,
            &[
                &settings_item,
                &pause_item,
                &pet_item,
                &ghost_item,
                &autostart_item,
                &icon_submenu,
                &separator,
                &quit_item,
            ],
        )?
    } else {
        Menu::with_items(
            app,
            &[
                &settings_item,
                &pause_item,
                &pet_item,
                &ghost_item,
                &autostart_item,
                &separator,
                &quit_item,
            ],
        )?
    };

    let handles = TrayHandles {
        pause_item,
        pet_item,
        ghost_item,
        autostart_item,
        icon_items,
    };
    Ok((menu, handles, labels.tooltip))
}

/// 트레이 아이콘과 메뉴(설정 열기, 일시정지, 펫 보이기, 자동 실행, [Pro] 아이콘, 종료)를 등록한다.
pub fn init(app: &AppHandle) -> tauri::Result<()> {
    app.manage(TrayMenuState(Mutex::new(None)));
    let (menu, handles, tooltip) = build_menu(app)?;
    *app.state::<TrayMenuState>()
        .0
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(handles);

    // 설정 창에서 펫 표시를 바꿔도 트레이 체크 표시를 맞춤
    let pet_sync_app = app.clone();
    app.listen_any("pet-settings-changed", move |_| {
        let enabled = pet_sync_app
            .state::<SettingsState>()
            .pet_settings()
            .pet_enabled;
        if let Some(state) = pet_sync_app.try_state::<TrayMenuState>() {
            if let Some(handles) = state.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                let _ = handles.pet_item.set_checked(enabled);
            }
        }
    });

    // 고스트 모드 변경 시 트레이 체크 표시 동기화
    let ghost_sync_app = app.clone();
    app.listen_any("ghost-mode-changed", move |_| {
        let on = pet::get_ghost_mode();
        if let Some(state) = ghost_sync_app.try_state::<TrayMenuState>() {
            if let Some(handles) = state.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                let _ = handles.ghost_item.set_checked(on);
            }
        }
    });

    let is_pro = app.state::<EntitlementState>().is_pro();
    let icon_key = app_icon::effective_icon(app, is_pro);
    let builder = TrayIconBuilder::with_id(app_icon::TRAY_ID)
        .tooltip(tooltip)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| {
            let id = event.id().as_ref();
            if let Some(key) = id.strip_prefix(ICON_ID_PREFIX) {
                if app.state::<EntitlementState>().is_pro() {
                    let _ = app_icon::select(app, key);
                }
                return;
            }
            match id {
                "settings" => show_settings(app),
                "pause" => {
                    let checked = app
                        .try_state::<TrayMenuState>()
                        .and_then(|s| {
                            s.0.lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .as_ref()
                                .and_then(|h| h.pause_item.is_checked().ok())
                        })
                        .unwrap_or(false);
                    overlay::set_paused(checked);
                }
                "pet" => {
                    let enabled = !app.state::<SettingsState>().pet_settings().pet_enabled;
                    let _ = settings::set_pet_enabled(app, enabled);
                    if let Some(state) = app.try_state::<TrayMenuState>() {
                        if let Some(handles) =
                            state.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
                        {
                            let _ = handles.pet_item.set_checked(enabled);
                        }
                    }
                }
                "ghost" => {
                    let next = pet::toggle_ghost_mode(app.clone());
                    if let Some(state) = app.try_state::<TrayMenuState>() {
                        if let Some(handles) =
                            state.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
                        {
                            let _ = handles.ghost_item.set_checked(next);
                        }
                    }
                }
                "autostart" => {
                    let checked = app
                        .try_state::<TrayMenuState>()
                        .and_then(|s| {
                            s.0.lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .as_ref()
                                .and_then(|h| h.autostart_item.is_checked().ok())
                        })
                        .unwrap_or(false);
                    set_autostart(app, checked);
                }
                "quit" => app.exit(0),
                _ => {}
            }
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
    // 설정 창(작업표시줄)도 유효 아이콘으로 맞춤
    app_icon::apply_window(app, &icon_key);
    Ok(())
}

/// 언어 또는 엔타이틀먼트 변경 시 트레이 메뉴와 툴팁을 즉시 재구성한다.
pub fn refresh_menu(app: &AppHandle) {
    let Some(tray) = app.tray_by_id(app_icon::TRAY_ID) else {
        return;
    };
    let Ok((menu, handles, tooltip)) = build_menu(app) else {
        return;
    };
    if let Some(state) = app.try_state::<TrayMenuState>() {
        *state.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(handles);
    }
    let _ = tray.set_menu(Some(menu));
    let _ = tray.set_tooltip(Some(tooltip));
}

/// 아이콘 메뉴에서 선택된 항목만 체크한다. (트레이 메뉴·설정 창 공통)
pub fn check_icon(app: &AppHandle, icon_key: &str) {
    let Some(state) = app.try_state::<TrayMenuState>() else {
        return;
    };
    let guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    let Some(handles) = guard.as_ref() else {
        return;
    };
    let selected_id = format!("{ICON_ID_PREFIX}{icon_key}");
    for item in &handles.icon_items {
        let _ = item.set_checked(item.id().as_ref() == selected_id);
    }
}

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

/// 일시정지 트레이 메뉴 체크 상태를 현재 오버레이 상태와 동기화한다.
pub fn sync_pause(app: &AppHandle, paused: bool) {
    let Some(state) = app.try_state::<TrayMenuState>() else {
        return;
    };
    let guard = state.0.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(handles) = guard.as_ref() {
        let _ = handles.pause_item.set_checked(paused);
    }
}

/// 커서 효과 일시정지를 토글하고 새 상태를 반환한다.
#[tauri::command]
pub fn toggle_pause(app: AppHandle) -> bool {
    let next = !overlay::is_paused();
    overlay::set_paused(next);
    sync_pause(&app, next);
    next
}

/// 설정 창을 열어 포커스한다.
#[tauri::command]
pub fn open_settings_window(app: AppHandle) {
    show_settings(&app);
}
