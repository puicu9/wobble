mod app_icon;
mod fullscreen;
mod images;
mod mouse;
mod overlay;
mod pet;
mod preset;
mod ripple;
mod settings;
mod shake;
mod spotlight;
mod system_cursor;
mod tray;

use tauri::{Emitter, Manager, WindowEvent};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            settings::get_settings,
            settings::save_settings,
            settings::get_pet_settings,
            settings::save_pet_settings,
            settings::take_first_run_banner,
            images::save_cursor_image,
            images::save_pet_image,
            app_icon::get_app_icon,
            app_icon::set_app_icon,
            preset::export_preset,
            preset::import_preset
        ])
        .setup(|app| {
            // macOS: Dock 아이콘 없이 메뉴 바에만 상주
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // 저장된 설정을 불러와 전역 상태로 등록 (오버레이 초기화보다 먼저)
            let loaded = settings::load(app.handle());
            let pet_loaded = settings::load_pet(app.handle());
            let first_run = settings::is_first_run(app.handle());
            app.manage(settings::SettingsState::new(loaded, pet_loaded));
            app.manage(settings::FirstRunBannerState::new(first_run));

            // 설정 상태 등록 후 창 생성 (창의 첫 invoke가 상태 등록보다 먼저 도착하지 않도록)
            for window_config in app.config().app.windows.clone() {
                tauri::WebviewWindowBuilder::from_config(app.handle(), &window_config)?.build()?;
            }

            // 실제 커서 숨김 잔여 상태 정리 및 패닉 시 복원 훅 등록 (오버레이 스레드 시작 전)
            system_cursor::init();
            // 오버레이 창 클릭 통과 설정 및 커서 추적 스레드 시작
            overlay::init(app.handle())?;
            // 데스크톱 펫 창 클릭 통과 설정 및 이동 스레드 시작
            pet::init(app.handle())?;
            // 스포트라이트 단축키 등록 및 추적 스레드 시작
            spotlight::init(app.handle())?;
            // 클릭 물결 효과 감지 스레드 시작
            ripple::init(app.handle())?;
            // 시스템 트레이 등록
            tray::init(app.handle())?;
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
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| {
            // 앱 종료 시 숨겨 둔 실제 커서를 반드시 복원
            if let tauri::RunEvent::Exit = event {
                system_cursor::restore();
            }
        });
}
