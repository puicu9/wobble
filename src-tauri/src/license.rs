//! 오프라인 우선 Pro 라이선스(Ed25519 `WOB1.`) 및 7일 무료 체험 엔타이틀먼트 관리.
//! 인터넷 연결이나 외부 서버 호출 없이 내장 공개키로 서명을 검증하고 시계 역행을 방어한다.

use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::ed25519::{base64url_decode, verify};
use crate::{app_icon, settings, tray};

/// 라이선스 토큰 접두사 (버전 다운그레이드 방지를 위해 서명 메시지에도 포함)
const TOKEN_PREFIX: &str = "WOB1.";
/// 페이로드 디코딩 이전 최대 Base64url 길이 제한 (과도한 입력 방어)
const MAX_PAYLOAD_BYTES: usize = 1024;
/// 7일 무료 체험 길이 (초)
pub const TRIAL_DURATION_SECS: u64 = 7 * 24 * 60 * 60;
/// 시스템 시계 오차 허용 범위 (5분)
const CLOCK_SKEW_TOLERANCE_SECS: u64 = 300;

/// 라이선스 기능 활성 여부 (`--features license` 빌드 시에만 true, 기본 OFF = 전체 기능 무료 개방)
pub const LICENSING_ENABLED: bool = cfg!(feature = "license");
/// 라이선스 기능 OFF 상태에서 체험·키 활성화 요청 시 반환하는 오류 코드
const LICENSING_DISABLED_ERR: &str = "LICENSING_DISABLED";

const LICENSE_STORE_KEY: &str = "license_key";
const TRIAL_STARTED_KEY: &str = "trial_started_at";
const TRIAL_LAST_SEEN_KEY: &str = "trial_last_seen_at";

/// Wobble 상용 Ed25519 검증 공개키 (32바이트).
/// 개인키는 절대 앱 바이너리나 저장소에 포함하지 않으며, 저장소 밖에서 관리하는 키 발급 Worker(`polar-keygen-worker.js`)의 비밀 변수에만 보관한다.
/// 상용 배포 전 소유자가 생성한 키쌍의 공개키 바이트로 교체한다.
pub const PROD_PUBLIC_KEY: [u8; 32] = [
    0xd7, 0x5a, 0x98, 0x01, 0x82, 0xb1, 0x0a, 0xb7, 0xd5, 0x4b, 0xfe, 0xd3, 0xc9, 0x64, 0x07, 0x3a,
    0x0e, 0xe1, 0x72, 0xf3, 0xda, 0xa6, 0x23, 0x25, 0xaf, 0x02, 0x1a, 0x68, 0xf7, 0x07, 0x51, 0x1a,
];

/// `WOB1.` 토큰 내부 JSON 클레임 (개인정보 비수록 원칙: 이메일·이름 미포함)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenseClaims {
    /// 규격 버전 (반드시 1)
    pub v: u32,
    /// 제품 식별자 (반드시 "wobble")
    pub prod: String,
    /// 등급 (반드시 "pro")
    pub tier: String,
    /// 주문/라이선스 고유 ID (비어 있지 않고 64바이트 이하)
    pub id: String,
    /// 발급 시각 (Unix epoch 초)
    pub iat: u64,
    /// 허용 기기 수 (1 이상)
    pub seats: u32,
    /// 발급 채널 (선택: "polar" | "paddle" | "manual")
    #[serde(default)]
    pub src: Option<String>,
}

/// 엔타이틀먼트 상태 구분
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanKind {
    Free,
    Trial,
    Expired,
    Pro,
}

/// 프론트엔드 및 트레이 동기화용 엔타이틀먼트 요약 정보
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct EntitlementInfo {
    pub plan: PlanKind,
    pub is_pro: bool,
    pub trial_days_left: u32,
    pub trial_started_at: u64,
    pub license_id_masked: String,
    pub license_key_masked: String,
    pub seats: u32,
    pub store_edition: bool,
    /// 라이선스 기능 활성 여부 (false이면 프론트에서 라이선스 UI를 숨긴다)
    pub licensing_enabled: bool,
}

/// 전역 엔타이틀먼트 상태 (Tauri managed state)
pub struct EntitlementState {
    inner: Mutex<EntitlementSnapshot>,
}

#[derive(Clone)]
struct EntitlementSnapshot {
    license_key: String,
    trial_started_at: u64,
    trial_last_seen_at: u64,
    info: EntitlementInfo,
    /// 시계 전진이 감지되어 trial_last_seen_at을 저장소에 반영해야 하는지 여부
    last_seen_dirty: bool,
}

impl EntitlementState {
    /// 저장소에서 라이선스·체험 상태를 읽어 초기화한다. (손상·변조 시에도 앱을 멈추지 않고 안전 폴백)
    pub fn load(app: &AppHandle) -> Self {
        let now = current_unix_secs();
        let license_key = settings::read_store::<String>(app, LICENSE_STORE_KEY)
            .trim()
            .to_string();
        let trial_started_at = settings::read_store::<u64>(app, TRIAL_STARTED_KEY);
        let trial_last_seen_at = settings::read_store::<u64>(app, TRIAL_LAST_SEEN_KEY);

        let snapshot = evaluate(now, license_key, trial_started_at, trial_last_seen_at);
        if snapshot.last_seen_dirty {
            let _ = settings::write_store(app, TRIAL_LAST_SEEN_KEY, &snapshot.trial_last_seen_at);
        }
        Self {
            inner: Mutex::new(snapshot),
        }
    }

    /// 현재 Pro 기능 사용 가능 여부를 빠르게 반환한다.
    pub fn is_pro(&self) -> bool {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .info
            .is_pro
    }

    /// 현재 엔타이틀먼트 상세 정보를 반환한다.
    #[allow(dead_code)]
    pub fn info(&self) -> EntitlementInfo {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .info
            .clone()
    }
}

/// 현재 Unix epoch 초를 반환한다.
pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `WOB1.<b64url_payload>.<b64url_sig>` 토큰을 지정한 공개키로 검증하고 클레임을 반환한다.
pub fn verify_token_with_key(token: &str, public_key: &[u8; 32]) -> Result<LicenseClaims, String> {
    let trimmed = token.trim();
    let Some(rest) = trimmed.strip_prefix(TOKEN_PREFIX) else {
        return Err("INVALID_KEY:prefix".into());
    };
    let mut parts = rest.split('.');
    let (Some(payload_b64), Some(sig_b64), None) = (parts.next(), parts.next(), parts.next())
    else {
        return Err("INVALID_KEY:format".into());
    };
    if payload_b64.is_empty() || payload_b64.len() > MAX_PAYLOAD_BYTES {
        return Err("INVALID_KEY:payload_len".into());
    }

    let sig_bytes = base64url_decode(sig_b64).ok_or_else(|| "INVALID_KEY:sig_b64".to_string())?;
    let sig: [u8; 64] = sig_bytes
        .try_into()
        .map_err(|_| "INVALID_KEY:sig_len".to_string())?;

    // 도메인 분리 서명 대상: "WOB1." + <b64url_payload>
    let mut signed_msg = Vec::with_capacity(TOKEN_PREFIX.len() + payload_b64.len());
    signed_msg.extend_from_slice(TOKEN_PREFIX.as_bytes());
    signed_msg.extend_from_slice(payload_b64.as_bytes());

    if !verify(public_key, &signed_msg, &sig) {
        return Err("INVALID_KEY:signature".into());
    }

    let payload_bytes =
        base64url_decode(payload_b64).ok_or_else(|| "INVALID_KEY:payload_b64".to_string())?;
    let claims: LicenseClaims =
        serde_json::from_slice(&payload_bytes).map_err(|_| "INVALID_KEY:json".to_string())?;

    if claims.v != 1
        || claims.prod != "wobble"
        || claims.tier != "pro"
        || claims.id.trim().is_empty()
        || claims.id.len() > 64
        || claims.seats < 1
    {
        return Err("INVALID_KEY:claims".into());
    }

    Ok(claims)
}

/// 주문 ID 마스킹 (앞 7자만 유지하고 나머지는 불릿 처리)
fn mask_id(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    if chars.len() <= 4 {
        return "••••".into();
    }
    let prefix: String = chars.iter().take(chars.len().min(7)).collect();
    format!("{prefix}••••")
}

/// 라이선스 스위치(`LICENSING_ENABLED`)를 반영해 엔타이틀먼트를 판정한다.
/// OFF이면 저장된 키·체험 기록과 무관하게 전체 기능을 개방하되, 저장값은 보존해 ON 전환 시 그대로 복원된다.
fn evaluate(
    now: u64,
    license_key: String,
    trial_started_at: u64,
    trial_last_seen_at: u64,
) -> EntitlementSnapshot {
    if !LICENSING_ENABLED {
        return EntitlementSnapshot {
            license_key,
            trial_started_at,
            trial_last_seen_at,
            last_seen_dirty: false,
            info: EntitlementInfo {
                plan: PlanKind::Pro,
                is_pro: true,
                trial_days_left: 0,
                trial_started_at,
                license_id_masked: String::new(),
                license_key_masked: String::new(),
                seats: 0,
                store_edition: cfg!(feature = "ms-store"),
                licensing_enabled: false,
            },
        };
    }
    build_snapshot(now, license_key, trial_started_at, trial_last_seen_at, &PROD_PUBLIC_KEY)
}

/// 현재 시각과 저장된 키·체험 시각을 바탕으로 엔타이틀먼트를 판정한다. (순수 함수, 단위 테스트 공용)
fn build_snapshot(
    now: u64,
    license_key: String,
    trial_started_at: u64,
    trial_last_seen_at: u64,
    public_key: &[u8; 32],
) -> EntitlementSnapshot {
    let store_edition = cfg!(feature = "ms-store");

    // 1. 유효한 Pro 라이선스 키가 있으면 체험 상태와 무관하게 즉시 Pro 인정
    if !license_key.is_empty() {
        if let Ok(claims) = verify_token_with_key(&license_key, public_key) {
            return EntitlementSnapshot {
                license_key,
                trial_started_at,
                trial_last_seen_at,
                last_seen_dirty: false,
                info: EntitlementInfo {
                    plan: PlanKind::Pro,
                    is_pro: true,
                    trial_days_left: 0,
                    trial_started_at,
                    license_id_masked: mask_id(&claims.id),
                    license_key_masked: "WOB1.••••••••••••••••".into(),
                    seats: claims.seats,
                    store_edition,
                    licensing_enabled: true,
                },
            };
        }
    }

    // 2. 체험 시작 이력이 없으면 Free
    if trial_started_at == 0 {
        return EntitlementSnapshot {
            license_key: String::new(),
            trial_started_at: 0,
            trial_last_seen_at,
            last_seen_dirty: false,
            info: EntitlementInfo {
                plan: PlanKind::Free,
                is_pro: false,
                trial_days_left: 0,
                trial_started_at: 0,
                license_id_masked: String::new(),
                license_key_masked: String::new(),
                seats: 0,
                store_edition,
                licensing_enabled: true,
            },
        };
    }

    // 3. 미래 시각·시계 역행·7일 경과 검사 (V18)
    let future_tamper = trial_started_at > now.saturating_add(CLOCK_SKEW_TOLERANCE_SECS);
    let clock_rollback = now.saturating_add(CLOCK_SKEW_TOLERANCE_SECS) < trial_last_seen_at;
    let elapsed = now.saturating_sub(trial_started_at);

    if future_tamper || clock_rollback || elapsed >= TRIAL_DURATION_SECS {
        return EntitlementSnapshot {
            license_key: String::new(),
            trial_started_at,
            trial_last_seen_at,
            last_seen_dirty: false,
            info: EntitlementInfo {
                plan: PlanKind::Expired,
                is_pro: false,
                trial_days_left: 0,
                trial_started_at,
                license_id_masked: String::new(),
                license_key_masked: String::new(),
                seats: 0,
                store_edition,
                licensing_enabled: true,
            },
        };
    }

    let remaining_secs = TRIAL_DURATION_SECS - elapsed;
    let trial_days_left = remaining_secs.div_ceil(86_400).clamp(1, 7) as u32;
    let new_last_seen = trial_last_seen_at.max(now);
    let last_seen_dirty = new_last_seen > trial_last_seen_at;

    EntitlementSnapshot {
        license_key: String::new(),
        trial_started_at,
        trial_last_seen_at: new_last_seen,
        last_seen_dirty,
        info: EntitlementInfo {
            plan: PlanKind::Trial,
            is_pro: true,
            trial_days_left,
            trial_started_at,
            license_id_masked: String::new(),
            license_key_masked: String::new(),
            seats: 0,
            store_edition,
            licensing_enabled: true,
        },
    }
}

/// 엔타이틀먼트 변경 후 트레이·앱 아이콘·오버레이/펫 창을 즉시 동기화한다.
fn sync_after_change(app: &AppHandle, info: &EntitlementInfo) {
    app_icon::sync_icon(app, info.is_pro);
    tray::refresh_menu(app);
    let _ = app.emit("entitlement-changed", info);
    let state = app.state::<settings::SettingsState>();
    let _ = app.emit("settings-changed", &state.current());
    let _ = app.emit("pet-settings-changed", &state.pet_settings());
}

/// 현재 엔타이틀먼트 상태 조회 (체험 중이면 경과 시간·시계 역행 재평가)
#[tauri::command]
pub fn get_entitlement(app: AppHandle, state: State<'_, EntitlementState>) -> EntitlementInfo {
    let now = current_unix_secs();
    let (prev_is_pro, next_snapshot) = {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        let prev_is_pro = guard.info.is_pro;
        let updated = evaluate(
            now,
            guard.license_key.clone(),
            guard.trial_started_at,
            guard.trial_last_seen_at,
        );
        *guard = updated.clone();
        (prev_is_pro, updated)
    };
    if next_snapshot.last_seen_dirty {
        let _ = settings::write_store(&app, TRIAL_LAST_SEEN_KEY, &next_snapshot.trial_last_seen_at);
    }
    if prev_is_pro != next_snapshot.info.is_pro {
        sync_after_change(&app, &next_snapshot.info);
    }
    next_snapshot.info
}

/// 7일 오프라인 무료 체험을 수동으로 1회 시작한다. (⚑C5 확정)
#[tauri::command]
pub fn start_trial(
    app: AppHandle,
    state: State<'_, EntitlementState>,
) -> Result<EntitlementInfo, String> {
    if !LICENSING_ENABLED {
        return Err(LICENSING_DISABLED_ERR.into());
    }
    let now = current_unix_secs();
    let next_snapshot = {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        if guard.info.plan == PlanKind::Pro {
            return Ok(guard.info.clone());
        }
        if guard.trial_started_at > 0 {
            return Err("TRIAL_ALREADY_USED".into());
        }
        let updated = evaluate(now, guard.license_key.clone(), now, now);
        *guard = updated.clone();
        updated
    };

    settings::write_store(&app, TRIAL_STARTED_KEY, &next_snapshot.trial_started_at)?;
    settings::write_store(&app, TRIAL_LAST_SEEN_KEY, &next_snapshot.trial_last_seen_at)?;
    sync_after_change(&app, &next_snapshot.info);
    Ok(next_snapshot.info)
}

/// 오프라인 Ed25519 서명 라이선스 키(`WOB1.`)를 검증하고 저장한다.
#[tauri::command]
pub fn activate_license(
    app: AppHandle,
    state: State<'_, EntitlementState>,
    key: String,
) -> Result<EntitlementInfo, String> {
    if !LICENSING_ENABLED {
        return Err(LICENSING_DISABLED_ERR.into());
    }
    let trimmed = key.trim().to_string();
    let _claims = verify_token_with_key(&trimmed, &PROD_PUBLIC_KEY)?;
    let now = current_unix_secs();

    let next_snapshot = {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        let updated = evaluate(
            now,
            trimmed.clone(),
            guard.trial_started_at,
            guard.trial_last_seen_at,
        );
        *guard = updated.clone();
        updated
    };

    settings::write_store(&app, LICENSE_STORE_KEY, &trimmed)?;
    sync_after_change(&app, &next_snapshot.info);
    Ok(next_snapshot.info)
}

/// 저장된 라이선스 키를 해제한다. (설정의 Pro 선호값은 비파괴 보존)
#[tauri::command]
pub fn deactivate_license(
    app: AppHandle,
    state: State<'_, EntitlementState>,
) -> Result<EntitlementInfo, String> {
    let now = current_unix_secs();
    let next_snapshot = {
        let mut guard = state.inner.lock().unwrap_or_else(|e| e.into_inner());
        let updated = evaluate(
            now,
            String::new(),
            guard.trial_started_at,
            guard.trial_last_seen_at,
        );
        *guard = updated.clone();
        updated
    };

    settings::write_store(&app, LICENSE_STORE_KEY, &"")?;
    sync_after_change(&app, &next_snapshot.info);
    Ok(next_snapshot.info)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ed25519::{base64url_encode, sign_for_test};

    const TEST_SEED: [u8; 32] = [0x42; 32];

    fn make_token(claims_json: &str) -> ([u8; 32], String) {
        let payload_b64 = base64url_encode(claims_json.as_bytes());
        let msg = format!("{TOKEN_PREFIX}{payload_b64}");
        let (pk, sig) = sign_for_test(&TEST_SEED, msg.as_bytes());
        let sig_b64 = base64url_encode(&sig);
        (pk, format!("{TOKEN_PREFIX}{payload_b64}.{sig_b64}"))
    }

    #[test]
    fn valid_wob1_token_verifies_and_trims() {
        let (pk, token) = make_token(
            r#"{"v":1,"prod":"wobble","tier":"pro","id":"ord_01JTEST12345","iat":1764806400,"seats":3,"src":"polar"}"#,
        );
        let padded = format!("  {token} \n");
        let claims = verify_token_with_key(&padded, &pk).expect("유효 토큰 통과");
        assert_eq!(claims.id, "ord_01JTEST12345");
        assert_eq!(claims.seats, 3);
    }

    #[test]
    fn tampered_or_wrong_claims_token_is_rejected() {
        let (pk, token) = make_token(
            r#"{"v":1,"prod":"wobble","tier":"pro","id":"ord_01JTEST12345","iat":1764806400,"seats":3}"#,
        );
        // 마지막 문자 변조
        let mut tampered = token.clone();
        let last = tampered.pop().unwrap();
        tampered.push(if last == 'A' { 'B' } else { 'A' });
        assert!(verify_token_with_key(&tampered, &pk).is_err());

        // 다른 제품명 클레임으로 서명된 키 거부
        let (pk2, wrong_prod) = make_token(
            r#"{"v":1,"prod":"other","tier":"pro","id":"ord_1","iat":1764806400,"seats":3}"#,
        );
        assert!(verify_token_with_key(&wrong_prod, &pk2).is_err());

        // 잘못된 접두사·빈 ID 거부
        assert!(verify_token_with_key("abc-123", &pk).is_err());
        let (pk3, empty_id) = make_token(
            r#"{"v":1,"prod":"wobble","tier":"pro","id":"","iat":1764806400,"seats":3}"#,
        );
        assert!(verify_token_with_key(&empty_id, &pk3).is_err());
    }

    #[test]
    fn trial_lifecycle_clock_rollback_and_pro_override() {
        let (pk, token) = make_token(
            r#"{"v":1,"prod":"wobble","tier":"pro","id":"ord_01J99999","iat":1764806400,"seats":3}"#,
        );
        let t0 = 1_764_806_400u64;

        // 1. 초기 상태: Free
        let free = build_snapshot(t0, String::new(), 0, 0, &pk);
        assert_eq!(free.info.plan, PlanKind::Free);
        assert!(!free.info.is_pro);

        // 2. 체험 시작 직후: Trial D-7
        let d7 = build_snapshot(t0 + 10, String::new(), t0, t0, &pk);
        assert_eq!(d7.info.plan, PlanKind::Trial);
        assert!(d7.info.is_pro);
        assert_eq!(d7.info.trial_days_left, 7);
        assert!(d7.last_seen_dirty);

        // 3. 3일 경과: Trial D-4
        let d4 = build_snapshot(t0 + 3 * 86_400 + 1, String::new(), t0, t0 + 86_400, &pk);
        assert_eq!(d4.info.plan, PlanKind::Trial);
        assert_eq!(d4.info.trial_days_left, 4);

        // 4. 시계 역행 (last_seen보다 1시간 뒤로 돌림): 즉시 Expired
        let rollback = build_snapshot(t0 + 86_400 - 3600, String::new(), t0, t0 + 86_400, &pk);
        assert_eq!(rollback.info.plan, PlanKind::Expired);
        assert!(!rollback.info.is_pro);

        // 5. 미래 시작 시각 변조: Expired
        let future = build_snapshot(t0, String::new(), t0 + 3600, t0, &pk);
        assert_eq!(future.info.plan, PlanKind::Expired);
        assert!(!future.info.is_pro);

        // 6. 7일 경과 만료: Expired
        let expired = build_snapshot(t0 + TRIAL_DURATION_SECS, String::new(), t0, t0, &pk);
        assert_eq!(expired.info.plan, PlanKind::Expired);
        assert!(!expired.info.is_pro);

        // 7. 만료 상태에서도 유효한 WOB1 키 입력 시 즉시 Pro 복구
        let pro = build_snapshot(t0 + TRIAL_DURATION_SECS + 100, token, t0, t0, &pk);
        assert_eq!(pro.info.plan, PlanKind::Pro);
        assert!(pro.info.is_pro);
        assert_eq!(pro.info.license_id_masked, "ord_01J••••");

        // 8. 부팅 시 저장된 키가 변조되어 있으면 크래시 없이 안전 폴백
        let corrupted = build_snapshot(t0, "WOB1.bad.sig".into(), 0, 0, &pk);
        assert_eq!(corrupted.info.plan, PlanKind::Free);
        assert!(!corrupted.info.is_pro);
    }
}
