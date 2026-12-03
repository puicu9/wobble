//! 마우스 버튼이 눌려 있는지 확인한다. (펫 놓기 감지 보조)
//! 빠르게 흔들다 창 밖에서 버튼을 떼면 펫 창의 놓기 이벤트를 놓칠 수 있어 OS 상태로 보정한다.
//! Windows: GetAsyncKeyState, 그 외: 확인 불가(None) → 펫 창의 pointerup 이벤트에만 의존

/// 마우스 버튼이 눌려 있으면 Some(true), 확인할 수 없는 OS면 None
#[cfg(target_os = "windows")]
pub fn is_button_down() -> Option<bool> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_LBUTTON, VK_RBUTTON};
    // 왼손잡이 버튼 교체를 고려해 두 버튼 모두 확인
    Some(key_down(VK_LBUTTON) || key_down(VK_RBUTTON))
}

/// 왼쪽(주) 버튼이 눌려 있으면 Some(true), 확인할 수 없는 OS면 None (클릭 물결 효과용)
#[cfg(target_os = "windows")]
pub fn is_left_down() -> Option<bool> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_LBUTTON;
    Some(key_down(VK_LBUTTON))
}

/// 가상 키가 현재 눌린 상태인지 확인한다. (최상위 비트가 1이면 눌림)
#[cfg(target_os = "windows")]
fn key_down(key: u16) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}

/// TODO(macOS): CGEventSourceButtonState로 버튼 상태 확인
#[cfg(not(target_os = "windows"))]
pub fn is_button_down() -> Option<bool> {
    None
}

/// TODO(macOS): CGEventSourceButtonState로 왼쪽 버튼 상태 확인
#[cfg(not(target_os = "windows"))]
pub fn is_left_down() -> Option<bool> {
    None
}
