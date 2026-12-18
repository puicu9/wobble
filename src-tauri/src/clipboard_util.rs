//! Win32 클립보드 유틸리티 (UTF-16 텍스트 읽기/쓰기)

/// 클립보드에서 UTF-16 텍스트를 읽어온다.
/// 텍스트가 없거나 비어 있으면 빈 문자열을 반환한다.
#[tauri::command]
pub fn get_clipboard_text(app: tauri::AppHandle) -> Result<String, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<String, String> {
        read_clipboard_text()
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 클립보드에 UTF-16 텍스트를 쓴다.
#[tauri::command]
pub fn set_clipboard_text(app: tauri::AppHandle, text: String) -> Result<(), String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<(), String> {
        write_clipboard_text(&text)
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

#[cfg(target_os = "windows")]
pub fn read_clipboard_text() -> Result<String, String> {
    use windows_sys::Win32::System::DataExchange::{
        GetClipboardData, IsClipboardFormatAvailable,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    // CF_UNICODETEXT = 13
    const CF_UNICODETEXT: u32 = 13;

    if unsafe { IsClipboardFormatAvailable(CF_UNICODETEXT) } == 0 {
        return Ok(String::new());
    }

    let _guard = open_clipboard_with_retry()?;
    let handle = unsafe { GetClipboardData(CF_UNICODETEXT) };
    if handle.is_null() {
        return Ok(String::new());
    }

    let ptr = unsafe { GlobalLock(handle) } as *const u16;
    if ptr.is_null() {
        return Err("클립보드 메모리 잠금에 실패했습니다.".into());
    }

    let text = unsafe {
        let mut len = 0usize;
        while *ptr.add(len) != 0 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        String::from_utf16_lossy(slice)
    };

    unsafe {
        GlobalUnlock(handle);
    }

    Ok(text)
}

#[cfg(target_os = "windows")]
pub fn write_clipboard_text(text: &str) -> Result<(), String> {
    use windows_sys::Win32::Foundation::{GlobalFree, HANDLE};
    use windows_sys::Win32::System::DataExchange::{EmptyClipboard, SetClipboardData};
    use windows_sys::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock,
    };

    const CF_UNICODETEXT: u32 = 13;

    let wide = encode_utf16_nul(text);
    let byte_len = wide.len() * std::mem::size_of::<u16>();

    let _guard = open_clipboard_with_retry()?;
    if unsafe { EmptyClipboard() } == 0 {
        return Err("클립보드 비우기에 실패했습니다.".into());
    }

    let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, byte_len) };
    if hmem.is_null() {
        return Err("클립보드 메모리 할당에 실패했습니다.".into());
    }

    let dst = unsafe { GlobalLock(hmem) } as *mut u16;
    if dst.is_null() {
        unsafe {
            GlobalFree(hmem);
        }
        return Err("클립보드 메모리 잠금에 실패했습니다.".into());
    }

    unsafe {
        std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
        GlobalUnlock(hmem);
    }

    let result = unsafe { SetClipboardData(CF_UNICODETEXT, hmem as HANDLE) };
    if result.is_null() {
        unsafe {
            GlobalFree(hmem);
        }
        return Err("클립보드 데이터 설정에 실패했습니다.".into());
    }

    // SetClipboardData가 성공하면 OS가 hmem 소유권을 가져가므로 해제하지 않는다.
    Ok(())
}

#[cfg(target_os = "windows")]
struct ClipboardGuard;

#[cfg(target_os = "windows")]
impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::DataExchange::CloseClipboard();
        }
    }
}

/// 다른 프로세스가 클립보드를 일시 점유 중일 때를 대비해 짧게 재시도하며 연다.
#[cfg(target_os = "windows")]
fn open_clipboard_with_retry() -> Result<ClipboardGuard, String> {
    use std::thread;
    use std::time::Duration;
    use windows_sys::Win32::System::DataExchange::OpenClipboard;

    for attempt in 0..5 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            return Ok(ClipboardGuard);
        }
        if attempt < 4 {
            thread::sleep(Duration::from_millis(10));
        }
    }
    Err("클립보드를 열 수 없습니다.".into())
}

#[cfg(not(target_os = "windows"))]
pub fn read_clipboard_text() -> Result<String, String> {
    Err("현재 OS에서는 Win32 클립보드를 지원하지 않습니다.".into())
}

#[cfg(not(target_os = "windows"))]
pub fn write_clipboard_text(_text: &str) -> Result<(), String> {
    Err("현재 OS에서는 Win32 클립보드를 지원하지 않습니다.".into())
}

/// 문자열을 NUL 종료 UTF-16 벡터로 인코딩한다.
fn encode_utf16_nul(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_nul_encoding_handles_korean_and_emoji() {
        let encoded = encode_utf16_nul("안녕🐾");
        assert_eq!(*encoded.last().unwrap(), 0);
        let decoded = String::from_utf16_lossy(&encoded[..encoded.len() - 1]);
        assert_eq!(decoded, "안녕🐾");
    }
}
