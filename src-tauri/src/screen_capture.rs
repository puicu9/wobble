//! Win32 GDI 화면 캡처 + 순수 Rust stored-DEFLATE PNG 인코더

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize};

/// 캡처 이미지 최대 가로 해상도 (px)
const MAX_CAPTURE_WIDTH: u32 = 1280;
/// 캡처 대상 목록에 포함할 최소 창 크기 (px)
const MIN_TARGET_WIDTH: i32 = 80;
const MIN_TARGET_HEIGHT: i32 = 60;

/// 화면 캡처 결과 (메모리 버퍼로만 처리, 디스크 저장 없음)
#[derive(Clone, Debug, Serialize)]
pub struct CaptureResult {
    pub base64_png: String,
    pub width: u32,
    pub height: u32,
    pub target_title: String,
}

/// 캡처 가능한 창·모니터 대상 정보
#[derive(Clone, Debug, Serialize)]
pub struct CaptureTarget {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub hwnd: isize,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// 현재 활성 창(Wobble 자체 창이면 펫/말풍선이 위치한 모니터)을 캡처해 Base64 PNG로 반환한다.
#[tauri::command]
pub fn capture_screen(app: AppHandle) -> Result<CaptureResult, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<CaptureResult, String> {
        capture_active_or_screen(Some(&app))
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 캡처 가능한 창 목록과 모니터 목록을 수집해 반환한다.
#[tauri::command]
pub fn list_capture_targets(app: AppHandle) -> Result<Vec<CaptureTarget>, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<Vec<CaptureTarget>, String> {
        let mut targets = Vec::new();

        if let Ok(monitors) = app.available_monitors() {
            for (idx, monitor) in monitors.into_iter().enumerate() {
                let pos = monitor.position();
                let size = monitor.size();
                let title = match monitor.name() {
                    Some(name) if !name.trim().is_empty() => {
                        format!("Monitor {}: {} ({}×{})", idx + 1, name.trim(), size.width, size.height)
                    }
                    _ => format!("Monitor {} ({}×{})", idx + 1, size.width, size.height),
                };
                targets.push(CaptureTarget {
                    id: format!("monitor:{idx}"),
                    kind: "monitor".to_string(),
                    title,
                    hwnd: 0,
                    x: pos.x,
                    y: pos.y,
                    width: size.width as i32,
                    height: size.height as i32,
                });
            }
        }

        targets.extend(enumerate_visible_windows());
        Ok(targets)
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 지정한 대상(창·영역·모니터)을 캡처해 Base64 PNG로 반환한다.
#[tauri::command]
pub fn capture_target(
    app: AppHandle,
    kind: String,
    hwnd: Option<isize>,
    x: Option<i32>,
    y: Option<i32>,
    width: Option<i32>,
    height: Option<i32>,
) -> Result<CaptureResult, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<CaptureResult, String> {
        match kind.trim().to_ascii_lowercase().as_str() {
            "window" => {
                let hwnd_val = hwnd.filter(|&h| h != 0).ok_or_else(|| {
                    "창 캡처에는 유효한 hwnd가 필요합니다.".to_string()
                })?;
                capture_window_by_hwnd(hwnd_val)
            }
            "region" | "monitor" => {
                let rx = x.unwrap_or(0);
                let ry = y.unwrap_or(0);
                let rw = width.unwrap_or(0);
                let rh = height.unwrap_or(0);
                if rw <= 0 || rh <= 0 {
                    return Err("캡처 영역의 너비와 높이는 0보다 커야 합니다.".into());
                }
                let title = if kind.eq_ignore_ascii_case("monitor") {
                    "Monitor".to_string()
                } else {
                    "Selected Region".to_string()
                };
                capture_rect(rx, ry, rw as u32, rh as u32, title)
            }
            _ => capture_active_or_screen(Some(&app)),
        }
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// `region-select` 오버레이가 물리 가상 화면 좌표를 정확히 환산할 수 있도록 전달하는 경계 정보
#[derive(Clone, Copy, Debug, Serialize)]
pub struct RegionSelectBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// 말풍선을 숨기고 전체 화면 영역 선택 오버레이(`region-select`)를 연다.
#[tauri::command]
pub fn open_region_selector(app: AppHandle) -> Result<(), String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<(), String> {
        if let Some(bubble) = app.get_webview_window("pet-bubble") {
            let _ = bubble.hide();
        }
        let selector = app
            .get_webview_window("region-select")
            .ok_or_else(|| "region-select 창을 찾을 수 없습니다.".to_string())?;

        let (vx, vy, vw, vh) = virtual_screen_bounds(&app)?;
        let _ = selector.set_position(PhysicalPosition::new(vx, vy));
        let _ = selector.set_size(PhysicalSize::new(vw as u32, vh as u32));
        selector.show().map_err(|e| e.to_string())?;
        let _ = selector.set_focus();
        let _ = selector.emit(
            "region-select-open",
            RegionSelectBounds {
                x: vx,
                y: vy,
                width: vw,
                height: vh,
            },
        );
        Ok(())
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 선택 오버레이(`region-select`)를 숨기고 DWM 합성 완료 후 캡처 결과를 `pet-bubble`로 전달한다.
fn finish_selection_with(
    app: AppHandle,
    capture_fn: impl FnOnce() -> Result<CaptureResult, String>,
) -> Result<(), String> {
    if let Some(selector) = app.get_webview_window("region-select") {
        let _ = selector.hide();
    }
    // 오버레이 창이 DWM 합성에서 완전히 사라진 뒤 화면을 캡처하기 위해 60ms 대기
    std::thread::sleep(std::time::Duration::from_millis(60));

    match capture_fn() {
        Ok(captured) => {
            app.emit_to("pet-bubble", "pet-region-captured", &captured)
                .map_err(|e| e.to_string())?;
            crate::pet::show_bubble_window(&app)?;
            Ok(())
        }
        Err(err) => {
            let _ = crate::pet::show_bubble_window(&app);
            Err(err)
        }
    }
}

/// 영역 선택을 완료하고 해당 사각형을 캡처해 `pet-bubble`로 전달한 뒤 말풍선을 다시 연다.
#[tauri::command]
pub fn finish_region_selection(
    app: AppHandle,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Result<(), String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<(), String> {
        let app_for_capture = app.clone();
        finish_selection_with(app, move || {
            capture_target(
                app_for_capture,
                "region".to_string(),
                None,
                Some(x),
                Some(y),
                Some(width),
                Some(height),
            )
        })
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 창 선택을 완료하고 지정된 `hwnd` 창을 캡처해 `pet-bubble`로 전달한 뒤 말풍선을 다시 연다.
#[tauri::command]
pub fn finish_window_selection(app: AppHandle, hwnd: isize) -> Result<(), String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<(), String> {
        finish_selection_with(app, move || capture_window_by_hwnd(hwnd))
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

/// 물리 좌표 `(x, y)`를 포함하는 최상단 일반 앱 창(바탕화면 셸·Wobble 자체 창 제외)을 반환한다.
#[tauri::command]
pub fn hit_test_window(x: i32, y: i32) -> Option<CaptureTarget> {
    collect_visible_windows(Some((x, y)), true).into_iter().next()
}

/// 영역 선택을 취소하고 말풍선을 다시 연다.
#[tauri::command]
pub fn cancel_region_selection(app: AppHandle) -> Result<(), String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let i18n_app = app.clone();
    let result = (move || -> Result<(), String> {
        if let Some(selector) = app.get_webview_window("region-select") {
            let _ = selector.hide();
        }
        crate::pet::show_bubble_window(&app)
    })();
    crate::error_i18n::localize_result(&i18n_app, result)
}

#[cfg(target_os = "windows")]
fn virtual_screen_bounds(app: &AppHandle) -> Result<(i32, i32, i32, i32), String> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    if vw > 0 && vh > 0 {
        return Ok((vx, vy, vw, vh));
    }
    let monitor = app
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "주 모니터 정보를 가져올 수 없습니다.".to_string())?;
    let pos = monitor.position();
    let size = monitor.size();
    Ok((pos.x, pos.y, size.width as i32, size.height as i32))
}

#[cfg(not(target_os = "windows"))]
fn virtual_screen_bounds(app: &AppHandle) -> Result<(i32, i32, i32, i32), String> {
    let monitor = app
        .primary_monitor()
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "주 모니터 정보를 가져올 수 없습니다.".to_string())?;
    let pos = monitor.position();
    let size = monitor.size();
    Ok((pos.x, pos.y, size.width as i32, size.height as i32))
}

#[cfg(target_os = "windows")]
unsafe fn read_window_title(hwnd: windows_sys::Win32::Foundation::HWND) -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowTextLengthW, GetWindowTextW};
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    let copied = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
        .trim()
        .to_string()
}

#[cfg(target_os = "windows")]
unsafe fn read_window_class(hwnd: windows_sys::Win32::Foundation::HWND) -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW;
    let mut buf = [0u16; 256];
    let copied = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if copied <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..copied as usize])
}

#[cfg(target_os = "windows")]
fn enumerate_visible_windows() -> Vec<CaptureTarget> {
    collect_visible_windows(None, false)
}

#[cfg(target_os = "windows")]
fn collect_visible_windows(
    hit_point: Option<(i32, i32)>,
    exclude_shell: bool,
) -> Vec<CaptureTarget> {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GWL_EXSTYLE, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
        IsIconic, IsWindowVisible, WS_EX_TOOLWINDOW,
    };

    struct EnumState {
        self_pid: u32,
        hit_point: Option<(i32, i32)>,
        exclude_shell: bool,
        targets: Vec<CaptureTarget>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
        unsafe {
            let state = &mut *(lparam as *mut EnumState);
            if IsWindowVisible(hwnd) == 0 || IsIconic(hwnd) != 0 {
                return 1;
            }
            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (ex_style & WS_EX_TOOLWINDOW) != 0 {
                return 1;
            }
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || pid == state.self_pid {
                return 1;
            }
            if state.exclude_shell {
                let class_name = read_window_class(hwnd);
                if class_name == "Progman" || class_name == "WorkerW" {
                    return 1;
                }
            }
            let title = read_window_title(hwnd);
            if title.is_empty() {
                return 1;
            }
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut rect) == 0 {
                return 1;
            }
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width < MIN_TARGET_WIDTH || height < MIN_TARGET_HEIGHT {
                return 1;
            }
            if let Some((px, py)) = state.hit_point {
                if px < rect.left || px >= rect.right || py < rect.top || py >= rect.bottom {
                    return 1;
                }
            }
            let hwnd_val = hwnd as isize;
            state.targets.push(CaptureTarget {
                id: format!("window:{hwnd_val}"),
                kind: "window".to_string(),
                title,
                hwnd: hwnd_val,
                x: rect.left,
                y: rect.top,
                width,
                height,
            });
            // hit_test_window는 Z-order 최상단 첫 창만 찾으면 즉시 순회를 중단한다.
            if state.hit_point.is_some() { 0 } else { 1 }
        }
    }

    let mut state = EnumState {
        self_pid: std::process::id(),
        hit_point,
        exclude_shell,
        targets: Vec::new(),
    };
    unsafe {
        EnumWindows(Some(enum_proc), &mut state as *mut EnumState as LPARAM);
    }
    state.targets
}

#[cfg(not(target_os = "windows"))]
fn enumerate_visible_windows() -> Vec<CaptureTarget> {
    Vec::new()
}

#[cfg(not(target_os = "windows"))]
fn collect_visible_windows(
    _hit_point: Option<(i32, i32)>,
    _exclude_shell: bool,
) -> Vec<CaptureTarget> {
    Vec::new()
}

/// BGRA 버퍼가 모두 검은 화면인지 샘플링으로 빠르게 판별한다.
fn is_all_black_bgra(bgra: &[u8]) -> bool {
    !bgra
        .chunks_exact(4)
        .step_by(17)
        .any(|px| px[0] != 0 || px[1] != 0 || px[2] != 0)
}

fn encode_bgra_result(bgra: &[u8], width: u32, height: u32, target_title: String) -> CaptureResult {
    let (rgb, out_w, out_h) = bgra_to_downsampled_rgb(bgra, width, height, MAX_CAPTURE_WIDTH);
    let png = encode_png_rgb(&rgb, out_w, out_h);
    let base64_png = base64_encode(&png);
    CaptureResult {
        base64_png,
        width: out_w,
        height: out_h,
        target_title,
    }
}

#[cfg(target_os = "windows")]
fn capture_screen_rect_bgra(x: i32, y: i32, width: u32, height: u32) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, RGBQUAD, ReleaseDC, SRCCOPY,
        SelectObject,
    };

    unsafe {
        let screen_dc = GetDC(std::ptr::null_mut());
        if screen_dc.is_null() {
            return Err("화면 DC를 가져오지 못했습니다.".into());
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_null() {
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            return Err("호환 DC 생성에 실패했습니다.".into());
        }
        let bitmap = CreateCompatibleBitmap(screen_dc, width as i32, height as i32);
        if bitmap.is_null() {
            DeleteDC(mem_dc);
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            return Err("호환 비트맵 생성에 실패했습니다.".into());
        }

        let old_obj = SelectObject(mem_dc, bitmap);
        let blt_ok = BitBlt(
            mem_dc,
            0,
            0,
            width as i32,
            height as i32,
            screen_dc,
            x,
            y,
            SRCCOPY,
        );

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                // 음수 높이를 지정해 top-down DIB로 읽는다
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [RGBQUAD {
                rgbBlue: 0,
                rgbGreen: 0,
                rgbRed: 0,
                rgbReserved: 0,
            }],
        };

        let mut pixels = vec![0u8; (width as usize) * (height as usize) * 4];
        let scanlines = if blt_ok != 0 {
            GetDIBits(
                mem_dc,
                bitmap,
                0,
                height,
                pixels.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            )
        } else {
            0
        };

        SelectObject(mem_dc, old_obj);
        DeleteObject(bitmap);
        DeleteDC(mem_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);

        if blt_ok == 0 || scanlines == 0 {
            return Err("화면 비트맵 복사에 실패했습니다.".into());
        }
        Ok(pixels)
    }
}

#[cfg(target_os = "windows")]
fn capture_rect(
    x: i32,
    y: i32,
    width: u32,
    height: u32,
    target_title: String,
) -> Result<CaptureResult, String> {
    let bgra = capture_screen_rect_bgra(x, y, width, height)?;
    Ok(encode_bgra_result(&bgra, width, height, target_title))
}

#[cfg(not(target_os = "windows"))]
fn capture_rect(
    _x: i32,
    _y: i32,
    _width: u32,
    _height: u32,
    _target_title: String,
) -> Result<CaptureResult, String> {
    Err("현재 OS에서는 Win32 화면 캡처를 지원하지 않습니다.".into())
}

#[cfg(target_os = "windows")]
fn capture_window_by_hwnd(hwnd_val: isize) -> Result<CaptureResult, String> {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleBitmap, CreateCompatibleDC,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, HDC, RGBQUAD, ReleaseDC,
        SelectObject,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn PrintWindow(hwnd: HWND, hdc_blt: HDC, n_flags: u32) -> i32;
    }
    const PW_RENDERFULLCONTENT: u32 = 2;

    let hwnd = hwnd_val as HWND;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    if unsafe { GetWindowRect(hwnd, &mut rect) } == 0 {
        return Err("대상 창 영역을 조회할 수 없습니다.".into());
    }
    let width = rect.right - rect.left;
    let height = rect.bottom - rect.top;
    if width <= 0 || height <= 0 {
        return Err("대상 창 크기가 유효하지 않습니다.".into());
    }
    let w = width as u32;
    let h = height as u32;

    let raw_title = unsafe { read_window_title(hwnd) };
    let target_title = if raw_title.is_empty() {
        "Active Window".to_string()
    } else {
        raw_title
    };

    // 1) PrintWindow(PW_RENDERFULLCONTENT) 우선 시도
    let printed = unsafe {
        let screen_dc = GetDC(std::ptr::null_mut());
        if screen_dc.is_null() {
            None
        } else {
            let mem_dc = CreateCompatibleDC(screen_dc);
            if mem_dc.is_null() {
                ReleaseDC(std::ptr::null_mut(), screen_dc);
                None
            } else {
                let bitmap = CreateCompatibleBitmap(screen_dc, width, height);
                if bitmap.is_null() {
                    DeleteDC(mem_dc);
                    ReleaseDC(std::ptr::null_mut(), screen_dc);
                    None
                } else {
                    let old_obj = SelectObject(mem_dc, bitmap);
                    let ok = PrintWindow(hwnd, mem_dc, PW_RENDERFULLCONTENT);
                    let mut bmi = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                            biWidth: width,
                            biHeight: -height,
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB,
                            biSizeImage: 0,
                            biXPelsPerMeter: 0,
                            biYPelsPerMeter: 0,
                            biClrUsed: 0,
                            biClrImportant: 0,
                        },
                        bmiColors: [RGBQUAD {
                            rgbBlue: 0,
                            rgbGreen: 0,
                            rgbRed: 0,
                            rgbReserved: 0,
                        }],
                    };
                    let mut pixels = vec![0u8; (w as usize) * (h as usize) * 4];
                    let scanlines = if ok != 0 {
                        GetDIBits(
                            mem_dc,
                            bitmap,
                            0,
                            h,
                            pixels.as_mut_ptr() as *mut _,
                            &mut bmi,
                            DIB_RGB_COLORS,
                        )
                    } else {
                        0
                    };
                    SelectObject(mem_dc, old_obj);
                    DeleteObject(bitmap);
                    DeleteDC(mem_dc);
                    ReleaseDC(std::ptr::null_mut(), screen_dc);

                    if ok != 0 && scanlines > 0 && !is_all_black_bgra(&pixels) {
                        Some(pixels)
                    } else {
                        None
                    }
                }
            }
        }
    };

    // 2) 실패하거나 검은 화면이면 화면 좌표 BitBlt 폴백
    let bgra = match printed {
        Some(pixels) => pixels,
        None => capture_screen_rect_bgra(rect.left, rect.top, w, h)?,
    };

    Ok(encode_bgra_result(&bgra, w, h, target_title))
}

#[cfg(not(target_os = "windows"))]
fn capture_window_by_hwnd(_hwnd_val: isize) -> Result<CaptureResult, String> {
    Err("현재 OS에서는 Win32 창 캡처를 지원하지 않습니다.".into())
}

/// 펫(또는 말풍선 창)이 위치한 모니터의 물리 영역과 표시 제목을 반환한다.
#[cfg(target_os = "windows")]
fn resolve_pet_monitor_rect(app: Option<&AppHandle>) -> (i32, i32, u32, u32, String) {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    if let Some(app_handle) = app {
        if let Some((ax, ay)) = crate::pet::current_pet_anchor_point(app_handle) {
            if let Ok(monitors) = app_handle.available_monitors() {
                for (idx, monitor) in monitors.into_iter().enumerate() {
                    let pos = monitor.position();
                    let size = monitor.size();
                    let w = size.width as i32;
                    let h = size.height as i32;
                    if w > 0 && h > 0 && ax >= pos.x && ax < pos.x + w && ay >= pos.y && ay < pos.y + h {
                        let title = format!("Monitor {} ({}×{})", idx + 1, size.width, size.height);
                        return (pos.x, pos.y, size.width, size.height, title);
                    }
                }
            }

            // available_monitors 매칭 실패 시 Win32 MonitorFromPoint 폴백
            unsafe {
                let hmon = MonitorFromPoint(POINT { x: ax, y: ay }, MONITOR_DEFAULTTONEAREST);
                if !hmon.is_null() {
                    let mut mi = MONITORINFO {
                        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                        rcMonitor: RECT {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        },
                        rcWork: RECT {
                            left: 0,
                            top: 0,
                            right: 0,
                            bottom: 0,
                        },
                        dwFlags: 0,
                    };
                    if GetMonitorInfoW(hmon, &mut mi) != 0 {
                        let mw = (mi.rcMonitor.right - mi.rcMonitor.left).max(1) as u32;
                        let mh = (mi.rcMonitor.bottom - mi.rcMonitor.top).max(1) as u32;
                        let title = format!("Monitor ({mw}×{mh})");
                        return (mi.rcMonitor.left, mi.rcMonitor.top, mw, mh, title);
                    }
                }
            }
        }
    }

    unsafe {
        let sw = GetSystemMetrics(SM_CXSCREEN).max(1) as u32;
        let sh = GetSystemMetrics(SM_CYSCREEN).max(1) as u32;
        (0, 0, sw, sh, format!("Monitor 1 ({sw}×{sh})"))
    }
}

/// 활성 창 또는 펫이 위치한 모니터를 캡처한다.
#[cfg(target_os = "windows")]
pub fn capture_active_or_screen(app: Option<&AppHandle>) -> Result<CaptureResult, String> {
    use windows_sys::Win32::Foundation::RECT;
    // v0.7 F49: 보안 앱(내장·사용자 차단 목록)이 포그라운드면 자동 캡처 차단 (E22)
    crate::app_context::check_capture_allowed(app)?;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId,
    };

    let (x, y, width, height, target_title) = unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid: u32 = 0;
        if !hwnd.is_null() {
            GetWindowThreadProcessId(hwnd, &mut pid);
        }

        let is_self = pid == std::process::id();
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };

        if !hwnd.is_null() && !is_self && GetWindowRect(hwnd, &mut rect) != 0 {
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w > 0 && h > 0 {
                let raw = read_window_title(hwnd);
                let title = if raw.is_empty() {
                    "Active Window".to_string()
                } else {
                    raw
                };
                (rect.left, rect.top, w as u32, h as u32, title)
            } else {
                resolve_pet_monitor_rect(app)
            }
        } else {
            resolve_pet_monitor_rect(app)
        }
    };

    capture_rect(x, y, width, height, target_title)
}

#[cfg(not(target_os = "windows"))]
pub fn capture_active_or_screen(_app: Option<&AppHandle>) -> Result<CaptureResult, String> {
    Err("현재 OS에서는 Win32 화면 캡처를 지원하지 않습니다.".into())
}

/// BGRA 버퍼를 최대 가로 `max_width` 이하의 RGB 버퍼로 변환 및 다운샘플한다.
pub(crate) fn bgra_to_downsampled_rgb(
    bgra: &[u8],
    src_w: u32,
    src_h: u32,
    max_width: u32,
) -> (Vec<u8>, u32, u32) {
    let (dst_w, dst_h) = compute_scaled_dimensions(src_w, src_h, max_width);
    let mut rgb = Vec::with_capacity((dst_w as usize) * (dst_h as usize) * 3);

    if dst_w == src_w && dst_h == src_h {
        for chunk in bgra.chunks_exact(4) {
            rgb.push(chunk[2]);
            rgb.push(chunk[1]);
            rgb.push(chunk[0]);
        }
        return (rgb, dst_w, dst_h);
    }

    // 이중선형(Bilinear) 다운샘플링으로 작은 글자 가독성을 유지한다
    let scale_x = src_w as f64 / dst_w as f64;
    let scale_y = src_h as f64 / dst_h as f64;
    for dy in 0..dst_h {
        let sy_f = (dy as f64 + 0.5) * scale_y - 0.5;
        let y0 = (sy_f.floor().max(0.0) as u32).min(src_h - 1);
        let y1 = (y0 + 1).min(src_h - 1);
        let fy = (sy_f - y0 as f64).clamp(0.0, 1.0);

        for dx in 0..dst_w {
            let sx_f = (dx as f64 + 0.5) * scale_x - 0.5;
            let x0 = (sx_f.floor().max(0.0) as u32).min(src_w - 1);
            let x1 = (x0 + 1).min(src_w - 1);
            let fx = (sx_f - x0 as f64).clamp(0.0, 1.0);

            let i00 = ((y0 * src_w + x0) * 4) as usize;
            let i10 = ((y0 * src_w + x1) * 4) as usize;
            let i01 = ((y1 * src_w + x0) * 4) as usize;
            let i11 = ((y1 * src_w + x1) * 4) as usize;

            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;

            let r = bgra[i00 + 2] as f64 * w00
                + bgra[i10 + 2] as f64 * w10
                + bgra[i01 + 2] as f64 * w01
                + bgra[i11 + 2] as f64 * w11;
            let g = bgra[i00 + 1] as f64 * w00
                + bgra[i10 + 1] as f64 * w10
                + bgra[i01 + 1] as f64 * w01
                + bgra[i11 + 1] as f64 * w11;
            let b = bgra[i00] as f64 * w00
                + bgra[i10] as f64 * w10
                + bgra[i01] as f64 * w01
                + bgra[i11] as f64 * w11;

            rgb.push(r.round().clamp(0.0, 255.0) as u8);
            rgb.push(g.round().clamp(0.0, 255.0) as u8);
            rgb.push(b.round().clamp(0.0, 255.0) as u8);
        }
    }

    (rgb, dst_w, dst_h)
}

/// 최대 가로 폭을 넘지 않도록 비율을 유지한 출력 크기를 계산한다.
pub(crate) fn compute_scaled_dimensions(src_w: u32, src_h: u32, max_width: u32) -> (u32, u32) {
    if src_w <= max_width || src_w == 0 {
        return (src_w.max(1), src_h.max(1));
    }
    let dst_h = ((src_h as u64 * max_width as u64) / src_w as u64).max(1) as u32;
    (max_width, dst_h)
}

/// 순수 Rust stored-DEFLATE 방식으로 RGB24 PNG 바이트를 생성한다.
pub(crate) fn encode_png_rgb(rgb: &[u8], width: u32, height: u32) -> Vec<u8> {
    let row_bytes = (width as usize) * 3;
    let raw_len = (row_bytes + 1) * (height as usize);
    let mut raw = Vec::with_capacity(raw_len);
    for row in 0..(height as usize) {
        // 필터 타입 0 (None)
        raw.push(0);
        let start = row * row_bytes;
        raw.extend_from_slice(&rgb[start..start + row_bytes]);
    }

    // zlib 스트림: CMF/FLG (0x78, 0x01) + stored-DEFLATE 블록들 + Adler32
    let mut zlib = Vec::with_capacity(raw.len() + 64);
    zlib.push(0x78);
    zlib.push(0x01);

    if raw.is_empty() {
        zlib.extend_from_slice(&[0x01, 0x00, 0x00, 0xFF, 0xFF]);
    } else {
        let chunks: Vec<&[u8]> = raw.chunks(65535).collect();
        for (idx, chunk) in chunks.iter().enumerate() {
            let is_last = idx + 1 == chunks.len();
            let len = chunk.len() as u16;
            let nlen = !len;
            zlib.push(if is_last { 0x01 } else { 0x00 });
            zlib.extend_from_slice(&len.to_le_bytes());
            zlib.extend_from_slice(&nlen.to_le_bytes());
            zlib.extend_from_slice(chunk);
        }
    }

    let adler = adler32(&raw);
    zlib.extend_from_slice(&adler.to_be_bytes());

    // PNG 조립
    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 2; // color type: RGB
    ihdr[10] = 0; // compression
    ihdr[11] = 0; // filter
    ihdr[12] = 0; // interlace
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);
    png
}

fn write_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);

    let mut crc_input = Vec::with_capacity(4 + data.len());
    crc_input.extend_from_slice(chunk_type);
    crc_input.extend_from_slice(data);
    let crc = crc32(&crc_input);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// IEEE 802.3 CRC-32 계산
pub(crate) fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

/// zlib Adler-32 체크섬 계산
pub(crate) fn adler32(data: &[u8]) -> u32 {
    const MOD_ADLER: u32 = 65521;
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % MOD_ADLER;
        b = (b + a) % MOD_ADLER;
    }
    (b << 16) | a
}

/// 표준 Base64 인코더
pub(crate) fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;

        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_matches_standard_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn adler32_matches_standard_vector() {
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn base64_encode_matches_rfc4648_vectors() {
        assert_eq!(base64_encode(b""), "");
        assert_eq!(base64_encode(b"M"), "TQ==");
        assert_eq!(base64_encode(b"Ma"), "TWE=");
        assert_eq!(base64_encode(b"Man"), "TWFu");
    }

    #[test]
    fn compute_scaled_dimensions_preserves_aspect_and_caps_width() {
        assert_eq!(compute_scaled_dimensions(800, 600, 1280), (800, 600));
        assert_eq!(compute_scaled_dimensions(1280, 720, 1280), (1280, 720));
        assert_eq!(compute_scaled_dimensions(2560, 1440, 1280), (1280, 720));
    }

    #[test]
    fn encode_png_rgb_produces_valid_png_structure() {
        // 2x2 BGRA -> RGB -> PNG
        let bgra = [
            0, 0, 255, 255, // red
            0, 255, 0, 255, // green
            255, 0, 0, 255, // blue
            255, 255, 255, 255, // white
        ];
        let (rgb, w, h) = bgra_to_downsampled_rgb(&bgra, 2, 2, 1280);
        assert_eq!((w, h), (2, 2));
        assert_eq!(&rgb[0..3], &[255, 0, 0]);

        let png = encode_png_rgb(&rgb, w, h);
        // PNG 시그니처 확인
        assert_eq!(&png[0..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        // IHDR 청크 길이(13) + 타입 확인
        assert_eq!(&png[8..12], &13u32.to_be_bytes());
        assert_eq!(&png[12..16], b"IHDR");
        // IEND 청크로 끝나는지 확인 (길이 0 + IEND + CRC)
        let tail = &png[png.len() - 12..];
        assert_eq!(&tail[0..4], &0u32.to_be_bytes());
        assert_eq!(&tail[4..8], b"IEND");
        assert_eq!(&tail[8..12], &crc32(b"IEND").to_be_bytes());
    }
}
