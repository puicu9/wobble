//! 흔들기 강조 중 실제 OS 마우스 커서를 숨기고 복원한다.
//! Windows: 시스템 커서를 빈 커서로 교체(SetSystemCursor) → SPI_SETCURSORS로 사용자 커서 체계 재로드.
//! macOS: 백그라운드 앱의 커서 숨김은 비공개 API가 필요해 아직 미구현 (TODO).

use std::sync::atomic::{AtomicBool, Ordering};

/// 현재 실제 커서를 숨겨 둔 상태인지 여부
static HIDDEN: AtomicBool = AtomicBool::new(false);

/// 시작 시 남은 숨김 상태를 정리하고, 패닉 시 커서를 복원하는 훅을 등록한다.
pub fn init() {
    // 이전 실행이 강제 종료되어 커서가 숨겨진 채 남았을 수 있으므로 무조건 한 번 복원
    platform::restore();
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        previous(info);
    }));
}

/// 실제 커서 숨김 여부를 원하는 상태로 맞춘다. 상태가 바뀔 때만 OS를 호출한다.
pub fn sync(hide: bool) {
    if hide {
        if !HIDDEN.swap(true, Ordering::SeqCst) {
            platform::hide();
        }
    } else {
        restore();
    }
}

/// 숨겨 둔 실제 커서를 복원한다. (강조 종료·일시정지·앱 종료·패닉 시 호출)
pub fn restore() {
    if HIDDEN.swap(false, Ordering::SeqCst) {
        platform::restore();
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateCursor, DestroyCursor, OCR_APPSTARTING, OCR_CROSS, OCR_HAND, OCR_HELP, OCR_IBEAM,
        OCR_NO, OCR_NORMAL, OCR_SIZEALL, OCR_SIZENESW, OCR_SIZENS, OCR_SIZENWSE, OCR_SIZEWE,
        OCR_UP, OCR_WAIT, SPI_SETCURSORS, SetSystemCursor, SystemParametersInfoW,
    };

    /// 빈 커서로 교체할 시스템 커서 종류
    const CURSOR_IDS: [u32; 14] = [
        OCR_NORMAL,
        OCR_IBEAM,
        OCR_WAIT,
        OCR_CROSS,
        OCR_UP,
        OCR_SIZENWSE,
        OCR_SIZENESW,
        OCR_SIZEWE,
        OCR_SIZENS,
        OCR_SIZEALL,
        OCR_NO,
        OCR_HAND,
        OCR_APPSTARTING,
        OCR_HELP,
    ];
    /// 빈 커서 크기 (px)
    const CURSOR_SIZE: i32 = 32;
    /// AND 마스크 전부 1(화면 유지) + XOR 마스크 전부 0(변화 없음) = 완전 투명 (32x32 / 8비트)
    const AND_MASK: [u8; 128] = [0xFF; 128];
    const XOR_MASK: [u8; 128] = [0x00; 128];

    /// 모든 시스템 커서를 빈 커서로 교체한다.
    pub fn hide() {
        unsafe {
            let hinst = GetModuleHandleW(null());
            for id in CURSOR_IDS {
                // SetSystemCursor는 넘겨받은 핸들을 소유·소멸시키므로 종류마다 새로 만든다
                let cursor = CreateCursor(
                    hinst,
                    0,
                    0,
                    CURSOR_SIZE,
                    CURSOR_SIZE,
                    AND_MASK.as_ptr().cast(),
                    XOR_MASK.as_ptr().cast(),
                );
                if !cursor.is_null() && SetSystemCursor(cursor, id) == 0 {
                    DestroyCursor(cursor);
                }
            }
        }
    }

    /// 레지스트리의 사용자 커서 체계를 다시 불러와 원래 커서로 되돌린다.
    pub fn restore() {
        unsafe {
            SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), 0);
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    // TODO(macOS): CGDisplayHideCursor는 앱이 활성(frontmost)일 때만 동작한다.
    // 트레이(Accessory) 앱에서 다른 앱 위의 커서를 숨기려면 비공개 API
    // CGSSetConnectionProperty(conn, conn, "SetsCursorInBackground", kCFBooleanTrue) 설정 후
    // CGDisplayHideCursor / CGDisplayShowCursor를 호출해야 한다. 실기기 검증 후 구현.
    pub fn hide() {}
    pub fn restore() {}
}
