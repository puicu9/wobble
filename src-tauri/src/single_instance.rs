//! 단일 인스턴스 보장 모듈 (Windows Named Mutex + Event).
//! 이미 Wobble이 실행 중이면 두 번째 프로세스는 기존 인스턴스의 설정 창을 앞으로 띄우고 즉시 종료한다.

#[cfg(target_os = "windows")]
mod imp {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::thread::{self, JoinHandle};

    use tauri::AppHandle;
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, OpenEventW, SetEvent, WaitForSingleObject,
    };

    use crate::tray;

    const MUTEX_NAME: &str = "Local\\WobbleSingleInstance_com_wobble_app\0";
    const EVENT_NAME: &str = "Local\\WobbleShowSettingsEvent_com_wobble_app\0";

    /// 주 인스턴스 유지 핸들 및 깨우기 대기 스레드 관리
    pub struct SingleInstanceGuard {
        mutex_handle: isize,
        event_handle: isize,
        stopping: Arc<AtomicBool>,
        listener: Option<JoinHandle<()>>,
    }

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    /// 단일 인스턴스 락 획득 시도.
    /// 이미 실행 중이면 기존 인스턴스의 설정 창 표시 이벤트를 깨우고 None을 반환한다.
    pub fn acquire() -> Option<SingleInstanceGuard> {
        let mutex_name = utf16(MUTEX_NAME);
        let event_name = utf16(EVENT_NAME);

        let mutex_handle = unsafe { CreateMutexW(std::ptr::null(), 0, mutex_name.as_ptr()) };
        if mutex_handle.is_null() {
            // 핸들 생성 자체가 실패한 특수 환경에서는 앱 실행을 막지 않음
            return Some(SingleInstanceGuard {
                mutex_handle: 0,
                event_handle: 0,
                stopping: Arc::new(AtomicBool::new(false)),
                listener: None,
            });
        }

        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                let ev = OpenEventW(EVENT_MODIFY_STATE, 0, event_name.as_ptr());
                if !ev.is_null() {
                    let _ = SetEvent(ev);
                    let _ = CloseHandle(ev);
                }
                let _ = CloseHandle(mutex_handle);
            }
            return None;
        }

        let event_handle = unsafe { CreateEventW(std::ptr::null(), 0, 0, event_name.as_ptr()) };
        Some(SingleInstanceGuard {
            mutex_handle: mutex_handle as isize,
            event_handle: event_handle as isize,
            stopping: Arc::new(AtomicBool::new(false)),
            listener: None,
        })
    }

    impl SingleInstanceGuard {
        /// Tauri setup 이후 두 번째 실행 신호를 감시해 설정 창을 여는 대기 스레드를 시작한다.
        pub fn start_listener(&mut self, app: AppHandle) {
            if self.event_handle == 0 || self.listener.is_some() {
                return;
            }
            let event_raw = self.event_handle;
            let stopping = self.stopping.clone();
            self.listener = Some(thread::spawn(move || {
                let handle = event_raw as HANDLE;
                while !stopping.load(Ordering::Acquire) {
                    let wait = unsafe { WaitForSingleObject(handle, 500) };
                    if stopping.load(Ordering::Acquire) {
                        break;
                    }
                    if wait == WAIT_OBJECT_0 {
                        let app_handle = app.clone();
                        let _ = app.run_on_main_thread(move || {
                            tray::show_settings(&app_handle);
                        });
                    }
                }
            }));
        }

        /// 앱 종료 시 대기 스레드와 Win32 핸들을 정리한다.
        pub fn shutdown(&mut self) {
            self.stopping.store(true, Ordering::Release);
            if self.event_handle != 0 {
                unsafe {
                    let _ = SetEvent(self.event_handle as HANDLE);
                }
            }
            if let Some(handle) = self.listener.take() {
                let _ = handle.join();
            }
            if self.event_handle != 0 {
                unsafe {
                    let _ = CloseHandle(self.event_handle as HANDLE);
                }
                self.event_handle = 0;
            }
            if self.mutex_handle != 0 {
                unsafe {
                    let _ = CloseHandle(self.mutex_handle as HANDLE);
                }
                self.mutex_handle = 0;
            }
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            self.shutdown();
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use tauri::AppHandle;

    pub struct SingleInstanceGuard;

    pub fn acquire() -> Option<SingleInstanceGuard> {
        Some(SingleInstanceGuard)
    }

    impl SingleInstanceGuard {
        pub fn start_listener(&mut self, _app: AppHandle) {}
        pub fn shutdown(&mut self) {}
    }
}

pub use imp::{SingleInstanceGuard, acquire};
