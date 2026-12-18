// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // v0.7 F47 치명 함정 #1: 격리 추출 자식 프로세스는 단일 인스턴스 뮤텍스·Tauri 초기화 이전에 분기해야 한다.
    // (`single_instance::acquire()`보다 먼저 처리하지 않으면 자식이 본 인스턴스를 깨우고 즉시 종료됨)
    let mut args = std::env::args_os().skip(1);
    if let Some(flag) = args.next() {
        if flag == wobble_lib::office_doc::EXTRACT_OFFICE_FLAG {
            let code = match args.next() {
                Some(path) => wobble_lib::office_doc::run_extract_office_cli(std::path::Path::new(&path)),
                None => 2,
            };
            std::process::exit(code);
        }
    }
    wobble_lib::run()
}
