//! F51: `.wobblepack` v2 스킬·워크플로우·앱 프로필 팩 내보내기/가져오기 (⚑V7-7 A안)
//! - 스키마 `2` 외·필수 배열 누락·2MB 초과 → `E33:INVALID_WOBBLE_PACK`
//! - 공식 서명: `signature` 제외 정규화 JSON(`skills`→`workflows`→`app_profiles`→`meta` 고정 순서) 바이트를
//!   `crate::ed25519::verify(&PROD_PUBLIC_KEY, ..)`로 검증 → 통과 시에만 `verified_official = true`
//! - 외부 연동 기본 비활성: 가져온 `send_webhook`/`mcp_tool` 단계는 `disabled_by_import = true` 강제,
//!   `meta.webhook_urls`는 `AiSettings.webhook_url`에 절대 덮어쓰지 않는다. 가져온 단축키·예약은 비운다.

use std::collections::HashSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::license::EntitlementState;
use crate::settings::{
    AiSettings, AppContextProfile, AxWorkflow, CustomSkill, SettingsState, FREE_IMPORT_SKILLS, MAX_APP_PROFILES,
    MAX_AX_WORKFLOWS, MAX_CUSTOM_SKILLS,
};

pub const PACK_SCHEMA: u32 = 2;
pub const MAX_PACK_BYTES: u64 = 2 * 1024 * 1024;
pub const PACK_EXTENSION: &str = "wobblepack";
const ERR_INVALID: &str = "E33:INVALID_WOBBLE_PACK";
const MAX_META_TEXT: usize = 200;

/// 팩 메타데이터
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WobblePackMeta {
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub exported_at: u64,
    /// 참조된 웹훅 출처 목록 (가져오기 시 기본 비활성 — 설정값에 절대 반영하지 않음)
    pub webhook_urls: Vec<String>,
    /// 참조된 MCP 서버명 목록 (가져오기 시 기본 비활성)
    pub mcp_server_refs: Vec<String>,
}

/// `.wobblepack` v2 파일 본문 (필수 배열은 `Option`으로 받아 누락을 E33으로 구분한다)
#[derive(Clone, Debug, Default, Deserialize)]
struct RawPack {
    schema: Option<u32>,
    skills: Option<Vec<CustomSkill>>,
    workflows: Option<Vec<AxWorkflow>>,
    app_profiles: Option<Vec<AppContextProfile>>,
    meta: Option<WobblePackMeta>,
    #[serde(default)]
    signature: Option<String>,
}

/// 검증을 마친 팩
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct WobblePackV2 {
    pub schema: u32,
    pub skills: Vec<CustomSkill>,
    pub workflows: Vec<AxWorkflow>,
    pub app_profiles: Vec<AppContextProfile>,
    pub meta: WobblePackMeta,
    pub signature: Option<String>,
}

/// 서명 대상 정규화 본문 (키 순서 고정)
#[derive(Serialize)]
struct CanonicalBody<'a> {
    skills: &'a [CustomSkill],
    workflows: &'a [AxWorkflow],
    app_profiles: &'a [AppContextProfile],
    meta: &'a WobblePackMeta,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct WobblePackImportPreview {
    pub file_path: String,
    pub verified_official: bool,
    pub meta: WobblePackMeta,
    pub skills: Vec<CustomSkill>,
    pub workflows: Vec<AxWorkflow>,
    pub app_profiles: Vec<AppContextProfile>,
    pub disabled_webhook_count: usize,
    pub disabled_mcp_ref_count: usize,
    pub permission_warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct WobblePackImportApplied {
    pub imported_skills: usize,
    pub imported_workflows: usize,
    pub imported_profiles: usize,
    pub disabled_external_steps: usize,
}

fn is_external_step(kind: &str) -> bool {
    kind == "send_webhook" || kind == "mcp_tool"
}

/// 서명 대상 바이트를 만든다.
pub(crate) fn canonical_bytes(pack: &WobblePackV2) -> Vec<u8> {
    let body = CanonicalBody {
        skills: &pack.skills,
        workflows: &pack.workflows,
        app_profiles: &pack.app_profiles,
        meta: &pack.meta,
    };
    serde_json::to_vec(&body).unwrap_or_default()
}

/// 공식 서명을 검증한다. (미서명·형식 오류·변조 → false)
pub(crate) fn verify_signature_with(pack: &WobblePackV2, public_key: &[u8; 32]) -> bool {
    let Some(sig_text) = pack.signature.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return false;
    };
    let Some(sig_vec) = crate::ed25519::base64url_decode(sig_text) else {
        return false;
    };
    let Ok(sig) = <[u8; 64]>::try_from(sig_vec.as_slice()) else {
        return false;
    };
    crate::ed25519::verify(public_key, &canonical_bytes(pack), &sig)
}

/// 바이트에서 팩을 파싱·검증한다. (E33)
pub(crate) fn parse_pack(bytes: &[u8]) -> Result<WobblePackV2, String> {
    if bytes.len() as u64 > MAX_PACK_BYTES {
        return Err(ERR_INVALID.into());
    }
    let raw: RawPack = serde_json::from_slice(bytes).map_err(|_| ERR_INVALID.to_string())?;
    if raw.schema != Some(PACK_SCHEMA) {
        return Err(ERR_INVALID.into());
    }
    let (Some(skills), Some(workflows), Some(app_profiles), Some(meta)) =
        (raw.skills, raw.workflows, raw.app_profiles, raw.meta)
    else {
        return Err(ERR_INVALID.into());
    };
    if skills.len() > MAX_CUSTOM_SKILLS || workflows.len() > MAX_AX_WORKFLOWS || app_profiles.len() > MAX_APP_PROFILES {
        return Err(ERR_INVALID.into());
    }
    crate::settings::validate_custom_skills(&skills).map_err(|_| ERR_INVALID.to_string())?;
    crate::settings::validate_ax_workflows(&workflows).map_err(|_| ERR_INVALID.to_string())?;
    Ok(WobblePackV2 { schema: PACK_SCHEMA, skills, workflows, app_profiles, meta, signature: raw.signature })
}

fn read_pack_file(path: &Path) -> Result<WobblePackV2, String> {
    let meta = fs::metadata(path).map_err(|_| "팩 파일을 읽을 수 없습니다".to_string())?;
    if !meta.is_file() {
        return Err("팩 파일을 읽을 수 없습니다".into());
    }
    if meta.len() > MAX_PACK_BYTES {
        return Err(ERR_INVALID.into());
    }
    let bytes = fs::read(path).map_err(|_| "팩 파일을 읽을 수 없습니다".to_string())?;
    parse_pack(&bytes)
}

/// 미리보기를 만든다. (권한 요약 포함)
pub(crate) fn build_preview(file_path: &str, pack: WobblePackV2, public_key: &[u8; 32]) -> WobblePackImportPreview {
    let verified_official = verify_signature_with(&pack, public_key);
    let mut disabled_webhook_count = 0usize;
    let mut disabled_mcp_ref_count = 0usize;
    let mut uses_ocr = false;
    let mut uses_knowledge = false;
    for step in pack.workflows.iter().flat_map(|w| w.steps.iter()) {
        match step.kind.as_str() {
            "send_webhook" => disabled_webhook_count += 1,
            "mcp_tool" => disabled_mcp_ref_count += 1,
            "ocr_file" => uses_ocr = true,
            "knowledge_search" => uses_knowledge = true,
            _ => {}
        }
    }
    let mut permission_warnings = Vec::new();
    if !verified_official {
        permission_warnings.push("unsigned_pack".to_string());
    }
    if disabled_webhook_count > 0 {
        permission_warnings.push(format!("webhook_steps_disabled:{disabled_webhook_count}"));
    }
    if disabled_mcp_ref_count > 0 {
        permission_warnings.push(format!("mcp_steps_disabled:{disabled_mcp_ref_count}"));
    }
    if uses_ocr {
        permission_warnings.push("ocr_file_access".to_string());
    }
    if uses_knowledge {
        permission_warnings.push("knowledge_search".to_string());
    }
    if pack.workflows.iter().any(|w| w.shortcut.is_some() || w.schedule_enabled) {
        permission_warnings.push("triggers_cleared".to_string());
    }
    WobblePackImportPreview {
        file_path: file_path.to_string(),
        verified_official,
        meta: pack.meta,
        skills: pack.skills,
        workflows: pack.workflows,
        app_profiles: pack.app_profiles,
        disabled_webhook_count,
        disabled_mcp_ref_count,
        permission_warnings,
    }
}

fn unique_id(base: &str, taken: &mut HashSet<String>, prefix: &str) -> String {
    let base = if base.trim().is_empty() { prefix.to_string() } else { base.trim().to_string() };
    if taken.insert(base.clone()) {
        return base;
    }
    let mut n = 2usize;
    loop {
        let candidate = format!("{base}_imp{n}");
        if taken.insert(candidate.clone()) {
            return candidate;
        }
        n += 1;
    }
}

/// 선택 항목을 현재 설정에 병합한다. (기존 항목·웹훅 URL은 절대 덮어쓰지 않음)
pub(crate) fn merge_import(
    current: &AiSettings,
    pack: &WobblePackV2,
    selected_skill_ids: &[String],
    selected_workflow_ids: &[String],
    selected_profile_ids: &[String],
    is_pro: bool,
) -> Result<(AiSettings, WobblePackImportApplied), String> {
    let pick = |ids: &[String], id: &str| ids.iter().any(|s| s == id);
    let skills: Vec<&CustomSkill> = pack.skills.iter().filter(|s| pick(selected_skill_ids, &s.id)).collect();
    let workflows: Vec<&AxWorkflow> = pack.workflows.iter().filter(|w| pick(selected_workflow_ids, &w.id)).collect();
    let profiles: Vec<&AppContextProfile> =
        pack.app_profiles.iter().filter(|p| pick(selected_profile_ids, &p.id)).collect();

    // Free: 스킬만 가져오기 가능(합계 4개), 워크플로우·앱 프로필은 Pro 전용 (E10)
    if !is_pro && (!workflows.is_empty() || !profiles.is_empty()) {
        return Err("E10:PRO_REQUIRED".into());
    }
    let skill_limit = if is_pro { MAX_CUSTOM_SKILLS } else { FREE_IMPORT_SKILLS };
    if current.custom_skills.len() + skills.len() > skill_limit {
        return Err(if is_pro { "E19:CUSTOM_SKILLS_MAX_12".into() } else { "E10:PRO_REQUIRED".into() });
    }
    if current.ax_workflows.len() + workflows.len() > MAX_AX_WORKFLOWS {
        return Err("E29:WORKFLOWS_MAX_12".into());
    }
    if current.app_context.custom_profiles.len() + profiles.len() > MAX_APP_PROFILES {
        return Err("E19:APP_PROFILES_MAX_10".into());
    }

    let mut next = current.clone();
    let mut applied = WobblePackImportApplied::default();

    let mut taken: HashSet<String> = next.custom_skills.iter().map(|s| s.id.clone()).collect();
    for s in skills {
        let mut s = s.clone();
        s.id = unique_id(&s.id, &mut taken, "skill_imp");
        next.custom_skills.push(s);
        applied.imported_skills += 1;
    }

    let mut taken: HashSet<String> = next.ax_workflows.iter().map(|w| w.id.clone()).collect();
    for w in workflows {
        let mut w = w.clone();
        w.id = unique_id(&w.id, &mut taken, "wf_imp");
        // 가져온 트리거는 비운다 (사용자가 직접 지정)
        w.shortcut = None;
        w.schedule_enabled = false;
        w.schedule_time = None;
        for step in &mut w.steps {
            if is_external_step(&step.kind) {
                step.disabled_by_import = true;
                applied.disabled_external_steps += 1;
            }
        }
        next.ax_workflows.push(w);
        applied.imported_workflows += 1;
    }

    let mut taken: HashSet<String> = next.app_context.custom_profiles.iter().map(|p| p.id.clone()).collect();
    for p in profiles {
        let mut p = p.clone();
        p.id = unique_id(&p.id, &mut taken, "app_imp");
        p.builtin = false;
        next.app_context.custom_profiles.push(p);
        applied.imported_profiles += 1;
    }
    // 웹훅 URL은 절대 덮어쓰지 않는다
    next.webhook_url = current.webhook_url.clone();
    Ok((next, applied))
}

/// 웹훅 URL에서 출처(스킴+호스트)만 남긴다. (경로·토큰 비노출)
fn webhook_origin(url: &str) -> Option<String> {
    let t = url.trim();
    let (scheme, rest) = t.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = host.rsplit('@').next().unwrap_or(host);
    if host.is_empty() {
        return None;
    }
    Some(format!("{}://{}", scheme.to_ascii_lowercase(), host.to_ascii_lowercase()))
}

fn clip(s: &str, max: usize) -> String {
    s.trim().chars().take(max).collect()
}

/// 내보낼 팩을 만든다.
pub(crate) fn build_export(
    ai: &AiSettings,
    skill_ids: &[String],
    workflow_ids: &[String],
    app_profile_ids: &[String],
    pack_name: &str,
    author: &str,
    description: &str,
    exported_at: u64,
) -> Result<WobblePackV2, String> {
    let skills: Vec<CustomSkill> = ai.custom_skills.iter().filter(|s| skill_ids.contains(&s.id)).cloned().collect();
    let mut workflows: Vec<AxWorkflow> =
        ai.ax_workflows.iter().filter(|w| workflow_ids.contains(&w.id)).cloned().collect();
    let app_profiles: Vec<AppContextProfile> = ai
        .app_context
        .custom_profiles
        .iter()
        .filter(|p| app_profile_ids.contains(&p.id))
        .cloned()
        .collect();
    if skills.is_empty() && workflows.is_empty() && app_profiles.is_empty() {
        return Err("내보낼 항목이 없습니다".into());
    }
    let mut webhook_urls = Vec::new();
    let mut mcp_server_refs: Vec<String> = Vec::new();
    for w in &mut workflows {
        // 개인 트리거는 팩에 싣지 않는다
        w.shortcut = None;
        w.schedule_enabled = false;
        w.schedule_time = None;
        for step in &mut w.steps {
            step.disabled_by_import = false;
            match step.kind.as_str() {
                "send_webhook" => {
                    if let Some(origin) = webhook_origin(&ai.webhook_url) {
                        if !webhook_urls.contains(&origin) {
                            webhook_urls.push(origin);
                        }
                    }
                }
                "mcp_tool" => {
                    let id = step.mcp_server_id.as_deref().unwrap_or("");
                    if let Some(server) = ai.mcp_servers.iter().find(|s| s.id == id) {
                        if !mcp_server_refs.contains(&server.name) {
                            mcp_server_refs.push(server.name.clone());
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let name = clip(pack_name, MAX_META_TEXT);
    Ok(WobblePackV2 {
        schema: PACK_SCHEMA,
        skills,
        workflows,
        app_profiles: app_profiles.into_iter().map(|p| AppContextProfile { builtin: false, ..p }).collect(),
        meta: WobblePackMeta {
            name: if name.is_empty() { "Wobble Pack".into() } else { name },
            description: clip(description, MAX_META_TEXT),
            author: clip(author, MAX_META_TEXT),
            version: env!("CARGO_PKG_VERSION").to_string(),
            exported_at,
            webhook_urls,
            mcp_server_refs,
        },
        signature: None,
    })
}

/// 팩을 원자적으로 쓴다. (`.tmp` → `sync_all` → `rename`)
pub(crate) fn write_pack_atomic(path: &Path, pack: &WobblePackV2) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(pack).map_err(|e| format!("팩 직렬화 실패: {e}"))?;
    if bytes.len() as u64 > MAX_PACK_BYTES {
        return Err(ERR_INVALID.into());
    }
    let tmp = path.with_extension(format!("{PACK_EXTENSION}.tmp"));
    {
        let mut f = fs::File::create(&tmp).map_err(|_| "저장 경로가 올바르지 않습니다".to_string())?;
        f.write_all(&bytes).map_err(|e| format!("팩 파일 쓰기 실패: {e}"))?;
        f.sync_all().map_err(|e| format!("팩 파일 쓰기 실패: {e}"))?;
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("팩 파일 쓰기 실패: {e}")
    })
}

fn validate_target_path(target_path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(target_path.trim());
    let ext_ok = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case(PACK_EXTENSION))
        .unwrap_or(false);
    let parent_ok = p.parent().map(|d| !d.as_os_str().is_empty() && d.is_dir()).unwrap_or(false);
    if !p.is_absolute() || !ext_ok || !parent_ok {
        return Err("저장 경로가 올바르지 않습니다".into());
    }
    Ok(p)
}

fn is_pro(app: &AppHandle) -> bool {
    app.try_state::<EntitlementState>().map(|e| e.is_pro()).unwrap_or(false)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// IPC: 팩 내보내기 (Pro 전용, 원자 쓰기)
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn export_wobble_pack(
    app: AppHandle,
    target_path: String,
    skill_ids: Vec<String>,
    workflow_ids: Vec<String>,
    app_profile_ids: Vec<String>,
    pack_name: String,
    author: String,
    description: String,
) -> Result<(), String> {
    let result = (|| {
        if !is_pro(&app) {
            return Err("E10:PRO_REQUIRED".to_string());
        }
        let path = validate_target_path(&target_path)?;
        let ai = app.state::<SettingsState>().ai_settings();
        let pack =
            build_export(&ai, &skill_ids, &workflow_ids, &app_profile_ids, &pack_name, &author, &description, now_secs())?;
        write_pack_atomic(&path, &pack)
    })();
    crate::error_i18n::localize_result(&app, result)
}

/// IPC: 팩 미리보기 (E33 + ed25519 검증 + 권한 요약)
#[tauri::command]
pub fn preview_wobble_pack(app: AppHandle, file_path: String) -> Result<WobblePackImportPreview, String> {
    let result = read_pack_file(Path::new(file_path.trim()))
        .map(|pack| build_preview(&file_path, pack, &crate::license::PROD_PUBLIC_KEY));
    crate::error_i18n::localize_result(&app, result)
}

/// IPC: 팩 가져오기 적용 (외부 웹훅·MCP 단계 기본 비활성 강제)
#[tauri::command]
pub fn apply_wobble_pack_import(
    app: AppHandle,
    file_path: String,
    selected_skill_ids: Vec<String>,
    selected_workflow_ids: Vec<String>,
    selected_profile_ids: Vec<String>,
) -> Result<WobblePackImportApplied, String> {
    let result = (|| {
        let pack = read_pack_file(Path::new(file_path.trim()))?;
        let state = app.state::<SettingsState>();
        let current = state.ai_settings();
        let (next, applied) = merge_import(
            &current,
            &pack,
            &selected_skill_ids,
            &selected_workflow_ids,
            &selected_profile_ids,
            is_pro(&app),
        )?;
        crate::settings::persist_ai_settings_direct(&app, &state, next)?;
        Ok(applied)
    })();
    crate::error_i18n::localize_result(&app, result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::AxWorkflowStep;

    fn step(kind: &str) -> AxWorkflowStep {
        AxWorkflowStep {
            kind: kind.into(),
            label: kind.into(),
            prompt_template: if kind == "ai_prompt" { Some("{{input}} 요약".into()) } else { None },
            mcp_server_id: if kind == "mcp_tool" { Some("srv1".into()) } else { None },
            mcp_tool_name: if kind == "mcp_tool" { Some("read".into()) } else { None },
            ..Default::default()
        }
    }

    fn sample_pack() -> WobblePackV2 {
        WobblePackV2 {
            schema: 2,
            skills: vec![CustomSkill { id: "s1".into(), label: "요약".into(), prompt: "요약해줘".into(), category: "업무".into() }],
            workflows: vec![AxWorkflow {
                id: "w1".into(),
                name: "보고".into(),
                description: "d".into(),
                steps: vec![step("ai_prompt"), step("send_webhook"), step("mcp_tool")],
                shortcut: Some("Ctrl+Alt+9".into()),
                schedule_enabled: true,
                schedule_time: Some("09:00".into()),
            }],
            app_profiles: vec![AppContextProfile {
                id: "p1".into(),
                exe_names: vec!["code.exe".into()],
                display_name: "Code".into(),
                recommended_role: "dev".into(),
                builtin: true,
                ..Default::default()
            }],
            meta: WobblePackMeta { name: "팩".into(), version: "0.7.0".into(), ..Default::default() },
            signature: None,
        }
    }

    fn to_file_bytes(pack: &WobblePackV2) -> Vec<u8> {
        serde_json::to_vec(pack).unwrap()
    }

    #[test]
    fn roundtrip_and_schema_rejection_v45() {
        let pack = sample_pack();
        let parsed = parse_pack(&to_file_bytes(&pack)).unwrap();
        assert_eq!(parsed, pack);
        // 잘못된 schema → E33
        let mut v: serde_json::Value = serde_json::from_slice(&to_file_bytes(&pack)).unwrap();
        v["schema"] = serde_json::json!(1);
        assert_eq!(parse_pack(&serde_json::to_vec(&v).unwrap()).unwrap_err(), ERR_INVALID);
        // 필수 배열 누락 → E33
        let mut v: serde_json::Value = serde_json::from_slice(&to_file_bytes(&pack)).unwrap();
        v.as_object_mut().unwrap().remove("app_profiles");
        assert_eq!(parse_pack(&serde_json::to_vec(&v).unwrap()).unwrap_err(), ERR_INVALID);
        // 2MB 초과 → E33
        let big = vec![b' '; (MAX_PACK_BYTES + 1) as usize];
        assert_eq!(parse_pack(&big).unwrap_err(), ERR_INVALID);
        assert_eq!(parse_pack(b"not json").unwrap_err(), ERR_INVALID);
    }

    #[test]
    fn official_signature_verify_and_tamper_v45() {
        let seed = [7u8; 32];
        let mut pack = sample_pack();
        let (pk, sig) = crate::ed25519::sign_for_test(&seed, &canonical_bytes(&pack));
        pack.signature = Some(crate::ed25519::base64url_encode(&sig));
        // 파일 라운드트립 후에도 검증 통과
        let parsed = parse_pack(&to_file_bytes(&pack)).unwrap();
        assert!(verify_signature_with(&parsed, &pk));
        assert!(build_preview("x", parsed.clone(), &pk).verified_official);
        // 1바이트 변조 → false
        let mut tampered = parsed.clone();
        tampered.meta.name.push('!');
        assert!(!verify_signature_with(&tampered, &pk));
        let mut bad_sig = sig;
        bad_sig[0] ^= 1;
        let mut tampered_sig = parsed.clone();
        tampered_sig.signature = Some(crate::ed25519::base64url_encode(&bad_sig));
        assert!(!verify_signature_with(&tampered_sig, &pk));
        // 미서명·운영 키 불일치 → false (가져오기는 허용, 경고 배지)
        let mut unsigned = parsed;
        unsigned.signature = None;
        let preview = build_preview("x", unsigned, &crate::license::PROD_PUBLIC_KEY);
        assert!(!preview.verified_official);
        assert!(preview.permission_warnings.contains(&"unsigned_pack".to_string()));
        assert_eq!(preview.disabled_webhook_count, 1);
        assert_eq!(preview.disabled_mcp_ref_count, 1);
    }

    #[test]
    fn import_forces_external_steps_disabled_v45() {
        let pack = sample_pack();
        let mut current = AiSettings::default();
        current.webhook_url = "https://my.example/hook".into();
        current.custom_skills = vec![CustomSkill { id: "s1".into(), label: "기존".into(), prompt: "p".into(), category: String::new() }];
        let (next, applied) = merge_import(
            &current,
            &pack,
            &["s1".into()],
            &["w1".into()],
            &["p1".into()],
            true,
        )
        .unwrap();
        assert_eq!(applied, WobblePackImportApplied { imported_skills: 1, imported_workflows: 1, imported_profiles: 1, disabled_external_steps: 2 });
        // 기존 스킬은 보존, 충돌 ID는 새 ID로
        assert_eq!(next.custom_skills[0].label, "기존");
        assert_ne!(next.custom_skills[1].id, "s1");
        let wf = &next.ax_workflows[0];
        assert!(wf.steps.iter().filter(|s| is_external_step(&s.kind)).all(|s| s.disabled_by_import));
        assert!(!wf.steps[0].disabled_by_import);
        assert!(wf.shortcut.is_none() && !wf.schedule_enabled && wf.schedule_time.is_none());
        assert!(!next.app_context.custom_profiles[0].builtin);
        assert_eq!(next.webhook_url, "https://my.example/hook");
        // Free: 워크플로우/프로필 → E10, 스킬은 합계 4개까지
        assert_eq!(merge_import(&current, &pack, &[], &["w1".into()], &[], false).unwrap_err(), "E10:PRO_REQUIRED");
        assert!(merge_import(&current, &pack, &["s1".into()], &[], &[], false).is_ok());
    }

    #[test]
    fn export_strips_triggers_and_secrets_v45() {
        let mut ai = AiSettings::default();
        ai.webhook_url = "https://hooks.example.com/services/SECRET/TOKEN".into();
        let pack = sample_pack();
        ai.custom_skills = pack.skills.clone();
        ai.ax_workflows = pack.workflows.clone();
        assert_eq!(build_export(&ai, &[], &[], &[], "", "", "", 1).unwrap_err(), "내보낼 항목이 없습니다");
        let out = build_export(&ai, &["s1".into()], &["w1".into()], &[], "팩", "me", "", 1).unwrap();
        assert_eq!(out.meta.webhook_urls, vec!["https://hooks.example.com".to_string()]);
        assert!(out.workflows[0].shortcut.is_none() && !out.workflows[0].schedule_enabled);
        // 내보낸 팩은 다시 파싱 가능
        let dir = std::env::temp_dir().join(format!("wobble_pack_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("t.wobblepack");
        write_pack_atomic(&path, &out).unwrap();
        assert_eq!(read_pack_file(&path).unwrap(), out);
        let _ = fs::remove_dir_all(&dir);
    }
}
