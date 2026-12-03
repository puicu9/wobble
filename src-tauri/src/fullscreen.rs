//! 전경 앱이 전체 화면(게임·영상·발표 모드)인지 확인한다.
//! Windows: SHQueryUserNotificationState, macOS: 미구현 (TODO, 항상 false)

/// 전체 화면 앱이 실행 중이면 true
#[cfg(target_os = "windows")]
pub fn is_active() -> bool {
    use windows_sys::Win32::UI::Shell::{
        QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
        SHQueryUserNotificationState,
    };
    let mut state = 0;
    // 0(S_OK)일 때만 결과 신뢰
    let ok = unsafe { SHQueryUserNotificationState(&mut state) } == 0;
    ok && matches!(
        state,
        QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
    )
}

/// TODO(macOS): NSApplicationPresentationOptions 등으로 전체 화면 여부 확인
#[cfg(not(target_os = "windows"))]
pub fn is_active() -> bool {
    false
}
