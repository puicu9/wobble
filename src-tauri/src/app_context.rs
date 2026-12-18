//! F49: 비침습 앱 인식 (⚑V7-8 A안)
//! - 기본 OFF: `app_context.enabled == false`면 프로세스 조회 0회
//! - 말풍선을 여는 순간(`show()`/`set_focus()` 직전) 1회만 포그라운드 exe명을 조회한다. (창 제목·내용 읽기 0회, 폴링 0회)
//!   `GetForegroundWindow` → `GetWindowThreadProcessId` → `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` → `QueryFullProcessImageNameW` → `CloseHandle`
//! - 내장 잠금 차단 목록 + 사용자 차단 목록과 일치하면 exe명도 돌려주지 않고 추천·자동 캡처를 완전 차단한다.

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::license::EntitlementState;
use crate::settings::{AppContextProfile, AppContextSettings, SettingsState, normalize_exe_name};

/// 내장 잠금 차단 목록 (삭제 불가, 소문자 비교)
pub(crate) const BUILTIN_BLOCKLIST: [&str; 11] = [
    "1password.exe",
    "bitwarden.exe",
    "keepass.exe",
    "keepassxc.exe",
    "mstsc.exe",
    "veraport.exe",
    "nossvc.exe",
    "astx.exe",
    "inisafe.exe",
    "touchen.exe",
    "ahnlab_safe_transaction.exe",
];

/// 앱 인식 결과 (`app-context-detected` 이벤트 페이로드 겸용)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct DetectedAppContext {
    /// 차단 앱 또는 OFF면 ""
    pub exe_name: String,
    pub blocked: bool,
    pub profile: Option<AppContextProfile>,
}

fn builtin(id: &str, exes: &[&str], name: &str, role: &str, skills: &[&str]) -> AppContextProfile {
    AppContextProfile {
        id: id.into(),
        exe_names: exes.iter().map(|s| s.to_string()).collect(),
        display_name: name.into(),
        recommended_role: role.into(),
        recommended_skill_ids: skills.iter().map(|s| s.to_string()).collect(),
        builtin: true,
    }
}

/// 내장 프로필 5종 (VS Code · Excel · Outlook · 브라우저 · 터미널)
pub(crate) fn builtin_profiles() -> Vec<AppContextProfile> {
    vec![
        builtin("builtin_vscode", &["code.exe"], "VS Code", "dev", &["explain_error", "summarize"]),
        builtin("builtin_excel", &["excel.exe"], "Excel", "general", &["summarize", "translate"]),
        builtin("builtin_outlook", &["outlook.exe", "olk.exe"], "Outlook", "writer", &["polish", "translate"]),
        builtin(
            "builtin_browser",
            &["msedge.exe", "chrome.exe", "firefox.exe", "whale.exe"],
            "Browser",
            "general",
            &["summarize", "translate"],
        ),
        builtin(
            "builtin_terminal",
            &["wt.exe", "windowsterminal.exe", "powershell.exe", "pwsh.exe", "cmd.exe"],
            "Terminal",
            "dev",
            &["explain_error", "summarize"],
        ),
    ]
}

/// exe명이 내장·사용자 차단 목록에 있는지 확인한다. (대소문자·경로 무시)
pub(crate) fn is_blocked_exe(exe_name: &str, user_blocklist: &[String]) -> bool {
    let n = normalize_exe_name(exe_name);
    if n.is_empty() {
        return false;
    }
    BUILTIN_BLOCKLIST.contains(&n.as_str()) || user_blocklist.iter().any(|b| normalize_exe_name(b) == n)
}

/// exe명으로 결과를 만든다. (차단 우선 → Pro 사용자 프로필 → 내장 프로필)
pub(crate) fn resolve_context(exe_name: &str, settings: &AppContextSettings, is_pro: bool) -> DetectedAppContext {
    let n = normalize_exe_name(exe_name);
    if is_blocked_exe(&n, &settings.user_blocklist) {
        return DetectedAppContext { exe_name: String::new(), blocked: true, profile: None };
    }
    let custom = if is_pro { settings.custom_profiles.iter() } else { [].iter() };
    let profile = custom
        .cloned()
        .chain(builtin_profiles())
        .find(|p| p.exe_names.iter().any(|e| normalize_exe_name(e) == n));
    DetectedAppContext { exe_name: n, blocked: false, profile }
}

/// 앱 인식 설정이 켜져 있을 때만 포그라운드 앱을 1회 조회한다. (OFF면 조회 0회 + 빈 결과)
/// `query`는 실제 OS 조회 함수(테스트 주입용)이며 OFF일 때는 호출되지 않는다.
pub(crate) fn detect_with<F>(settings: &AppContextSettings, is_pro: bool, query: F) -> DetectedAppContext
where
    F: FnOnce() -> Option<String>,
{
    if !settings.enabled {
        return DetectedAppContext::default();
    }
    match query() {
        Some(exe) => resolve_context(&exe, settings, is_pro),
        None => DetectedAppContext::default(),
    }
}

/// 포그라운드 창의 프로세스 exe 파일명(소문자)을 조회한다. (Wobble 자신이면 None)
#[cfg(windows)]
pub(crate) fn foreground_exe_name() -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    // SAFETY: 읽기 전용 Win32 조회, 프로세스 핸들은 반드시 닫는다
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 || pid == std::process::id() {
            return None;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        Some(normalize_exe_name(&full))
    }
}

#[cfg(not(windows))]
pub(crate) fn foreground_exe_name() -> Option<String> {
    None
}

/// 현재 설정 기준으로 포그라운드 앱 컨텍스트를 조회한다.
pub(crate) fn detect_foreground_app(app: &AppHandle) -> DetectedAppContext {
    let Some(state) = app.try_state::<SettingsState>() else {
        return DetectedAppContext::default();
    };
    let settings = state.ai_settings().app_context;
    let is_pro = app.try_state::<EntitlementState>().map(|e| e.is_pro()).unwrap_or(false);
    detect_with(&settings, is_pro, foreground_exe_name)
}

/// 말풍선 오픈 직전 1회: 켜져 있으면 조회 후 `app-context-detected` 이벤트를 발행한다.
pub(crate) fn detect_and_emit_on_open(app: &AppHandle) {
    let enabled = app
        .try_state::<SettingsState>()
        .map(|s| s.ai_settings().app_context.enabled)
        .unwrap_or(false);
    if !enabled {
        return;
    }
    let ctx = detect_foreground_app(app);
    let _ = app.emit_to("pet-bubble", "app-context-detected", &ctx);
}

/// 화면 자동 캡처 전 차단 앱 검사 (`screen_capture` 공용 — 일치 시 E22)
pub(crate) fn check_capture_allowed(app: Option<&AppHandle>) -> Result<(), String> {
    let user_blocklist = app
        .and_then(|a| a.try_state::<SettingsState>())
        .map(|s| s.ai_settings().app_context.user_blocklist)
        .unwrap_or_default();
    match foreground_exe_name() {
        Some(exe) if is_blocked_exe(&exe, &user_blocklist) => Err("E22:BLOCKED_SECURITY_APP".into()),
        _ => Ok(()),
    }
}

/// IPC: 포그라운드 앱 컨텍스트 조회 (OFF면 조회 0회 빈 반환)
#[tauri::command]
pub fn detect_foreground_app_context(app: AppHandle) -> Result<DetectedAppContext, String> {
    Ok(detect_foreground_app(&app))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn disabled_by_default_queries_zero_times_v43() {
        let settings = AppContextSettings::default();
        assert!(!settings.enabled);
        let calls = Cell::new(0);
        let r = detect_with(&settings, true, || {
            calls.set(calls.get() + 1);
            Some("code.exe".into())
        });
        assert_eq!(calls.get(), 0, "OFF면 OS 조회 0회");
        assert_eq!(r, DetectedAppContext::default());
        // ON이면 정확히 1회 조회
        let on = AppContextSettings { enabled: true, ..Default::default() };
        let r = detect_with(&on, false, || {
            calls.set(calls.get() + 1);
            Some("C:\\Program Files\\Microsoft VS Code\\Code.exe".into())
        });
        assert_eq!(calls.get(), 1);
        assert_eq!(r.exe_name, "code.exe");
        assert_eq!(r.profile.unwrap().recommended_role, "dev");
    }

    #[test]
    fn builtin_blocklist_is_enforced_v43() {
        let on = AppContextSettings { enabled: true, user_blocklist: vec!["MyBank.exe".into()], ..Default::default() };
        for exe in ["1Password.exe", "mstsc.exe", "KeePassXC.exe", "C:\\x\\TouchEn.exe", "mybank.exe"] {
            let r = resolve_context(exe, &on, true);
            assert!(r.blocked, "{exe}");
            assert!(r.exe_name.is_empty() && r.profile.is_none(), "차단 앱은 exe명도 노출하지 않음");
        }
        assert!(!resolve_context("notepad.exe", &on, true).blocked);
        assert!(resolve_context("notepad.exe", &on, true).profile.is_none());
        // 사용자 프로필은 Pro에서만 우선 적용 (비Pro는 내장 프로필로 투영 — V30)
        let custom = AppContextSettings {
            enabled: true,
            custom_profiles: vec![AppContextProfile {
                id: "app_1".into(),
                exe_names: vec!["code.exe".into()],
                display_name: "My Code".into(),
                recommended_role: "writer".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(resolve_context("code.exe", &custom, true).profile.unwrap().id, "app_1");
        assert_eq!(resolve_context("code.exe", &custom, false).profile.unwrap().id, "builtin_vscode");
        assert_eq!(builtin_profiles().len(), 5);
    }
}
