//! Windows DPAPI(`CryptProtectData` / `CryptUnprotectData`) 기반 민감 문자열 암호화/복호화 유틸리티.
//! 외부 크레이트 의존성 없이 `crypt32` / `kernel32` FFI로 구현한다.

use crate::preset::{base64_decode, base64_encode};

/// 암호화된 문자열 접두사 (평문과 구분해 자동 마이그레이션에 사용)
pub const DPAPI_PREFIX: &str = "dpapi:";

/// 평문 API 키를 DPAPI로 암호화해 `"dpapi:<base64>"` 형태로 반환한다.
/// 빈 문자열은 암호화하지 않고 빈 문자열 그대로 반환한다.
pub fn protect(plaintext: &str) -> Result<String, String> {
    let trimmed = plaintext.trim();
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    // 이미 암호화된 접두사가 붙어 있으면 그대로 유지한다.
    if trimmed.starts_with(DPAPI_PREFIX) {
        return Ok(trimmed.to_string());
    }
    let encrypted = protect_bytes(trimmed.as_bytes())?;
    Ok(format!("{DPAPI_PREFIX}{}", base64_encode(&encrypted)))
}

/// `"dpapi:<base64>"` 또는 레거시 평문 문자열을 복호화한다.
/// 접두사가 없으면 레거시 평문으로 간주해 `(평문, migrated_needed = true)`를 반환한다.
pub fn unprotect_or_legacy(stored: &str) -> Result<(String, bool), String> {
    let trimmed = stored.trim();
    if trimmed.is_empty() {
        return Ok((String::new(), false));
    }
    let Some(b64) = trimmed.strip_prefix(DPAPI_PREFIX) else {
        // 기존 v0.3 평문 키 → 복호화 불필요, 저장 시 DPAPI 이관 필요
        return Ok((trimmed.to_string(), true));
    };
    let raw = base64_decode(b64).ok_or_else(|| "DPAPI Base64 디코딩 실패".to_string())?;
    let plain_bytes = unprotect_bytes(&raw)?;
    let plain = String::from_utf8(plain_bytes)
        .map_err(|e| format!("DPAPI 복호화 UTF-8 변환 실패: {e}"))?;
    Ok((plain, false))
}

#[cfg(target_os = "windows")]
mod win {
    use core::ffi::c_void;

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            p_data_in: *const DataBlob,
            sz_data_descr: *const u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            p_data_in: *const DataBlob,
            ppsz_data_descr: *mut *mut u16,
            p_optional_entropy: *const DataBlob,
            pv_reserved: *mut c_void,
            p_prompt_struct: *mut c_void,
            dw_flags: u32,
            p_data_out: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(hmem: *mut c_void) -> *mut c_void;
    }

    pub fn protect_bytes(data: &[u8]) -> Result<Vec<u8>, String> {
        let mut input = DataBlob {
            cb_data: u32::try_from(data.len()).map_err(|_| "데이터가 너무 큽니다.".to_string())?,
            pb_data: data.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &mut input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err("DPAPI 암호화(CryptProtectData)에 실패했습니다.".into());
        }
        let result =
            unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) }.to_vec();
        unsafe {
            LocalFree(output.pb_data as *mut c_void);
        }
        Ok(result)
    }

    pub fn unprotect_bytes(data: &[u8]) -> Result<Vec<u8>, String> {
        let mut input = DataBlob {
            cb_data: u32::try_from(data.len()).map_err(|_| "데이터가 너무 큽니다.".to_string())?,
            pb_data: data.as_ptr() as *mut u8,
        };
        let mut output = DataBlob {
            cb_data: 0,
            pb_data: std::ptr::null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &mut input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pb_data.is_null() {
            return Err("DPAPI 복호화(CryptUnprotectData)에 실패했습니다.".into());
        }
        let result =
            unsafe { std::slice::from_raw_parts(output.pb_data, output.cb_data as usize) }.to_vec();
        unsafe {
            LocalFree(output.pb_data as *mut c_void);
        }
        Ok(result)
    }
}

#[cfg(target_os = "windows")]
use win::{protect_bytes, unprotect_bytes};

#[cfg(not(target_os = "windows"))]
fn protect_bytes(data: &[u8]) -> Result<Vec<u8>, String> {
    Ok(data.to_vec())
}

#[cfg(not(target_os = "windows"))]
fn unprotect_bytes(data: &[u8]) -> Result<Vec<u8>, String> {
    Ok(data.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trip_and_legacy_detection() {
        assert_eq!(protect("").unwrap(), "");
        assert_eq!(unprotect_or_legacy("").unwrap(), (String::new(), false));

        // 레거시 평문 키 감지
        let (plain, needs_migration) = unprotect_or_legacy("sk-legacy-plain-key").unwrap();
        assert_eq!(plain, "sk-legacy-plain-key");
        assert!(needs_migration);

        // DPAPI 암호화 및 복호화 왕복
        let secret = "AIzaSyTestKey_한글_12345!";
        let encrypted = protect(secret).unwrap();
        assert!(encrypted.starts_with(DPAPI_PREFIX));
        assert_ne!(encrypted, secret);

        // 이미 암호화된 값을 다시 protect해도 이중 암호화되지 않음
        assert_eq!(protect(&encrypted).unwrap(), encrypted);

        let (decrypted, needs_migration2) = unprotect_or_legacy(&encrypted).unwrap();
        assert_eq!(decrypted, secret);
        assert!(!needs_migration2);

        // 손상된 DPAPI 블롭은 크래시 대신 Err 반환
        assert!(unprotect_or_legacy("dpapi:not_valid_base64!!!").is_err());
        assert!(unprotect_or_legacy("dpapi:AAAA").is_err());
    }
}
