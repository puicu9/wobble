use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_store::StoreExt;

use crate::dpapi;
use crate::images;
use crate::license::EntitlementState;
use crate::shake::ShakeConfig;
use crate::spotlight;
use crate::tray;

const STORE_FILE: &str = "settings.json";
const STORE_KEY: &str = "settings";
const PET_STORE_KEY: &str = "pet";
const AI_STORE_KEY: &str = "ai";
const TODOS_STORE_KEY: &str = "todos";
const USAGE_STATS_STORE_KEY: &str = "usage_stats";
const FIRST_RUN_KEY: &str = "first_run_done";
const LANGUAGE_STORE_KEY: &str = "language";
const CURSOR_SHAPES: [&str; 4] = ["ring", "target", "crosshair", "arrow"];
const CURSOR_MODES: [&str; 3] = ["shape", "emoji", "image"];
const EMOJI_STYLES: [&str; 2] = ["single", "cycle"];
const CHARACTER_ORDERS: [&str; 2] = ["sequence", "random"];
const CHARACTER_CYCLES: [&str; 2] = ["shake", "timer"];
const PET_KINDS: [&str; 7] = ["cat", "dog", "rabbit", "bear", "fox", "panda", "image"];
const PET_ACCESSORIES: [&str; 5] = ["none", "glasses", "beret", "muffler", "headset"];
const AI_ROLES: [&str; 5] = ["general", "dev", "writer", "tutor", "coach"];
const WELLNESS_INTERVALS: [u32; 4] = [0, 30, 45, 60];
const MAX_CUSTOM_SKILLS: usize = 4;
const MAX_SKILL_LABEL_LEN: usize = 20;
const MAX_SKILL_PROMPT_LEN: usize = 500;
const MAX_TODOS: usize = 30;
const MAX_TODO_TEXT_LEN: usize = 120;
const HOTSPOTS: [&str; 2] = ["center", "top-left"];
const REAL_CURSORS: [&str; 2] = ["hide", "show"];
const TOGGLES: [&str; 2] = ["on", "off"];
const RIPPLE_BUTTON_ORDER: [&str; 3] = ["left", "right", "middle"];
const LANGUAGES: [&str; 3] = ["auto", "ko", "en"];

/// 언어 설정 및 해석 결과 (설정 창 ↔ Rust ↔ 트레이 공유)
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LanguageInfo {
    /// 저장된 설정값 ("auto" | "ko" | "en")
    pub setting: String,
    /// 실제 표시 언어 ("ko" | "en")
    pub resolved: String,
}

/// 앱 설정값 (설정 창 ↔ Rust ↔ 오버레이 공유)
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    /// 표시 방식 (shape | emoji | image)
    pub cursor_mode: String,
    /// 커서 모양 (ring | target | crosshair | arrow)
    pub cursor_shape: String,
    /// 표시 크기 (px, 64~256)
    pub cursor_size: u32,
    /// 채우기 색상 (#rrggbb)
    pub fill_color: String,
    /// 채우기 불투명도 (0~1)
    pub fill_opacity: f64,
    /// 외곽선 색상 (#rrggbb)
    pub stroke_color: String,
    /// 외곽선 두께 (0~12)
    pub stroke_width: f64,
    /// 이모지 표시 방식 (single 하나 고정 | cycle 캐릭터 순환 [Pro])
    pub emoji_style: String,
    /// 이모지 모드에서 표시할 이모지
    pub emoji: String,
    /// 이미지 모드에서 사용할 파일명 ($APPDATA/cursors 기준)
    pub image_file: String,
    /// 캐릭터 순환 순서 (sequence 차례대로 | random 무작위)
    pub character_order: String,
    /// 캐릭터 교체 시점 (shake 흔들 때마다 | timer 흔드는 동안 일정 간격마다)
    pub character_cycle: String,
    /// 흔드는 동안 교체 간격 (ms, 200~3000, timer일 때 사용)
    pub character_interval_ms: u64,
    /// 커서 기준점 (center | top-left, 이모지/이미지 모드에서 사용)
    pub hotspot: String,
    /// 흔들기 민감도 (1 둔감 ~ 10 민감)
    pub sensitivity: u32,
    /// 흔들기가 멈춘 뒤 강조 유지 시간 (ms, 300~3000)
    pub hold_ms: u64,
    /// 흔들기 강조 중 실제 커서 처리 (hide 숨김 | show 그대로 표시)
    pub real_cursor: String,
    /// 스포트라이트 토글 단축키 (예: Ctrl+Alt+F)
    pub spotlight_shortcut: String,
    /// 스포트라이트 원 반지름 (논리 px, 80~400)
    pub spotlight_radius: u32,
    /// 스포트라이트 바깥 어둡기 (0.3~0.9)
    pub spotlight_dim: f64,
    /// 클릭 물결 효과 (on | off)
    pub click_ripple: String,
    /// 왼쪽 클릭 물결 색상 (#rrggbb)
    pub ripple_color: String,
    /// 활성 클릭 물결 버튼 목록 ("left" | "right" | "middle", right/middle은 Pro 전용)
    pub ripple_buttons: Vec<String>,
    /// 오른쪽 클릭 물결 색상 (#rrggbb, Pro 전용)
    pub ripple_right_color: String,
    /// 가운데(휠) 클릭 물결 색상 (#rrggbb, Pro 전용)
    pub ripple_middle_color: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            cursor_mode: "shape".into(),
            cursor_shape: "ring".into(),
            cursor_size: 160,
            fill_color: "#ffc800".into(),
            fill_opacity: 0.35,
            stroke_color: "#ff9800".into(),
            stroke_width: 6.0,
            emoji_style: "single".into(),
            emoji: "🐶".into(),
            image_file: String::new(),
            character_order: "sequence".into(),
            character_cycle: "shake".into(),
            character_interval_ms: 800,
            hotspot: "center".into(),
            sensitivity: 5,
            hold_ms: 1000,
            real_cursor: "hide".into(),
            spotlight_shortcut: "Ctrl+Alt+F".into(),
            spotlight_radius: 160,
            spotlight_dim: 0.6,
            click_ripple: "off".into(),
            ripple_color: "#ff9800".into(),
            ripple_buttons: vec!["left".into()],
            ripple_right_color: "#2196f3".into(),
            ripple_middle_color: "#4caf50".into(),
        }
    }
}

impl AppSettings {
    /// 허용 범위를 벗어난 값을 기본값 또는 경계값으로 보정한다.
    pub(crate) fn normalized(mut self) -> Self {
        let defaults = Self::default();
        // 이전 버전 모드 이전 (animal → 이모지 고정, character → 이모지 순환)
        match self.cursor_mode.as_str() {
            "animal" => {
                self.cursor_mode = "emoji".into();
                self.emoji_style = "single".into();
            }
            "character" => {
                self.cursor_mode = "emoji".into();
                self.emoji_style = "cycle".into();
            }
            _ => {}
        }
        if !CURSOR_MODES.contains(&self.cursor_mode.as_str()) {
            self.cursor_mode = defaults.cursor_mode;
        }
        if !CURSOR_SHAPES.contains(&self.cursor_shape.as_str()) {
            self.cursor_shape = defaults.cursor_shape;
        }
        if !is_hex_color(&self.fill_color) {
            self.fill_color = defaults.fill_color;
        }
        if !is_hex_color(&self.stroke_color) {
            self.stroke_color = defaults.stroke_color;
        }
        // v0.2 개정(V13): "cycle" 값을 저장소에서 파괴하지 않고 보존한다. (비Pro 제한은 V19에서 처리)
        if !EMOJI_STYLES.contains(&self.emoji_style.as_str()) {
            self.emoji_style = defaults.emoji_style;
        }
        // 이모지는 결합 문자를 고려해 1~16자만 허용
        let emoji = self.emoji.trim().to_string();
        let emoji_len = emoji.chars().count();
        self.emoji = if (1..=16).contains(&emoji_len) {
            emoji
        } else {
            defaults.emoji
        };
        if !self.image_file.is_empty() && !images::is_safe_file_name(&self.image_file) {
            self.image_file.clear();
        }
        if !CHARACTER_ORDERS.contains(&self.character_order.as_str()) {
            self.character_order = defaults.character_order;
        }
        if !CHARACTER_CYCLES.contains(&self.character_cycle.as_str()) {
            self.character_cycle = defaults.character_cycle;
        }
        if !HOTSPOTS.contains(&self.hotspot.as_str()) {
            self.hotspot = defaults.hotspot;
        }
        if !REAL_CURSORS.contains(&self.real_cursor.as_str()) {
            self.real_cursor = defaults.real_cursor;
        }
        if !TOGGLES.contains(&self.click_ripple.as_str()) {
            self.click_ripple = defaults.click_ripple;
        }
        if !is_hex_color(&self.ripple_color) {
            self.ripple_color = defaults.ripple_color;
        }
        if !is_hex_color(&self.ripple_right_color) {
            self.ripple_right_color = defaults.ripple_right_color;
        }
        if !is_hex_color(&self.ripple_middle_color) {
            self.ripple_middle_color = defaults.ripple_middle_color;
        }
        self.ripple_buttons = normalize_ripple_buttons(&self.ripple_buttons);
        let shortcut = self.spotlight_shortcut.trim().to_string();
        self.spotlight_shortcut = if shortcut.is_empty() || is_reserved_spotlight_shortcut(&shortcut)
        {
            defaults.spotlight_shortcut
        } else {
            shortcut
        };
        self.spotlight_radius = self.spotlight_radius.clamp(80, 400);
        self.spotlight_dim = self.spotlight_dim.clamp(0.3, 0.9);
        self.cursor_size = self.cursor_size.clamp(64, 256);
        self.fill_opacity = self.fill_opacity.clamp(0.0, 1.0);
        self.stroke_width = self.stroke_width.clamp(0.0, 12.0);
        self.sensitivity = self.sensitivity.clamp(1, 10);
        self.hold_ms = self.hold_ms.clamp(300, 3000);
        self.character_interval_ms = self.character_interval_ms.clamp(200, 3000);
        self
    }

    /// 엔타이틀먼트에 따라 런타임 동작용 설정으로 투영한다. (V19: 비Pro 시 저장값은 건드리지 않고 Free 동작만 반환)
    pub(crate) fn projected(mut self, is_pro: bool) -> Self {
        if is_pro {
            return self;
        }
        let defaults = Self::default();
        if self.cursor_mode == "image" {
            self.cursor_mode = "shape".into();
            self.cursor_shape = defaults.cursor_shape;
            self.fill_color = defaults.fill_color;
            self.fill_opacity = defaults.fill_opacity;
            self.stroke_color = defaults.stroke_color;
            self.stroke_width = defaults.stroke_width;
            self.hotspot = "center".into();
        }
        if self.emoji_style == "cycle" {
            self.emoji_style = "single".into();
        }
        self.ripple_buttons = vec!["left".into()];
        self
    }
}

/// 데스크톱 펫 설정값 (커서 설정과 별도 키로 저장, 트레이 ↔ Rust ↔ 펫 창 공유)
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PetSettings {
    /// 펫 표시 여부
    pub pet_enabled: bool,
    /// 캐릭터 종류 (cat | dog | rabbit | bear | fox | panda | image)
    pub pet_kind: String,
    /// 털 색상 (#rrggbb, 음영은 이 색에서 자동 계산)
    pub pet_color: String,
    /// 표시 크기 (논리 px, 48~160)
    pub pet_size: u32,
    /// 걷기 속도 단계 (1 느림 ~ 10 빠름)
    pub pet_speed: u32,
    /// 흔들기 감지 시 커서 쪽으로 달려올지 여부
    pub pet_follow_shake: bool,
    /// 내 이미지 펫 파일명 ($APPDATA/cursors 기준, pet_kind = image일 때 사용)
    pub pet_image_file: String,
    /// 전체 화면 앱(게임·영상·발표) 실행 중 숨김 여부
    pub pet_hide_fullscreen: bool,
    /// 펫 액세서리 (none | glasses | beret | muffler | headset)
    pub pet_accessory: String,
    /// 포모도로 집중 시간 (분, 5~90)
    pub pomodoro_work_min: u32,
    /// 포모도로 휴식 시간 (분, 1~30)
    pub pomodoro_break_min: u32,
    /// 웰니스 리마인더 주기 (분, 0=꺼짐 | 30 | 45 | 60, Pro 전용)
    pub wellness_interval_min: u32,
}

impl Default for PetSettings {
    fn default() -> Self {
        Self {
            pet_enabled: false,
            pet_kind: "cat".into(),
            pet_color: "#f4a259".into(),
            pet_size: 96,
            pet_speed: 5,
            pet_follow_shake: true,
            pet_image_file: String::new(),
            pet_hide_fullscreen: true,
            pet_accessory: "none".into(),
            pomodoro_work_min: 25,
            pomodoro_break_min: 5,
            wellness_interval_min: 0,
        }
    }
}

impl PetSettings {
    /// 허용 범위를 벗어난 값을 기본값 또는 경계값으로 보정한다.
    fn normalized(mut self) -> Self {
        let defaults = Self::default();
        if !PET_KINDS.contains(&self.pet_kind.as_str()) {
            self.pet_kind = defaults.pet_kind;
        }
        if !self.pet_image_file.is_empty() && !images::is_safe_file_name(&self.pet_image_file) {
            self.pet_image_file.clear();
        }
        if !is_hex_color(&self.pet_color) {
            self.pet_color = defaults.pet_color;
        }
        if !PET_ACCESSORIES.contains(&self.pet_accessory.as_str()) {
            self.pet_accessory = defaults.pet_accessory;
        }
        self.pet_size = self.pet_size.clamp(48, 160);
        self.pet_speed = self.pet_speed.clamp(1, 10);
        self.pomodoro_work_min = self.pomodoro_work_min.clamp(5, 90);
        self.pomodoro_break_min = self.pomodoro_break_min.clamp(1, 30);
        if !WELLNESS_INTERVALS.contains(&self.wellness_interval_min) {
            self.wellness_interval_min = 0;
        }
        self
    }

    /// 엔타이틀먼트에 따라 런타임 동작용 펫 설정으로 투영한다. (V19)
    pub(crate) fn projected(mut self, is_pro: bool) -> Self {
        if is_pro {
            return self;
        }
        let defaults = Self::default();
        self.pet_kind = defaults.pet_kind;
        self.pet_color = defaults.pet_color;
        self.wellness_interval_min = 0;
        self
    }
}

/// 사용자 정의 AI 퀵 스킬 칩 항목 (최대 4개, Pro 전용)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomSkill {
    pub id: String,
    pub label: String,
    pub prompt: String,
}

impl Default for CustomSkill {
    fn default() -> Self {
        Self {
            id: String::new(),
            label: String::new(),
            prompt: String::new(),
        }
    }
}

/// 지원 AI 프로바이더 5종 (v0.5: `openai_compat` 추가)
pub const AI_PROVIDERS: [&str; 5] = ["gemini", "openai", "claude", "ollama", "openai_compat"];
/// 전역 클립보드 AX 단축키 동작 4종 (`attach` 외 3종은 Pro 즉시 실행 모드)
pub const QUICK_CLIPBOARD_ACTIONS: [&str; 4] = ["attach", "summarize", "translate", "explain_error"];
/// 로컬 지식 폴더 최대 등록 개수 (Pro 전용)
pub const MAX_KNOWLEDGE_FOLDERS: usize = 3;
/// Ollama 기본 엔드포인트
pub const DEFAULT_OLLAMA_BASE_URL: &str = "http://localhost:11434";

/// 내부 저장/런타임 전용 프로바이더 설정 (디스크: api_key는 "dpapi:...", 메모리: 복호화 평문)
/// 절대 UI 커맨드 반환값이나 이벤트 페이로드로 직접 직렬화하지 않는다.
/// Debug는 평문 키 노출 방지를 위해 수동 구현(마스킹)한다. (V26)
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredProviderConfig {
    pub api_key: String,
    pub model: String,
    pub base_url: String,
}

/// UI 노출용 프로바이더 설정 (평문 api_key 필드 자체를 갖지 않음 — V26/V31)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct ProviderConfigView {
    pub has_api_key: bool,
    /// 예: "sk-••••1234" (8자 이상: 앞 3자 + "••••" + 뒤 4자, 1~7자: "••••••••", 미등록: "")
    pub api_key_masked: String,
    pub model: String,
    pub base_url: String,
}

/// save_ai_settings / test_ai_connection / list_ai_models 입력용 프로바이더 업데이트 구조체
/// Debug는 평문 키 노출 방지를 위해 수동 구현(마스킹)한다. (V26)
#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ProviderConfigUpdateInput {
    /// Some(비공백 문자열)이면 새 키로 교체, None 또는 공백이면 기존 DPAPI 키 유지
    pub api_key_update: Option<String>,
    /// true이면 기존 저장 키 삭제
    pub clear_api_key: bool,
    pub model: String,
    pub base_url: String,
}

/// AI 연결 설정값 (별도 키 "ai"로 저장, #[serde(default)]로 기존 JSON 완벽 호환)
/// Debug는 평문 키(슬롯·레거시 필드) 노출 방지를 위해 수동 구현한다. (V26)
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    /// 활성 프로바이더 (gemini | openai | claude | ollama | openai_compat)
    pub provider: String,
    /// 프로바이더별 키·모델·엔드포인트 (5개 슬롯 항상 존재)
    pub provider_configs: BTreeMap<String, StoredProviderConfig>,
    /// 펫 AI 말풍선 전역 단축키 (빈 문자열이면 비활성화)
    pub bubble_shortcut: String,
    /// 고스트 모드(반투명 클릭 통과) 전역 단축키 (빈 문자열이면 비활성화)
    pub ghost_shortcut: String,
    /// 고스트 모드 불투명도 (15 ~ 80%)
    pub ghost_opacity: u8,
    /// 전역 클립보드 AX 단축키 (기본 Ctrl+Alt+Q, 빈 문자열이면 비활성화)
    pub quick_clipboard_shortcut: String,
    /// 클립보드 단축키 동작 ("attach" | Pro: "summarize" | "translate" | "explain_error")
    pub quick_clipboard_action: String,
    /// 정리된 노트 자동 저장 파일 경로 (빈 문자열이면 기본 경로 사용)
    pub note_file_path: String,
    /// 팀 공유용 외부 웹훅 URL (https:// 전용, 빈 문자열이면 비활성화 — V33)
    pub webhook_url: String,
    /// 매일 자동 AX 브리핑 알림 시각 ("HH:MM", 빈 문자열이면 비활성화)
    pub daily_briefing_time: String,
    /// 로컬 지식 폴더 절대 경로 목록 (최대 3개, Pro 전용)
    pub knowledge_folders: Vec<String>,
    /// 대화 세션 디스크 저장 여부 (기본 true)
    pub save_chat_history: bool,
    /// AI 전문 역할 ("general" | "dev" | "writer" | "tutor" | "coach")
    pub ai_role: String,
    /// 사용자 정의 퀵 스킬 칩 목록 (최대 4개, Pro 전용)
    pub custom_skills: Vec<CustomSkill>,

    // --- v0.4 레거시 마이그레이션 전용 (역직렬화 시에만 읽고, 저장 시 직렬화 제외) ---
    #[serde(skip_serializing)]
    pub api_key: String,
    #[serde(skip_serializing)]
    pub model: String,
    #[serde(skip_serializing)]
    pub base_url: String,
}

impl std::fmt::Debug for StoredProviderConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredProviderConfig")
            .field("api_key", &mask_api_key(&self.api_key))
            .field("model", &self.model)
            .field("base_url", &self.base_url)
            .finish()
    }
}

impl std::fmt::Debug for ProviderConfigUpdateInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProviderConfigUpdateInput")
            .field(
                "api_key_update",
                &self.api_key_update.as_deref().map(mask_api_key),
            )
            .field("clear_api_key", &self.clear_api_key)
            .field("model", &self.model)
            .field("base_url", &self.base_url)
            .finish()
    }
}

impl std::fmt::Debug for AiSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 평문 키가 로그·에러 문자열로 새지 않도록 마스킹 뷰 기준으로만 출력한다 (V26)
        f.debug_struct("AiSettings")
            .field("provider", &self.provider)
            .field("provider_configs", &self.provider_configs)
            .field("bubble_shortcut", &self.bubble_shortcut)
            .field("ghost_shortcut", &self.ghost_shortcut)
            .field("quick_clipboard_shortcut", &self.quick_clipboard_shortcut)
            .field("quick_clipboard_action", &self.quick_clipboard_action)
            .field("knowledge_folders", &self.knowledge_folders)
            .field("save_chat_history", &self.save_chat_history)
            .field("ai_role", &self.ai_role)
            .field("legacy_api_key", &mask_api_key(&self.api_key))
            .finish_non_exhaustive()
    }
}

/// UI 반환 및 `ai-settings-changed` 이벤트 전용 뷰 (평문 키 완전 차단)
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AiSettingsView {
    pub provider: String,
    pub provider_configs: BTreeMap<String, ProviderConfigView>,
    pub bubble_shortcut: String,
    pub ghost_shortcut: String,
    pub ghost_opacity: u8,
    pub quick_clipboard_shortcut: String,
    pub quick_clipboard_action: String,
    pub note_file_path: String,
    pub webhook_url: String,
    pub daily_briefing_time: String,
    pub knowledge_folders: Vec<String>,
    /// knowledge_folders 중 현재 OS에서 존재하지 않는 경로 목록 (`⚠ 경로 없음` 배지 표시용)
    pub missing_knowledge_folders: Vec<String>,
    pub save_chat_history: bool,
    pub ai_role: String,
    pub custom_skills: Vec<CustomSkill>,
}

/// save_ai_settings / test_ai_connection / list_ai_models 입력 DTO
/// 필드 누락 시 기존 동작을 깨지 않도록 Default는 AiSettings 기본값과 동일하게 맞춘다.
#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct AiSettingsUpdateInput {
    pub provider: String,
    pub provider_configs: BTreeMap<String, ProviderConfigUpdateInput>,
    pub bubble_shortcut: String,
    pub ghost_shortcut: String,
    pub ghost_opacity: u8,
    pub quick_clipboard_shortcut: String,
    pub quick_clipboard_action: String,
    pub note_file_path: String,
    pub webhook_url: String,
    pub daily_briefing_time: String,
    pub knowledge_folders: Vec<String>,
    pub save_chat_history: bool,
    pub ai_role: String,
    pub custom_skills: Vec<CustomSkill>,
}

impl Default for AiSettingsUpdateInput {
    fn default() -> Self {
        let d = AiSettings::default();
        Self {
            provider: d.provider,
            provider_configs: BTreeMap::new(),
            bubble_shortcut: d.bubble_shortcut,
            ghost_shortcut: d.ghost_shortcut,
            ghost_opacity: d.ghost_opacity,
            quick_clipboard_shortcut: d.quick_clipboard_shortcut,
            quick_clipboard_action: d.quick_clipboard_action,
            note_file_path: d.note_file_path,
            webhook_url: d.webhook_url,
            daily_briefing_time: d.daily_briefing_time,
            knowledge_folders: d.knowledge_folders,
            save_chat_history: d.save_chat_history,
            ai_role: d.ai_role,
            custom_skills: d.custom_skills,
        }
    }
}

/// 5개 프로바이더 슬롯 기본값을 생성한다. (ollama만 기본 URL 보유)
fn default_provider_configs() -> BTreeMap<String, StoredProviderConfig> {
    AI_PROVIDERS
        .iter()
        .map(|p| {
            let cfg = StoredProviderConfig {
                base_url: if *p == "ollama" {
                    DEFAULT_OLLAMA_BASE_URL.to_string()
                } else {
                    String::new()
                },
                ..Default::default()
            };
            (p.to_string(), cfg)
        })
        .collect()
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            provider: "gemini".into(),
            provider_configs: default_provider_configs(),
            bubble_shortcut: "Ctrl+Alt+A".into(),
            ghost_shortcut: "Ctrl+Shift+G".into(),
            ghost_opacity: 36,
            quick_clipboard_shortcut: "Ctrl+Alt+Q".into(),
            quick_clipboard_action: "attach".into(),
            note_file_path: String::new(),
            webhook_url: String::new(),
            daily_briefing_time: String::new(),
            knowledge_folders: Vec::new(),
            save_chat_history: true,
            ai_role: "general".into(),
            custom_skills: Vec::new(),
            api_key: String::new(),
            model: String::new(),
            base_url: String::new(),
        }
    }
}

/// API 키를 UI 표시용으로 마스킹한다. (`chars()` 기준 UTF-8 안전 — V31)
pub fn mask_api_key(plain: &str) -> String {
    let trimmed = plain.trim();
    let chars: Vec<char> = trimmed.chars().collect();
    match chars.len() {
        0 => String::new(),
        1..=7 => "••••••••".into(),
        n => {
            let head: String = chars[..3].iter().collect();
            let tail: String = chars[n - 4..].iter().collect();
            format!("{head}••••{tail}")
        }
    }
}

/// 지식 폴더 목록을 공백 제거·중복 제거(대소문자 무시)한다.
pub(crate) fn dedupe_knowledge_folders(folders: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in folders {
        let mut f = raw.trim().to_string();
        while f.len() > 3 && (f.ends_with('\\') || f.ends_with('/')) {
            f.pop();
        }
        if f.is_empty() {
            continue;
        }
        if !out.iter().any(|o| o.eq_ignore_ascii_case(&f)) {
            out.push(f);
        }
    }
    out
}

impl AiSettings {
    /// 허용 범위를 벗어난 값을 기본값으로 보정한다.
    pub(crate) fn normalized(mut self) -> Self {
        let defaults = Self::default();
        let provider = self.provider.trim().to_ascii_lowercase();
        self.provider = if AI_PROVIDERS.contains(&provider.as_str()) {
            provider
        } else {
            defaults.provider.clone()
        };
        // 5개 슬롯만 유지하고 누락 슬롯은 기본값으로 채운다
        let mut configs = default_provider_configs();
        for (name, slot) in configs.iter_mut() {
            if let Some(existing) = self.provider_configs.remove(name) {
                *slot = existing;
            }
            slot.api_key = slot.api_key.trim().to_string();
            slot.model = slot.model.trim().to_string();
            slot.base_url = slot.base_url.trim().trim_end_matches('/').to_string();
            if name == "ollama" && slot.base_url.is_empty() {
                slot.base_url = DEFAULT_OLLAMA_BASE_URL.to_string();
            }
        }
        self.provider_configs = configs;
        self.api_key = self.api_key.trim().to_string();
        self.model = self.model.trim().to_string();
        self.base_url = self.base_url.trim().trim_end_matches('/').to_string();

        let bubble_shortcut = self.bubble_shortcut.trim().to_string();
        self.bubble_shortcut = if is_reserved_global_shortcut(&bubble_shortcut) {
            defaults.bubble_shortcut
        } else {
            bubble_shortcut
        };
        let ghost_shortcut = self.ghost_shortcut.trim().to_string();
        self.ghost_shortcut = if is_reserved_global_shortcut(&ghost_shortcut) {
            defaults.ghost_shortcut
        } else {
            ghost_shortcut
        };
        let quick_shortcut = self.quick_clipboard_shortcut.trim().to_string();
        self.quick_clipboard_shortcut = if is_reserved_global_shortcut(&quick_shortcut) {
            defaults.quick_clipboard_shortcut
        } else {
            quick_shortcut
        };
        let action = self.quick_clipboard_action.trim().to_ascii_lowercase();
        self.quick_clipboard_action = if QUICK_CLIPBOARD_ACTIONS.contains(&action.as_str()) {
            action
        } else {
            defaults.quick_clipboard_action
        };
        self.ghost_opacity = self.ghost_opacity.clamp(15, 80);
        self.note_file_path = self.note_file_path.trim().to_string();
        self.webhook_url = self.webhook_url.trim().to_string();
        let btime = self.daily_briefing_time.trim();
        self.daily_briefing_time = if is_valid_hhmm(btime) {
            btime.to_string()
        } else {
            String::new()
        };
        let mut folders = dedupe_knowledge_folders(&self.knowledge_folders);
        folders.truncate(MAX_KNOWLEDGE_FOLDERS);
        self.knowledge_folders = folders;
        let role = self.ai_role.trim().to_ascii_lowercase();
        self.ai_role = if AI_ROLES.contains(&role.as_str()) {
            role
        } else {
            defaults.ai_role
        };
        for (idx, skill) in self.custom_skills.iter_mut().enumerate() {
            skill.id = skill.id.trim().to_string();
            if skill.id.is_empty() {
                skill.id = format!("skill_{}", idx + 1);
            }
            skill.label = skill.label.trim().to_string();
            skill.prompt = skill.prompt.trim().to_string();
        }
        self
    }

    /// 지정 프로바이더 슬롯을 반환한다. (없으면 기본 슬롯)
    pub fn config_for(&self, provider: &str) -> StoredProviderConfig {
        self.provider_configs
            .get(provider)
            .cloned()
            .unwrap_or_else(|| default_provider_configs().remove(provider).unwrap_or_default())
    }

    /// 현재 활성 프로바이더 슬롯을 반환한다.
    pub fn active_config(&self) -> StoredProviderConfig {
        self.config_for(&self.provider)
    }

    /// 평문 키를 제거한 UI 뷰로 변환한다. (V26/V31)
    pub fn to_view(&self) -> AiSettingsView {
        let provider_configs = AI_PROVIDERS
            .iter()
            .map(|p| {
                let cfg = self.config_for(p);
                (
                    p.to_string(),
                    ProviderConfigView {
                        has_api_key: !cfg.api_key.trim().is_empty(),
                        api_key_masked: mask_api_key(&cfg.api_key),
                        model: cfg.model,
                        base_url: cfg.base_url,
                    },
                )
            })
            .collect();
        let missing_knowledge_folders = self
            .knowledge_folders
            .iter()
            .filter(|f| !std::path::Path::new(f.as_str()).is_dir())
            .cloned()
            .collect();
        AiSettingsView {
            provider: self.provider.clone(),
            provider_configs,
            bubble_shortcut: self.bubble_shortcut.clone(),
            ghost_shortcut: self.ghost_shortcut.clone(),
            ghost_opacity: self.ghost_opacity,
            quick_clipboard_shortcut: self.quick_clipboard_shortcut.clone(),
            quick_clipboard_action: self.quick_clipboard_action.clone(),
            note_file_path: self.note_file_path.clone(),
            webhook_url: self.webhook_url.clone(),
            daily_briefing_time: self.daily_briefing_time.clone(),
            knowledge_folders: self.knowledge_folders.clone(),
            missing_knowledge_folders,
            save_chat_history: self.save_chat_history,
            ai_role: self.ai_role.clone(),
            custom_skills: self.custom_skills.clone(),
        }
    }

    /// v0.4 단일 `api_key`/`model`/`base_url`을 `provider_configs`로 이관한다.
    /// 레거시 값이 하나라도 존재했으면 true(디스크 재저장으로 평문 최상위 키 제거 필요)를 반환한다.
    pub(crate) fn migrate_legacy_fields(&mut self) -> bool {
        let legacy_key = self.api_key.trim().to_string();
        let legacy_model = self.model.trim().to_string();
        let legacy_url = self.base_url.trim().trim_end_matches('/').to_string();
        if legacy_key.is_empty() && legacy_model.is_empty() && legacy_url.is_empty() {
            return false;
        }
        let provider = {
            let p = self.provider.trim().to_ascii_lowercase();
            if AI_PROVIDERS.contains(&p.as_str()) {
                p
            } else {
                "gemini".to_string()
            }
        };
        for p in AI_PROVIDERS {
            self.provider_configs
                .entry(p.to_string())
                .or_insert_with(|| default_provider_configs().remove(p).unwrap_or_default());
        }
        if let Some(slot) = self.provider_configs.get_mut(&provider) {
            if !legacy_key.is_empty() && slot.api_key.trim().is_empty() {
                slot.api_key = legacy_key;
            }
            if !legacy_model.is_empty() && slot.model.trim().is_empty() {
                slot.model = legacy_model;
            }
        }
        // v0.4의 base_url은 Ollama 전용이었으므로 기본값이 아닌 사용자 지정 URL만 ollama 슬롯으로 이관
        if !legacy_url.is_empty() && legacy_url != DEFAULT_OLLAMA_BASE_URL {
            if let Some(slot) = self.provider_configs.get_mut("ollama") {
                let current = slot.base_url.trim().trim_end_matches('/');
                if current.is_empty() || current == DEFAULT_OLLAMA_BASE_URL {
                    slot.base_url = legacy_url;
                }
            }
        }
        self.api_key.clear();
        self.model.clear();
        self.base_url.clear();
        true
    }

    /// 저장용 복제본을 만든다. (모든 슬롯 api_key를 DPAPI 암호화)
    pub(crate) fn to_stored(&self) -> Result<AiSettings, String> {
        let mut stored = self.clone();
        stored.api_key.clear();
        stored.model.clear();
        stored.base_url.clear();
        for slot in stored.provider_configs.values_mut() {
            if !slot.api_key.is_empty() {
                slot.api_key = dpapi::protect(&slot.api_key)?;
            }
        }
        Ok(stored)
    }
}

/// 기존 메모리 설정(`previous`)을 기준으로 UI 입력을 병합한다. (미입력 키는 기존 DPAPI 키 보존)
pub fn merge_ai_update(previous: &AiSettings, input: AiSettingsUpdateInput) -> AiSettings {
    let mut configs = BTreeMap::new();
    for p in AI_PROVIDERS {
        let prev_slot = previous.config_for(p);
        let merged = match input.provider_configs.get(p) {
            Some(upd) => {
                let api_key = if upd.clear_api_key {
                    String::new()
                } else if let Some(new_key) = upd
                    .api_key_update
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    new_key.to_string()
                } else {
                    prev_slot.api_key.clone()
                };
                StoredProviderConfig {
                    api_key,
                    model: upd.model.clone(),
                    base_url: upd.base_url.clone(),
                }
            }
            None => prev_slot,
        };
        configs.insert(p.to_string(), merged);
    }
    AiSettings {
        provider: input.provider,
        provider_configs: configs,
        bubble_shortcut: input.bubble_shortcut,
        ghost_shortcut: input.ghost_shortcut,
        ghost_opacity: input.ghost_opacity,
        quick_clipboard_shortcut: input.quick_clipboard_shortcut,
        quick_clipboard_action: input.quick_clipboard_action,
        note_file_path: input.note_file_path,
        webhook_url: input.webhook_url,
        daily_briefing_time: input.daily_briefing_time,
        knowledge_folders: input.knowledge_folders,
        save_chat_history: input.save_chat_history,
        ai_role: input.ai_role,
        custom_skills: input.custom_skills,
        api_key: String::new(),
        model: String::new(),
        base_url: String::new(),
    }
}

/// `openai_compat` base_url 검증 (V31, ⚑D3): https:// 또는 localhost/127.0.0.1 한정 http://만 허용
pub fn validate_compat_base_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("E21:INVALID_ENDPOINT_URL".into());
    }
    let (is_https, host, _port, _path) =
        crate::ai::parse_http_url(trimmed).map_err(|_| "E21:INVALID_ENDPOINT_URL".to_string())?;
    let host = host.trim().to_ascii_lowercase();
    if host.is_empty() || host.contains('@') || host.contains(char::is_whitespace) {
        return Err("E21:INVALID_ENDPOINT_URL".into());
    }
    if is_https || host == "localhost" || host == "127.0.0.1" {
        Ok(())
    } else {
        Err("E21:INVALID_ENDPOINT_URL".into())
    }
}

/// 웹훅 URL 검증 (V33): 빈 문자열 허용, 그 외 https:// + 공개 호스트만 허용
pub fn validate_webhook_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Ok(());
    }
    const ERR: &str = "E22:INVALID_WEBHOOK_URL";
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(ERR.into());
    }
    let lower = trimmed.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix("https://") else {
        return Err(ERR.into());
    };
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.is_empty() || authority.contains('@') {
        return Err(ERR.into());
    }
    // 포트 제거 (IPv6 대괄호 표기 고려)
    let host = if authority.starts_with('[') {
        match authority.find(']') {
            Some(i) => &authority[..=i],
            None => return Err(ERR.into()),
        }
    } else {
        authority.split(':').next().unwrap_or("")
    };
    let host = host.trim_end_matches('.');
    if host.is_empty() {
        return Err(ERR.into());
    }
    let blocked_exact = [
        "localhost",
        "127.0.0.1",
        "0.0.0.0",
        "[::1]",
        "[::]",
        "169.254.169.254",
        "metadata.google.internal",
    ];
    if blocked_exact.contains(&host)
        || host.starts_with("127.")
        || host.starts_with("169.254.")
        || host.ends_with(".localhost")
    {
        return Err(ERR.into());
    }
    // IPv6 리터럴(IPv4 매핑 ::ffff:, 링크 로컬 fe80:, 로컬 fc/fd) 및 10진/16진 정수 IP 우회 표기 차단 (V33)
    if host.starts_with('[') {
        let inner = host.trim_start_matches('[').trim_end_matches(']');
        if inner.starts_with("::ffff:")
            || inner.starts_with("fe80:")
            || inner.starts_with("fc")
            || inner.starts_with("fd")
            || inner == "0:0:0:0:0:0:0:1"
        {
            return Err(ERR.into());
        }
    } else if host.starts_with("0x")
        || host.chars().all(|c| c.is_ascii_digit())
        || host.split('.').any(|seg| seg.len() > 1 && seg.starts_with('0') && seg.chars().all(|c| c.is_ascii_digit()))
    {
        return Err(ERR.into());
    }
    Ok(())
}

/// 단축키 문자열을 대소문자·공백·수식키 순서와 무관하게 비교 가능한 형태로 정규화한다.
pub(crate) fn normalize_shortcut_key(shortcut: &str) -> String {
    let mut modifiers: Vec<String> = Vec::new();
    let mut keys: Vec<String> = Vec::new();
    for raw in shortcut.split('+') {
        let tok = raw.trim().to_ascii_lowercase();
        if tok.is_empty() {
            continue;
        }
        let tok = match tok.as_str() {
            "control" | "ctl" => "ctrl".to_string(),
            "option" => "alt".to_string(),
            "esc" => "escape".to_string(),
            "cmd" | "command" | "super" | "meta" | "windows" => "win".to_string(),
            _ => tok,
        };
        if matches!(tok.as_str(), "ctrl" | "alt" | "shift" | "win") {
            if !modifiers.contains(&tok) {
                modifiers.push(tok);
            }
        } else {
            keys.push(tok);
        }
    }
    modifiers.sort();
    modifiers.extend(keys);
    modifiers.join("+")
}

/// 전역 단축키로 지정할 수 없는 예약 키인지 확인한다. (V35: 단독 Esc, Win/Super/Meta 조합)
pub(crate) fn is_reserved_global_shortcut(shortcut: &str) -> bool {
    if is_reserved_spotlight_shortcut(shortcut) {
        return true;
    }
    shortcut.split('+').any(|tok| {
        matches!(
            tok.trim().to_ascii_lowercase().as_str(),
            "win" | "windows" | "super" | "meta" | "cmd" | "command"
        )
    })
}

/// 4종 전역 단축키(spotlight/bubble/ghost/quick_clipboard)의 예약 키·중복을 검사한다. (V35, E19 일원화)
pub(crate) fn check_shortcut_conflicts(shortcuts: &[&str]) -> Result<(), String> {
    let mut seen: Vec<String> = Vec::new();
    for s in shortcuts {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            continue;
        }
        if is_reserved_global_shortcut(trimmed) {
            return Err("E19:SHORTCUT_RESERVED".into());
        }
        let key = normalize_shortcut_key(trimmed);
        if seen.contains(&key) {
            return Err("E19:SHORTCUT_CONFLICT".into());
        }
        seen.push(key);
    }
    Ok(())
}

/// `HH:MM` (00:00~23:59) 형식인지 검증한다.
fn is_valid_hhmm(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return false;
    }
    let Ok(hh) = s[0..2].parse::<u8>() else {
        return false;
    };
    let Ok(mm) = s[3..5].parse::<u8>() else {
        return false;
    };
    hh < 24 && mm < 60
}

/// 오늘의 할 일 항목 (Quick Todo, 최대 30개)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TodoItem {
    pub id: String,
    pub text: String,
    pub done: bool,
    pub created_at: u64,
}

/// 로컬 전용 가치 카운터 (외부 서버 전송 없음)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UsageStats {
    pub ai_help_count: u64,
    pub pomodoro_sessions: u64,
    pub completed_todos: u64,
}

/// 전역 설정 상태 (Tauri managed state)
pub struct SettingsState {
    settings: Mutex<AppSettings>,
    pet: Mutex<PetSettings>,
    ai: Mutex<AiSettings>,
    language: Mutex<String>,
    todos: Mutex<Vec<TodoItem>>,
    usage_stats: Mutex<UsageStats>,
}

impl SettingsState {
    pub fn new(
        settings: AppSettings,
        pet: PetSettings,
        ai: AiSettings,
        language: String,
        todos: Vec<TodoItem>,
        usage_stats: UsageStats,
    ) -> Self {
        Self {
            settings: Mutex::new(settings),
            pet: Mutex::new(pet),
            ai: Mutex::new(ai),
            language: Mutex::new(normalize_language(&language)),
            todos: Mutex::new(todos),
            usage_stats: Mutex::new(usage_stats),
        }
    }

    /// 흔들기 판별 기준과 강조 유지 시간을 반환한다.
    pub fn shake_params(&self) -> (ShakeConfig, Duration) {
        let settings = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        (
            ShakeConfig::from_sensitivity(settings.sensitivity),
            Duration::from_millis(settings.hold_ms),
        )
    }

    /// 흔들기 강조 중 실제 커서를 숨길지 여부를 반환한다.
    pub fn hides_real_cursor(&self) -> bool {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .real_cursor
            == "hide"
    }

    /// 현재 저장된 커서 설정 원본을 반환한다. (설정 창 편집/복원용)
    pub fn current(&self) -> AppSettings {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 엔타이틀먼트를 반영한 런타임 커서 설정을 반환한다. (오버레이·물결 창용)
    pub fn effective_app_settings(&self, is_pro: bool) -> AppSettings {
        self.current().projected(is_pro)
    }

    /// 스포트라이트 단축키를 반환한다.
    pub fn spotlight_shortcut(&self) -> String {
        self.settings
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .spotlight_shortcut
            .clone()
    }

    /// 현재 저장된 펫 설정 원본을 반환한다.
    pub fn pet_settings(&self) -> PetSettings {
        self.pet
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 엔타이틀먼트를 반영한 런타임 펫 설정을 반환한다. (펫 창·펫 스레드용)
    pub fn effective_pet_settings(&self, is_pro: bool) -> PetSettings {
        self.pet_settings().projected(is_pro)
    }

    /// 현재 저장된 AI 설정을 반환한다.
    pub fn ai_settings(&self) -> AiSettings {
        self.ai
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 현재 언어 설정과 해석된 표시 언어를 반환한다.
    pub fn language_info(&self) -> LanguageInfo {
        let setting = self
            .language
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let resolved = resolve_language_with_os(&setting, is_os_korean());
        LanguageInfo { setting, resolved }
    }
}

/// 첫 실행 자동 열기 때만 설정 창에 안내 배너를 띄우기 위한 일회성 상태
pub struct FirstRunBannerState(AtomicBool);

impl FirstRunBannerState {
    pub fn new(show: bool) -> Self {
        Self(AtomicBool::new(show))
    }
}

/// 저장된 first_run_done 값이 bool true일 때만 첫 실행 완료로 판단한다. (V14)
pub(crate) fn is_first_run_value(value: Option<&Value>) -> bool {
    !matches!(value, Some(Value::Bool(true)))
}

/// 첫 실행 여부를 확인한다. 키가 없거나 bool true가 아니면 첫 실행으로 본다. (V14)
pub fn is_first_run(app: &AppHandle) -> bool {
    let value = app
        .store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(FIRST_RUN_KEY));
    is_first_run_value(value.as_ref())
}

/// 첫 실행 완료 여부를 최상위 키로 저장한다. (settings·pet과 분리해 커서 설정 저장과 섞이지 않게 유지)
pub fn mark_first_run_done(app: &AppHandle) -> Result<(), String> {
    write_store(app, FIRST_RUN_KEY, &true)
}

/// 첫 실행 안내 배너 표시 여부를 1회 조회하고 소비한다.
#[tauri::command]
pub fn take_first_run_banner(state: State<'_, FirstRunBannerState>) -> bool {
    state.0.swap(false, Ordering::SeqCst)
}

/// 저장된 커서 설정을 불러온다. 저장값이 없거나 읽기에 실패하면 기본값을 사용한다.
pub fn load(app: &AppHandle) -> AppSettings {
    read_store::<AppSettings>(app, STORE_KEY).normalized()
}

/// 저장된 펫 설정을 불러온다. 저장값이 없거나 읽기에 실패하면 기본값을 사용한다.
pub fn load_pet(app: &AppHandle) -> PetSettings {
    read_store::<PetSettings>(app, PET_STORE_KEY).normalized()
}

/// 저장된 AI 설정을 불러온다. (v0.4 단일 키 → v0.5 provider_configs 이관, 슬롯별 DPAPI 복호화 포함)
pub fn load_ai(app: &AppHandle) -> AiSettings {
    let mut ai = read_store::<AiSettings>(app, AI_STORE_KEY);
    let mut needs_persist = ai.migrate_legacy_fields();
    for slot in ai.provider_configs.values_mut() {
        if slot.api_key.trim().is_empty() {
            slot.api_key.clear();
            continue;
        }
        match dpapi::unprotect_or_legacy(&slot.api_key) {
            Ok((plain, migrated)) => {
                slot.api_key = plain;
                if migrated {
                    needs_persist = true;
                }
            }
            // DPAPI 복호화 실패 시 크래시 없이 미설정 상태로 폴백(V26)
            Err(_) => slot.api_key.clear(),
        }
    }
    let ai = ai.normalized();
    if needs_persist {
        // 레거시 평문 최상위 키는 skip_serializing으로 settings.json에서 영구 제거된다
        if let Ok(stored) = ai.to_stored() {
            let _ = write_store(app, AI_STORE_KEY, &stored);
        }
    }
    ai
}

/// 저장된 오늘의 할 일 목록을 불러온다.
pub fn load_todos(app: &AppHandle) -> Vec<TodoItem> {
    let mut todos = read_store::<Vec<TodoItem>>(app, TODOS_STORE_KEY);
    todos.truncate(MAX_TODOS);
    todos
}

/// 저장된 로컬 가치 카운터를 불러온다.
pub fn load_usage_stats(app: &AppHandle) -> UsageStats {
    read_store::<UsageStats>(app, USAGE_STATS_STORE_KEY)
}

/// 저장된 언어 설정을 불러온다. (V15)
pub fn load_language(app: &AppHandle) -> String {
    let raw = read_store::<String>(app, LANGUAGE_STORE_KEY);
    normalize_language(&raw)
}

/// 현재 설정 조회 (설정 창 편집용 원본)
#[tauri::command]
pub fn get_settings(state: State<'_, SettingsState>) -> AppSettings {
    state.current()
}

/// 현재 엔타이틀먼트가 반영된 런타임 커서 설정 조회 (오버레이·물결 창용)
#[tauri::command]
pub fn get_runtime_settings(
    state: State<'_, SettingsState>,
    entitlement: State<'_, EntitlementState>,
) -> AppSettings {
    state.effective_app_settings(entitlement.is_pro())
}

/// 비Pro 상태에서 새로 Pro 전용 커서 설정을 활성화·변경하려는지 검사한다. (V19)
/// 이미 저장소에 남아 있던 과거 Pro 값을 그대로 유지한 채 Free 필드만 바꾸는 저장은 허용해 데이터 파괴를 막는다.
pub(crate) fn check_app_pro_write(
    previous: &AppSettings,
    next: &AppSettings,
    is_pro: bool,
) -> Result<(), String> {
    if is_pro {
        return Ok(());
    }
    if next.cursor_mode == "image" && previous.cursor_mode != "image" {
        return Err("PRO_REQUIRED:cursor_image".into());
    }
    if next.emoji_style == "cycle" && previous.emoji_style != "cycle" {
        return Err("PRO_REQUIRED:character_cycle".into());
    }
    for btn in &next.ripple_buttons {
        if btn != "left" && !previous.ripple_buttons.contains(btn) {
            return Err("PRO_REQUIRED:multi_ripple".into());
        }
    }
    Ok(())
}

/// 비Pro 상태에서 새로 Pro 전용 펫 설정(5종 동물·이미지·털 색상)을 저장하려는지 검사한다. (V19)
pub(crate) fn check_pet_pro_write(
    previous: &PetSettings,
    next: &PetSettings,
    is_pro: bool,
) -> Result<(), String> {
    if is_pro {
        return Ok(());
    }
    if next.pet_kind != "cat" && next.pet_kind != previous.pet_kind {
        return Err("PRO_REQUIRED:pet_kind".into());
    }
    if !next.pet_color.eq_ignore_ascii_case("#f4a259")
        && !next.pet_color.eq_ignore_ascii_case(&previous.pet_color)
    {
        return Err("PRO_REQUIRED:pet_color".into());
    }
    if next.wellness_interval_min != 0
        && next.wellness_interval_min != previous.wellness_interval_min
    {
        return Err("E10:PRO_REQUIRED".into());
    }
    Ok(())
}

/// 커스텀 퀵 스킬 칩 입력값을 검증한다. (V27: 최대 4개, label 1~20자, prompt 1~500자)
pub(crate) fn validate_custom_skills(skills: &[CustomSkill]) -> Result<(), String> {
    if skills.len() > MAX_CUSTOM_SKILLS {
        return Err("E19:CUSTOM_SKILLS_MAX_4".into());
    }
    for skill in skills {
        let label_len = skill.label.trim().chars().count();
        let prompt_len = skill.prompt.trim().chars().count();
        if !(1..=MAX_SKILL_LABEL_LEN).contains(&label_len)
            || !(1..=MAX_SKILL_PROMPT_LEN).contains(&prompt_len)
        {
            return Err("E19:INVALID_CUSTOM_SKILL".into());
        }
    }
    Ok(())
}

/// 비Pro 상태에서 새로 Pro 전용 AI 설정을 저장하려는지 검사한다. (V30 비파괴)
/// 기존에 저장된 Pro 값(역할·스킬·지식 폴더·즉시 실행 동작)은 그대로 두거나 줄이는 것만 허용한다.
pub(crate) fn check_ai_pro_write(
    previous: &AiSettings,
    next: &AiSettings,
    is_pro: bool,
) -> Result<(), String> {
    if is_pro {
        return Ok(());
    }
    if next.ai_role != "general" && next.ai_role != previous.ai_role {
        return Err("E10:PRO_REQUIRED".into());
    }
    if !next.custom_skills.is_empty() && next.custom_skills != previous.custom_skills {
        return Err("E10:PRO_REQUIRED".into());
    }
    let adds_folder = next.knowledge_folders.iter().any(|f| {
        !previous
            .knowledge_folders
            .iter()
            .any(|p| p.eq_ignore_ascii_case(f))
    });
    if adds_folder {
        return Err("E10:PRO_REQUIRED".into());
    }
    if next.quick_clipboard_action != "attach"
        && next.quick_clipboard_action != previous.quick_clipboard_action
    {
        return Err("E10:PRO_REQUIRED".into());
    }
    Ok(())
}

/// 저장 전 AI 설정 입력을 검증한다. (E19/E21/E22/E23, 단축키 등록 이전 단계의 순수 검증)
pub(crate) fn validate_ai_settings(
    previous: &AiSettings,
    next: &AiSettings,
    spotlight_shortcut: &str,
) -> Result<(), String> {
    validate_custom_skills(&next.custom_skills)?;
    check_shortcut_conflicts(&[
        spotlight_shortcut,
        &next.bubble_shortcut,
        &next.ghost_shortcut,
        &next.quick_clipboard_shortcut,
    ])?;
    let compat = next.config_for("openai_compat");
    if next.provider == "openai_compat" || !compat.base_url.trim().is_empty() {
        validate_compat_base_url(&compat.base_url)?;
    }
    let ollama = next.config_for("ollama");
    if crate::ai::parse_http_url(&ollama.base_url).is_err() {
        return Err("E21:INVALID_ENDPOINT_URL".into());
    }
    validate_webhook_url(&next.webhook_url)?;
    // 새로 추가한 지식 폴더만 존재 여부를 검사 (기존 등록 폴더가 사라진 경우는 `경로 없음` 배지로 표시 — US20-4)
    for folder in &next.knowledge_folders {
        let is_new = !previous
            .knowledge_folders
            .iter()
            .any(|p| p.eq_ignore_ascii_case(folder));
        let path = std::path::Path::new(folder);
        if is_new && (!path.is_absolute() || !path.is_dir()) {
            return Err("E23:INVALID_KNOWLEDGE_FOLDER".into());
        }
    }
    Ok(())
}

/// 설정 저장 후 모든 창에 settings-changed 이벤트 전송
#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, SettingsState>,
    entitlement: State<'_, EntitlementState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    apply_settings(&app, &state, settings, entitlement.is_pro())
}

/// 커서 설정을 보정해 상태·저장소에 반영하고 변경 이벤트를 보낸다. (커맨드·프리셋 공통)
/// 단축키가 바뀌었거나 아직 등록되지 않은 상태면 다시 등록하고, 등록에 실패하면 이전 단축키를 유지한다.
pub fn apply_settings(
    app: &AppHandle,
    state: &SettingsState,
    settings: AppSettings,
    is_pro: bool,
) -> Result<AppSettings, String> {
    let previous_settings = state.current();
    let previous = previous_settings.spotlight_shortcut.clone();
    // 단독 Esc/Escape 입력 시 normalized()가 기본값(Ctrl+Alt+F)으로 덮어쓰지 않고 이전 단축키를 유지하도록 먼저 검사 (V9)
    let rejected_reserved = is_reserved_spotlight_shortcut(&settings.spotlight_shortcut);
    // v0.5: 스포트라이트 단축키를 바꾸는 경우 Win+ 금지 및 AI 3종 단축키와의 중복을 E19로 차단 (V35)
    if normalize_shortcut_key(&settings.spotlight_shortcut) != normalize_shortcut_key(&previous) {
        let ai = state.ai_settings();
        check_shortcut_conflicts(&[
            &settings.spotlight_shortcut,
            &ai.bubble_shortcut,
            &ai.ghost_shortcut,
            &ai.quick_clipboard_shortcut,
        ])?;
    }
    let mut settings = settings.normalized();
    check_app_pro_write(&previous_settings, &settings, is_pro)?;
    if rejected_reserved {
        settings.spotlight_shortcut = previous;
    } else if !spotlight::is_registered(&settings.spotlight_shortcut)
        && spotlight::register(app, &settings.spotlight_shortcut).is_err()
    {
        let _ = spotlight::register(app, &previous);
        settings.spotlight_shortcut = previous;
    }
    *state.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings.clone();
    write_store(app, STORE_KEY, &settings)?;

    app.emit("settings-changed", &settings)
        .map_err(|e| e.to_string())?;
    Ok(settings)
}

/// 현재 펫 설정 조회 (설정 창 편집용 원본)
#[tauri::command]
pub fn get_pet_settings(state: State<'_, SettingsState>) -> PetSettings {
    state.pet_settings()
}

/// 현재 엔타이틀먼트가 반영된 런타임 펫 설정 조회 (펫 창용)
#[tauri::command]
pub fn get_runtime_pet_settings(
    state: State<'_, SettingsState>,
    entitlement: State<'_, EntitlementState>,
) -> PetSettings {
    state.effective_pet_settings(entitlement.is_pro())
}

/// 펫 설정 저장 후 모든 창에 pet-settings-changed 이벤트 전송
#[tauri::command]
pub fn save_pet_settings(
    app: AppHandle,
    state: State<'_, SettingsState>,
    entitlement: State<'_, EntitlementState>,
    pet: PetSettings,
) -> Result<PetSettings, String> {
    store_pet(&app, &state, pet, entitlement.is_pro())
}

/// 펫 표시 여부만 변경한다. (트레이 메뉴에서 호출 — Free에서도 항상 허용)
pub fn set_pet_enabled(app: &AppHandle, enabled: bool) -> Result<PetSettings, String> {
    let state = app.state::<SettingsState>();
    let is_pro = app.state::<EntitlementState>().is_pro();
    let pet = PetSettings {
        pet_enabled: enabled,
        ..state.pet_settings()
    };
    store_pet(app, &state, pet, is_pro)
}

/// 펫 설정을 보정해 상태·저장소에 반영하고 변경 이벤트를 보낸다. (커맨드·트레이 공통)
fn store_pet(
    app: &AppHandle,
    state: &SettingsState,
    pet: PetSettings,
    is_pro: bool,
) -> Result<PetSettings, String> {
    let previous = state.pet_settings();
    let pet = pet.normalized();
    check_pet_pro_write(&previous, &pet, is_pro)?;
    *state.pet.lock().unwrap_or_else(|e| e.into_inner()) = pet.clone();
    write_store(app, PET_STORE_KEY, &pet)?;

    app.emit("pet-settings-changed", &pet)
        .map_err(|e| e.to_string())?;
    Ok(pet)
}

/// 현재 AI 설정 조회 (평문 API 키 없이 마스킹 뷰만 반환 — V26/V31)
#[tauri::command]
pub fn get_ai_settings(state: State<'_, SettingsState>) -> AiSettingsView {
    state.ai_settings().to_view()
}

/// AI 설정 저장 후 모든 창에 ai-settings-changed(마스킹 뷰) 이벤트 전송
/// 단축키 3종(bubble/ghost/quick_clipboard)이 바뀌었으면 전역 단축키를 재등록하고, 등록 실패 시 이전 단축키를 유지한다.
/// 저장소(`settings.json`)에는 슬롯별 DPAPI로 암호화된 `api_key`만 기록한다.
#[tauri::command]
pub fn save_ai_settings(
    app: AppHandle,
    state: State<'_, SettingsState>,
    entitlement: State<'_, EntitlementState>,
    ai: AiSettingsUpdateInput,
) -> Result<AiSettingsView, String> {
    let previous = state.ai_settings();
    // 예약 키는 normalized()가 기본값으로 바꾸기 전에 원본으로 검사해 E19로 거부한다
    for s in [
        &ai.bubble_shortcut,
        &ai.ghost_shortcut,
        &ai.quick_clipboard_shortcut,
    ] {
        if !s.trim().is_empty() && is_reserved_global_shortcut(s) {
            return Err("E19:SHORTCUT_RESERVED".into());
        }
    }
    if dedupe_knowledge_folders(&ai.knowledge_folders).len() > MAX_KNOWLEDGE_FOLDERS {
        return Err("E19:KNOWLEDGE_MAX_3".into());
    }
    let mut ai = merge_ai_update(&previous, ai).normalized();
    validate_ai_settings(&previous, &ai, &state.spotlight_shortcut())?;
    check_ai_pro_write(&previous, &ai, entitlement.is_pro())?;

    if ai.bubble_shortcut != previous.bubble_shortcut
        && crate::register_bubble_shortcut(&app, &ai.bubble_shortcut).is_err()
    {
        let _ = crate::register_bubble_shortcut(&app, &previous.bubble_shortcut);
        ai.bubble_shortcut = previous.bubble_shortcut.clone();
    }
    if ai.ghost_shortcut != previous.ghost_shortcut
        && crate::register_ghost_shortcut(&app, &ai.ghost_shortcut).is_err()
    {
        let _ = crate::register_ghost_shortcut(&app, &previous.ghost_shortcut);
        ai.ghost_shortcut = previous.ghost_shortcut.clone();
    }
    if ai.quick_clipboard_shortcut != previous.quick_clipboard_shortcut
        && crate::register_quick_clipboard_shortcut(&app, &ai.quick_clipboard_shortcut).is_err()
    {
        let _ = crate::register_quick_clipboard_shortcut(&app, &previous.quick_clipboard_shortcut);
        ai.quick_clipboard_shortcut = previous.quick_clipboard_shortcut.clone();
    }

    // 메모리 상태에는 복호화된 평문 키를 유지하고, 디스크 저장 시에만 DPAPI 암호화 적용
    write_store(&app, AI_STORE_KEY, &ai.to_stored()?)?;
    *state.ai.lock().unwrap_or_else(|e| e.into_inner()) = ai.clone();

    let view = ai.to_view();
    app.emit("ai-settings-changed", &view)
        .map_err(|e| e.to_string())?;
    Ok(view)
}

/// 오늘의 할 일 목록을 정규화 및 검증한다. (최대 30개, 텍스트 1~200자)
pub(crate) fn validate_and_normalize_todos(todos: Vec<TodoItem>) -> Result<Vec<TodoItem>, String> {
    if todos.len() > MAX_TODOS {
        return Err("E19:TODOS_MAX_30".into());
    }
    let mut out = Vec::with_capacity(todos.len());
    for (idx, mut item) in todos.into_iter().enumerate() {
        item.text = item.text.trim().to_string();
        let len = item.text.chars().count();
        if !(1..=MAX_TODO_TEXT_LEN).contains(&len) {
            return Err("E19:INVALID_TODO_TEXT".into());
        }
        item.id = item.id.trim().to_string();
        if item.id.is_empty() {
            item.id = format!("todo_{}", idx + 1);
        }
        out.push(item);
    }
    Ok(out)
}

/// 이전 목록 대비 새로 완료(`done: true`)된 할 일 개수를 계산한다.
pub(crate) fn count_newly_completed_todos(previous: &[TodoItem], next: &[TodoItem]) -> u64 {
    let mut count = 0u64;
    for item in next {
        if !item.done {
            continue;
        }
        let was_done = previous
            .iter()
            .find(|p| p.id == item.id)
            .map(|p| p.done)
            .unwrap_or(false);
        if !was_done {
            count += 1;
        }
    }
    count
}

/// 오늘의 할 일 목록 조회
#[tauri::command]
pub fn get_todos(state: State<'_, SettingsState>) -> Vec<TodoItem> {
    state
        .todos
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// 오늘의 할 일 목록 저장 (Pro 전용, 비Pro 시 기존 데이터 보존 및 E10 반환)
#[tauri::command]
pub fn save_todos(
    app: AppHandle,
    state: State<'_, SettingsState>,
    entitlement: State<'_, EntitlementState>,
    todos: Vec<TodoItem>,
) -> Result<Vec<TodoItem>, String> {
    if !entitlement.is_pro() {
        return Err("E10:PRO_REQUIRED".into());
    }
    let normalized = validate_and_normalize_todos(todos)?;
    let newly_done = {
        let mut guard = state.todos.lock().unwrap_or_else(|e| e.into_inner());
        let delta = count_newly_completed_todos(&guard, &normalized);
        *guard = normalized.clone();
        delta
    };
    write_store(&app, TODOS_STORE_KEY, &normalized)?;
    if newly_done > 0 {
        update_usage_stats(&app, &state, |stats| {
            stats.completed_todos = stats.completed_todos.saturating_add(newly_done);
        });
    }
    app.emit("todos-changed", &normalized)
        .map_err(|e| e.to_string())?;
    Ok(normalized)
}

/// 로컬 전용 가치 카운터 조회
#[tauri::command]
pub fn get_usage_stats(state: State<'_, SettingsState>) -> UsageStats {
    state
        .usage_stats
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn update_usage_stats<F>(app: &AppHandle, state: &SettingsState, mutator: F)
where
    F: FnOnce(&mut UsageStats),
{
    let snapshot = {
        let mut guard = state.usage_stats.lock().unwrap_or_else(|e| e.into_inner());
        mutator(&mut guard);
        guard.clone()
    };
    let _ = write_store(app, USAGE_STATS_STORE_KEY, &snapshot);
    let _ = app.emit("usage-stats-changed", &snapshot);
}

/// AI 도움 성공 시 로컬 카운터 1 증가
pub fn increment_ai_help(app: &AppHandle) {
    if let Some(state) = app.try_state::<SettingsState>() {
        update_usage_stats(app, &state, |stats| {
            stats.ai_help_count = stats.ai_help_count.saturating_add(1);
        });
    }
}

/// 포모도로 집중 세션 완료 시 로컬 카운터 1 증가
pub fn increment_pomodoro_sessions(app: &AppHandle) {
    if let Some(state) = app.try_state::<SettingsState>() {
        update_usage_stats(app, &state, |stats| {
            stats.pomodoro_sessions = stats.pomodoro_sessions.saturating_add(1);
        });
    }
}

/// 현재 언어 설정·해석 언어 조회
#[tauri::command]
pub fn get_language(state: State<'_, SettingsState>) -> LanguageInfo {
    state.language_info()
}

/// 표시 언어 변경 (설정 저장 + 설정 창 제목·트레이 메뉴 즉시 동기화 + language-changed 이벤트)
#[tauri::command]
pub fn set_language(
    app: AppHandle,
    state: State<'_, SettingsState>,
    language: String,
) -> Result<LanguageInfo, String> {
    let normalized = normalize_language(&language);
    *state.language.lock().unwrap_or_else(|e| e.into_inner()) = normalized.clone();
    write_store(&app, LANGUAGE_STORE_KEY, &normalized)?;
    let info = state.language_info();

    if let Some(window) = app.get_webview_window("settings") {
        let title = if info.resolved == "ko" {
            "Wobble 설정"
        } else {
            "Wobble Settings"
        };
        let _ = window.set_title(title);
    }
    tray::refresh_menu(&app);
    app.emit("language-changed", &info)
        .map_err(|e| e.to_string())?;
    Ok(info)
}

/// 번들된 서드파티 오픈소스 라이선스 고지 전문을 반환한다. (S10 보기 버튼용)
#[tauri::command]
pub fn get_third_party_notices() -> String {
    include_str!("../../public/THIRD_PARTY_NOTICES.txt").to_string()
}

/// 현재 앱 패키지 버전(`Cargo.toml` 기준)을 반환한다.
#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// 저장소에서 key 값을 읽는다. 없거나 형식이 맞지 않으면 기본값을 반환한다.
pub(crate) fn read_store<T: DeserializeOwned + Default>(app: &AppHandle, key: &str) -> T {
    app.store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(key))
        .and_then(|value| serde_json::from_value::<T>(value).ok())
        .unwrap_or_default()
}

/// 저장소에 key 값을 쓰고 파일로 저장한다.
pub(crate) fn write_store<T: Serialize>(
    app: &AppHandle,
    key: &str,
    value: &T,
) -> Result<(), String> {
    let store = app.store(STORE_FILE).map_err(|e| e.to_string())?;
    store.set(key, serde_json::to_value(value).map_err(|e| e.to_string())?);
    store.save().map_err(|e| e.to_string())
}

/// #rrggbb 형식 색상인지 검사한다.
fn is_hex_color(value: &str) -> bool {
    value.len() == 7 && value.starts_with('#') && value[1..].chars().all(|c| c.is_ascii_hexdigit())
}

/// 단독 Esc/Escape 키인지 확인한다. (V9: 스포트라이트 끄기 전용이므로 토글 단축키로 지정 불가)
pub(crate) fn is_reserved_spotlight_shortcut(shortcut: &str) -> bool {
    let trimmed = shortcut.trim();
    trimmed.eq_ignore_ascii_case("esc") || trimmed.eq_ignore_ascii_case("escape")
}

/// 클릭 물결 버튼 목록을 중복 제거 후 고정 순서(left→right→middle)로 정규화한다. (V16)
fn normalize_ripple_buttons(buttons: &[String]) -> Vec<String> {
    let mut out = Vec::with_capacity(3);
    for allowed in RIPPLE_BUTTON_ORDER {
        if buttons.iter().any(|b| b == allowed) {
            out.push(allowed.to_string());
        }
    }
    if out.is_empty() {
        out.push("left".into());
    }
    out
}

/// 언어 설정값 정규화 ("auto" | "ko" | "en", V15)
pub(crate) fn normalize_language(value: &str) -> String {
    if LANGUAGES.contains(&value) {
        value.to_string()
    } else {
        "auto".into()
    }
}

/// 설정값과 OS 한국어 여부에 따라 최종 표시 언어를 결정한다. (V15)
pub(crate) fn resolve_language_with_os(setting: &str, os_korean: bool) -> String {
    match setting {
        "ko" => "ko".into(),
        "en" => "en".into(),
        _ => if os_korean { "ko" } else { "en" }.into(),
    }
}

/// Windows OS UI 언어가 한국어(`LANG_KOREAN = 0x12`)인지 확인한다.
#[cfg(target_os = "windows")]
fn is_os_korean() -> bool {
    use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    (lang_id & 0x03ff) == 0x12
}

#[cfg(not(target_os = "windows"))]
fn is_os_korean() -> bool {
    std::env::var("LANG")
        .or_else(|_| std::env::var("LC_ALL"))
        .map(|v| v.to_ascii_lowercase().starts_with("ko"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn app_settings_normalized_clamps_and_sanitizes() {
        let dirty = AppSettings {
            cursor_mode: "invalid".into(),
            cursor_shape: "star".into(),
            cursor_size: 999,
            fill_color: "red".into(),
            fill_opacity: 2.5,
            stroke_color: "#123".into(),
            stroke_width: -3.0,
            emoji_style: "weird".into(),
            emoji: "   ".into(),
            image_file: "..\\..\\evil.png".into(),
            character_order: "chaos".into(),
            character_cycle: "always".into(),
            character_interval_ms: 50,
            hotspot: "bottom".into(),
            sensitivity: 99,
            hold_ms: 50,
            real_cursor: "blink".into(),
            spotlight_shortcut: "   ".into(),
            spotlight_radius: 10,
            spotlight_dim: 5.0,
            click_ripple: "yes".into(),
            ripple_color: "#12".into(),
            ripple_buttons: vec!["middle".into(), "invalid".into(), "middle".into()],
            ripple_right_color: "blue".into(),
            ripple_middle_color: "#12345".into(),
        };
        let norm = dirty.normalized();
        assert_eq!(norm.cursor_mode, "shape");
        assert_eq!(norm.cursor_shape, "ring");
        assert_eq!(norm.cursor_size, 256);
        assert_eq!(norm.fill_color, "#ffc800");
        assert_eq!(norm.fill_opacity, 1.0);
        assert_eq!(norm.stroke_color, "#ff9800");
        assert_eq!(norm.stroke_width, 0.0);
        assert_eq!(norm.emoji_style, "single");
        assert_eq!(norm.emoji, "🐶");
        assert_eq!(norm.image_file, "");
        assert_eq!(norm.character_order, "sequence");
        assert_eq!(norm.character_cycle, "shake");
        assert_eq!(norm.character_interval_ms, 200);
        assert_eq!(norm.hotspot, "center");
        assert_eq!(norm.sensitivity, 10);
        assert_eq!(norm.hold_ms, 300);
        assert_eq!(norm.real_cursor, "hide");
        assert_eq!(norm.spotlight_shortcut, "Ctrl+Alt+F");
        assert_eq!(norm.spotlight_radius, 80);
        assert_eq!(norm.spotlight_dim, 0.9);
        assert_eq!(norm.click_ripple, "off");
        assert_eq!(norm.ripple_color, "#ff9800");
        assert_eq!(norm.ripple_buttons, vec!["middle"]);
        assert_eq!(norm.ripple_right_color, "#2196f3");
        assert_eq!(norm.ripple_middle_color, "#4caf50");
    }

    #[test]
    fn app_settings_preserves_cycle_and_validates_emoji_length() {
        let cycled = AppSettings {
            cursor_mode: "emoji".into(),
            emoji_style: "cycle".into(),
            emoji: " 🦄 ".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(cycled.emoji_style, "cycle");
        assert_eq!(cycled.emoji, "🦄");

        let legacy_char = AppSettings {
            cursor_mode: "character".into(),
            emoji: "🐱".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(legacy_char.cursor_mode, "emoji");
        assert_eq!(legacy_char.emoji_style, "cycle");
        assert_eq!(legacy_char.emoji, "🐱");

        let too_long = AppSettings {
            emoji: "🐶".repeat(17),
            ..Default::default()
        }
        .normalized();
        assert_eq!(too_long.emoji, "🐶");
    }

    #[test]
    fn ripple_buttons_normalize_order_and_empty_fallback() {
        let empty = AppSettings {
            ripple_buttons: vec!["bad".into()],
            ..Default::default()
        }
        .normalized();
        assert_eq!(empty.ripple_buttons, vec!["left"]);

        let reordered = AppSettings {
            ripple_buttons: vec!["middle".into(), "left".into(), "right".into(), "left".into()],
            ..Default::default()
        }
        .normalized();
        assert_eq!(reordered.ripple_buttons, vec!["left", "right", "middle"]);
    }

    #[test]
    fn free_projection_and_non_destructive_write_checks() {
        let pro_app = AppSettings {
            cursor_mode: "image".into(),
            emoji_style: "cycle".into(),
            ripple_buttons: vec!["left".into(), "right".into(), "middle".into()],
            ..Default::default()
        };
        let free_proj = pro_app.clone().projected(false);
        assert_eq!(free_proj.cursor_mode, "shape");
        assert_eq!(free_proj.emoji_style, "single");
        assert_eq!(free_proj.ripple_buttons, vec!["left"]);
        assert_eq!(pro_app.clone().projected(true).cursor_mode, "image");

        // 기존에 Pro 값이 저장돼 있었더라도 Free 필드(sensitivity)만 변경하는 저장은 허용해 데이터 보존
        let mut edit_free = pro_app.clone();
        edit_free.sensitivity = 8;
        assert!(check_app_pro_write(&pro_app, &edit_free, false).is_ok());

        // Free 상태에서 새로 Pro 모드를 활성화하려는 저장은 거부
        let base = AppSettings::default();
        let try_cycle = AppSettings {
            emoji_style: "cycle".into(),
            ..base.clone()
        };
        assert!(check_app_pro_write(&base, &try_cycle, false).is_err());
        assert!(check_app_pro_write(&base, &try_cycle, true).is_ok());

        let pro_pet = PetSettings {
            pet_kind: "fox".into(),
            pet_color: "#4a90e2".into(),
            ..Default::default()
        };
        let proj_pet = pro_pet.clone().projected(false);
        assert_eq!(proj_pet.pet_kind, "cat");
        assert_eq!(proj_pet.pet_color, "#f4a259");

        // 기존 fox가 남아 있던 상태에서 pet_enabled만 켜는 것은 허용
        let toggle_only = PetSettings {
            pet_enabled: true,
            ..pro_pet.clone()
        };
        assert!(check_pet_pro_write(&pro_pet, &toggle_only, false).is_ok());
        // 새로 fox 저장 시도는 거부
        assert!(check_pet_pro_write(&PetSettings::default(), &pro_pet, false).is_err());
    }

    #[test]
    fn language_normalization_and_auto_resolution() {
        assert_eq!(normalize_language("ko"), "ko");
        assert_eq!(normalize_language("en"), "en");
        assert_eq!(normalize_language("auto"), "auto");
        assert_eq!(normalize_language("fr"), "auto");

        assert_eq!(resolve_language_with_os("auto", true), "ko");
        assert_eq!(resolve_language_with_os("auto", false), "en");
        assert_eq!(resolve_language_with_os("ko", false), "ko");
        assert_eq!(resolve_language_with_os("en", true), "en");
    }

    #[test]
    fn pet_settings_normalized_clamps_and_sanitizes() {
        let dirty = PetSettings {
            pet_enabled: true,
            pet_kind: "pikachu".into(),
            pet_color: "brown".into(),
            pet_size: 500,
            pet_speed: 0,
            pet_follow_shake: false,
            pet_image_file: "../../secret.png".into(),
            pet_hide_fullscreen: true,
            pet_accessory: "crown".into(),
            pomodoro_work_min: 200,
            pomodoro_break_min: 0,
            wellness_interval_min: 99,
        };
        let norm = dirty.normalized();
        assert_eq!(norm.pet_kind, "cat");
        assert_eq!(norm.pet_color, "#f4a259");
        assert_eq!(norm.pet_size, 160);
        assert_eq!(norm.pet_speed, 1);
        assert_eq!(norm.pet_image_file, "");
        assert_eq!(norm.pet_accessory, "none");
        assert_eq!(norm.pomodoro_work_min, 90);
        assert_eq!(norm.pomodoro_break_min, 1);
        assert_eq!(norm.wellness_interval_min, 0);

        let valid = PetSettings {
            pet_kind: "image".into(),
            pet_color: "#7a5230".into(),
            pet_size: 48,
            pet_speed: 10,
            pet_image_file: "pet-123.png".into(),
            pet_accessory: "glasses".into(),
            pomodoro_work_min: 25,
            pomodoro_break_min: 5,
            wellness_interval_min: 45,
            ..Default::default()
        }
        .normalized();
        assert_eq!(valid.pet_kind, "image");
        assert_eq!(valid.pet_color, "#7a5230");
        assert_eq!(valid.pet_image_file, "pet-123.png");
        assert_eq!(valid.pet_accessory, "glasses");
        assert_eq!(valid.pomodoro_work_min, 25);
        assert_eq!(valid.pomodoro_break_min, 5);
        assert_eq!(valid.wellness_interval_min, 45);
        assert_eq!(valid.clone().projected(false).wellness_interval_min, 0);
        assert_eq!(valid.projected(true).wellness_interval_min, 45);
    }

    #[test]
    fn ai_settings_normalized_and_backward_compatible() {
        let empty: AiSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty.provider, "gemini");
        assert_eq!(empty.provider_configs.len(), 5);
        assert_eq!(empty.config_for("ollama").base_url, "http://localhost:11434");
        assert_eq!(empty.bubble_shortcut, "Ctrl+Alt+A");
        assert_eq!(empty.quick_clipboard_shortcut, "Ctrl+Alt+Q");
        assert_eq!(empty.quick_clipboard_action, "attach");
        assert!(empty.save_chat_history);
        assert_eq!(empty.note_file_path, "");
        assert_eq!(empty.ai_role, "general");
        assert!(empty.custom_skills.is_empty());

        let mut configs = BTreeMap::new();
        configs.insert(
            "openai".to_string(),
            StoredProviderConfig {
                api_key: "  sk-test  ".into(),
                model: "  gpt-4o-mini ".into(),
                base_url: String::new(),
            },
        );
        configs.insert(
            "ollama".to_string(),
            StoredProviderConfig {
                base_url: " http://127.0.0.1:11434/ ".into(),
                ..Default::default()
            },
        );
        configs.insert("unknown".to_string(), StoredProviderConfig::default());
        let dirty = AiSettings {
            provider: "OPENAI".into(),
            provider_configs: configs,
            bubble_shortcut: "  Ctrl+Shift+A  ".into(),
            quick_clipboard_action: " SUMMARIZE ".into(),
            knowledge_folders: vec![
                " C:\\Docs\\ ".into(),
                "c:\\docs".into(),
                "".into(),
                "D:\\A".into(),
                "D:\\B".into(),
                "D:\\C".into(),
            ],
            note_file_path: "  C:\\Notes\\wobble.md  ".into(),
            ai_role: "  DEV ".into(),
            custom_skills: vec![CustomSkill {
                id: "  ".into(),
                label: " PR 요약 ".into(),
                prompt: " 변경점을 요약해 줘 ".into(),
            }],
            ..Default::default()
        }
        .normalized();
        assert_eq!(dirty.provider, "openai");
        assert_eq!(dirty.provider_configs.len(), 5);
        assert!(!dirty.provider_configs.contains_key("unknown"));
        assert_eq!(dirty.active_config().api_key, "sk-test");
        assert_eq!(dirty.active_config().model, "gpt-4o-mini");
        assert_eq!(dirty.config_for("ollama").base_url, "http://127.0.0.1:11434");
        assert_eq!(dirty.bubble_shortcut, "Ctrl+Shift+A");
        assert_eq!(dirty.quick_clipboard_action, "summarize");
        assert_eq!(dirty.knowledge_folders, vec!["C:\\Docs", "D:\\A", "D:\\B"]);
        assert_eq!(dirty.note_file_path, "C:\\Notes\\wobble.md");
        assert_eq!(dirty.ai_role, "dev");
        assert_eq!(dirty.custom_skills[0].id, "skill_1");
        assert_eq!(dirty.custom_skills[0].label, "PR 요약");

        let bad_role = AiSettings {
            ai_role: "hacker".into(),
            quick_clipboard_action: "rm -rf".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(bad_role.ai_role, "general");
        assert_eq!(bad_role.quick_clipboard_action, "attach");

        let reserved_shortcut = AiSettings {
            bubble_shortcut: "Escape".into(),
            quick_clipboard_shortcut: "Win+Q".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(reserved_shortcut.bubble_shortcut, "Ctrl+Alt+A");
        assert_eq!(reserved_shortcut.quick_clipboard_shortcut, "Ctrl+Alt+Q");

        let bad_provider = AiSettings {
            provider: "unknown".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(bad_provider.provider, "gemini");

        // openai_compat 프로바이더 허용
        let compat = AiSettings {
            provider: "openai_compat".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(compat.provider, "openai_compat");
    }

    #[test]
    fn first_run_value_accepts_only_bool_true_as_done() {
        assert!(is_first_run_value(None));
        assert!(is_first_run_value(Some(&json!(false))));
        assert!(is_first_run_value(Some(&json!("true"))));
        assert!(is_first_run_value(Some(&json!(1))));
        assert!(is_first_run_value(Some(&Value::Null)));
        assert!(!is_first_run_value(Some(&json!(true))));
    }

    #[test]
    fn spotlight_shortcut_rejects_standalone_escape_only() {
        for reserved in ["esc", "ESC", "Escape", "  eScApE  "] {
            assert!(is_reserved_spotlight_shortcut(reserved));
            let norm = AppSettings {
                spotlight_shortcut: reserved.into(),
                ..Default::default()
            }
            .normalized();
            assert_eq!(norm.spotlight_shortcut, "Ctrl+Alt+F");
        }

        assert!(!is_reserved_spotlight_shortcut("Ctrl+Alt+Escape"));
        let combo = AppSettings {
            spotlight_shortcut: " Ctrl+Alt+Escape ".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(combo.spotlight_shortcut, "Ctrl+Alt+Escape");
    }

    #[test]
    fn custom_skills_validation_and_pro_gating() {
        let valid_skill = CustomSkill {
            id: "s1".into(),
            label: "요약".into(),
            prompt: "3줄 요약해 줘".into(),
        };
        assert!(validate_custom_skills(&vec![valid_skill.clone(); 4]).is_ok());

        // 5개 초과 거부 (V27)
        let err_max = validate_custom_skills(&vec![valid_skill.clone(); 5]).unwrap_err();
        assert!(err_max.starts_with("E19:"));

        // 빈 라벨 / 20자 초과 라벨 거부
        let empty_label = CustomSkill {
            id: "s2".into(),
            label: "   ".into(),
            prompt: "ok".into(),
        };
        assert!(validate_custom_skills(&[empty_label]).unwrap_err().starts_with("E19:"));

        let long_label = CustomSkill {
            id: "s3".into(),
            label: "가".repeat(21),
            prompt: "ok".into(),
        };
        assert!(validate_custom_skills(&[long_label]).unwrap_err().starts_with("E19:"));

        // 500자 초과 프롬프트 거부
        let long_prompt = CustomSkill {
            id: "s4".into(),
            label: "테스트".into(),
            prompt: "a".repeat(501),
        };
        assert!(validate_custom_skills(&[long_prompt]).unwrap_err().starts_with("E19:"));

        // 비Pro 상태에서 기존 저장된 Pro 데이터(dev, skills)는 보존한 채 API 키만 바꾸는 저장은 허용 (V30)
        let prev_pro = AiSettings {
            ai_role: "dev".into(),
            custom_skills: vec![valid_skill.clone()],
            ..Default::default()
        };
        let mut edit_key_only = prev_pro.clone();
        edit_key_only
            .provider_configs
            .get_mut("gemini")
            .unwrap()
            .api_key = "sk-new".into();
        assert!(check_ai_pro_write(&prev_pro, &edit_key_only, false).is_ok());

        // Free 상태에서 새로 역할 전환/스킬 추가 시도는 E10 반환
        let base = AiSettings::default();
        let try_role = AiSettings {
            ai_role: "writer".into(),
            ..base.clone()
        };
        assert_eq!(
            check_ai_pro_write(&base, &try_role, false).unwrap_err(),
            "E10:PRO_REQUIRED"
        );
        assert!(check_ai_pro_write(&base, &try_role, true).is_ok());
    }

    #[test]
    fn todos_validation_and_completion_delta() {
        let valid: Vec<TodoItem> = (0..30)
            .map(|i| TodoItem {
                id: format!("t{i}"),
                text: format!("  할 일 {i}  "),
                done: i % 2 == 0,
                created_at: 1000 + i as u64,
            })
            .collect();
        let norm = validate_and_normalize_todos(valid.clone()).unwrap();
        assert_eq!(norm.len(), 30);
        assert_eq!(norm[0].text, "할 일 0");

        // 31개 초과 거부
        let mut too_many = valid.clone();
        too_many.push(TodoItem {
            id: "t30".into(),
            text: "초과".into(),
            done: false,
            created_at: 2000,
        });
        assert!(validate_and_normalize_todos(too_many).unwrap_err().starts_with("E19:"));

        // 빈 텍스트 / 200자 초과 거부
        assert!(validate_and_normalize_todos(vec![TodoItem {
            id: "1".into(),
            text: "   ".into(),
            done: false,
            created_at: 1,
        }])
        .unwrap_err()
        .starts_with("E19:"));

        assert!(validate_and_normalize_todos(vec![TodoItem {
            id: "1".into(),
            text: "x".repeat(201),
            done: false,
            created_at: 1,
        }])
        .unwrap_err()
        .starts_with("E19:"));

        // 새로 완료된 할 일 카운트 계산
        let prev = vec![
            TodoItem {
                id: "1".into(),
                text: "A".into(),
                done: true,
                created_at: 1,
            },
            TodoItem {
                id: "2".into(),
                text: "B".into(),
                done: false,
                created_at: 2,
            },
        ];
        let next = vec![
            TodoItem {
                id: "1".into(),
                text: "A".into(),
                done: true,
                created_at: 1,
            },
            TodoItem {
                id: "2".into(),
                text: "B".into(),
                done: true,
                created_at: 2,
            },
            TodoItem {
                id: "3".into(),
                text: "C".into(),
                done: true,
                created_at: 3,
            },
        ];
        assert_eq!(count_newly_completed_todos(&prev, &next), 2);
    }

    #[test]
    fn mask_api_key_boundaries_v31() {
        assert_eq!(mask_api_key(""), "");
        assert_eq!(mask_api_key("   "), "");
        assert_eq!(mask_api_key("abcdefg"), "••••••••");
        assert_eq!(mask_api_key("a"), "••••••••");
        assert_eq!(mask_api_key("abcdefgh"), "abc••••efgh");
        assert_eq!(mask_api_key("sk-test1234567890abcd"), "sk-••••abcd");
        // 한글 포함 시에도 문자 경계 기준으로 안전하게 마스킹 (패닉 없음)
        assert_eq!(mask_api_key("가나다라마바사아"), "가나다••••마바사아");
        assert_eq!(mask_api_key("키한글7자"), "••••••••");
    }

    #[test]
    fn v04_single_key_json_migrates_to_provider_configs() {
        let v04 = json!({
            "provider": "openai",
            "api_key": "sk-legacy-plain-key",
            "model": "gpt-4o",
            "base_url": "http://192.168.0.10:11434/",
            "bubble_shortcut": "Ctrl+Alt+A"
        });
        let mut ai: AiSettings = serde_json::from_value(v04).unwrap();
        assert!(ai.migrate_legacy_fields());
        let ai = ai.normalized();
        assert_eq!(ai.provider, "openai");
        assert_eq!(ai.active_config().api_key, "sk-legacy-plain-key");
        assert_eq!(ai.active_config().model, "gpt-4o");
        // v0.4 base_url은 Ollama 전용이었으므로 ollama 슬롯으로 이관
        assert_eq!(ai.config_for("ollama").base_url, "http://192.168.0.10:11434");
        assert_eq!(ai.config_for("gemini").api_key, "");
        // 레거시 최상위 키는 메모리·직렬화 모두에서 제거된다
        assert!(ai.api_key.is_empty());
        let serialized = serde_json::to_value(&ai).unwrap();
        assert!(serialized.get("api_key").is_none());
        assert!(serialized.get("model").is_none());
        assert!(serialized.get("base_url").is_none());

        // 이미 v0.5 슬롯에 값이 있으면 레거시가 덮어쓰지 않는다
        let mixed = json!({
            "provider": "gemini",
            "api_key": "legacy",
            "provider_configs": { "gemini": { "api_key": "dpapi:new", "model": "", "base_url": "" } }
        });
        let mut ai2: AiSettings = serde_json::from_value(mixed).unwrap();
        assert!(ai2.migrate_legacy_fields());
        assert_eq!(ai2.config_for("gemini").api_key, "dpapi:new");

        // 레거시 필드가 없으면 재저장 불필요
        let mut clean: AiSettings = serde_json::from_str("{}").unwrap();
        assert!(!clean.migrate_legacy_fields());
    }

    #[test]
    fn ai_settings_view_never_contains_plain_key_v26() {
        let mut ai = AiSettings::default();
        ai.provider_configs.get_mut("gemini").unwrap().api_key = "AIzaSySecretPlainKey123".into();
        ai.provider_configs.get_mut("claude").unwrap().api_key = "zq7Kx".into();
        let view = ai.to_view();
        let json_text = serde_json::to_string(&view).unwrap();
        assert!(!json_text.contains("AIzaSySecretPlainKey123"));
        assert!(!json_text.contains("\"api_key\""));
        assert!(!json_text.contains("zq7Kx"));
        let gem = &view.provider_configs["gemini"];
        assert!(gem.has_api_key);
        assert_eq!(gem.api_key_masked, "AIz••••y123");
        assert!(!view.provider_configs["openai"].has_api_key);
        assert_eq!(view.provider_configs.len(), 5);
    }

    #[test]
    fn merge_update_preserves_key_when_blank_and_clears_on_request() {
        let mut prev = AiSettings::default();
        prev.provider_configs.get_mut("gemini").unwrap().api_key = "gem-key-1234".into();
        prev.provider_configs.get_mut("openai").unwrap().api_key = "sk-old-123456".into();
        let mut input = AiSettingsUpdateInput::default();
        input.provider_configs.insert(
            "gemini".into(),
            ProviderConfigUpdateInput {
                api_key_update: Some("   ".into()),
                model: "gemini-2.5-pro".into(),
                ..Default::default()
            },
        );
        input.provider_configs.insert(
            "openai".into(),
            ProviderConfigUpdateInput {
                api_key_update: Some("sk-new-key".into()),
                clear_api_key: true,
                ..Default::default()
            },
        );
        input.provider_configs.insert(
            "claude".into(),
            ProviderConfigUpdateInput {
                api_key_update: Some(" sk-ant-new ".into()),
                ..Default::default()
            },
        );
        let merged = merge_ai_update(&prev, input).normalized();
        assert_eq!(merged.config_for("gemini").api_key, "gem-key-1234");
        assert_eq!(merged.config_for("gemini").model, "gemini-2.5-pro");
        assert_eq!(merged.config_for("openai").api_key, "");
        assert_eq!(merged.config_for("claude").api_key, "sk-ant-new");
        // 입력에 없는 슬롯은 이전 값 유지
        assert_eq!(merged.config_for("ollama").base_url, "http://localhost:11434");
        // 누락 필드는 기본값 (save_chat_history = true)
        assert!(merged.save_chat_history);
    }

    #[test]
    fn openai_compat_url_validation_v31() {
        assert!(validate_compat_base_url("https://api.example.com/v1").is_ok());
        assert!(validate_compat_base_url("http://localhost:1234/v1").is_ok());
        assert!(validate_compat_base_url("http://127.0.0.1:8080/v1").is_ok());
        for bad in [
            "",
            "   ",
            "http://api.external.com/v1",
            "ftp://bad.host",
            "http://192.168.0.5:1234/v1",
            "javascript:alert(1)",
        ] {
            assert_eq!(
                validate_compat_base_url(bad).unwrap_err(),
                "E21:INVALID_ENDPOINT_URL",
                "{bad}"
            );
        }
    }

    #[test]
    fn webhook_url_validation_v33() {
        assert!(validate_webhook_url("").is_ok());
        assert!(validate_webhook_url("https://hooks.slack.com/services/T/B/x").is_ok());
        assert!(validate_webhook_url("https://discord.com/api/webhooks/1/abc").is_ok());
        for bad in [
            "http://hooks.example.com",
            "javascript:alert(1)",
            "file:///C:/Windows/win.ini",
            "https://169.254.169.254/latest/meta-data",
            "https://localhost/hook",
            "https://127.0.0.1:8443/x",
            "https://[::1]/x",
            "https://user@169.254.169.254/x",
            "https://",
            "https://exa mple.com",
            "https://[::ffff:169.254.169.254]/x",
            "https://[fe80::1]/x",
            "https://2852039166/x",
            "https://0xa9fea9fe/x",
            "https://0177.0.0.1/x",
        ] {
            assert_eq!(
                validate_webhook_url(bad).unwrap_err(),
                "E22:INVALID_WEBHOOK_URL",
                "{bad}"
            );
        }
    }

    #[test]
    fn debug_output_never_contains_plain_api_key_v26() {
        let mut ai = AiSettings::default();
        ai.provider_configs.get_mut("openai").unwrap().api_key =
            "sk-plainsecret1234567890".into();
        ai.api_key = "AIzaLegacyPlainKey123456".into();
        let dbg = format!("{ai:?}");
        assert!(!dbg.contains("plainsecret"), "{dbg}");
        assert!(!dbg.contains("LegacyPlainKey"), "{dbg}");
        let upd = ProviderConfigUpdateInput {
            api_key_update: Some("sk-updatesecret1234567890".into()),
            ..Default::default()
        };
        assert!(!format!("{upd:?}").contains("updatesecret"));
    }

    #[test]
    fn four_shortcuts_conflict_escape_and_win_blocked_v35() {
        assert!(check_shortcut_conflicts(&["Ctrl+Alt+F", "Ctrl+Alt+A", "Ctrl+Shift+G", "Ctrl+Alt+Q"]).is_ok());
        // 빈 값(비활성)은 중복 검사 제외
        assert!(check_shortcut_conflicts(&["Ctrl+Alt+F", "", "", "Ctrl+Alt+Q"]).is_ok());
        // 대소문자·수식키 순서 무시 중복
        assert_eq!(
            check_shortcut_conflicts(&["Ctrl+Alt+F", "Ctrl+Alt+A", "Ctrl+Shift+G", "alt+ctrl+a"])
                .unwrap_err(),
            "E19:SHORTCUT_CONFLICT"
        );
        for reserved in ["Esc", "escape", "Win+A", "Super+Q", "Ctrl+Meta+K"] {
            assert_eq!(
                check_shortcut_conflicts(&["Ctrl+Alt+F", reserved]).unwrap_err(),
                "E19:SHORTCUT_RESERVED",
                "{reserved}"
            );
            assert!(is_reserved_global_shortcut(reserved));
        }
        assert!(!is_reserved_global_shortcut("Ctrl+Alt+Escape"));
        assert!(!is_reserved_global_shortcut("Ctrl+Alt+W"));
        assert_eq!(normalize_shortcut_key(" Shift + Ctrl + a "), "ctrl+shift+a");
    }

    #[test]
    fn ai_pro_write_new_fields_non_destructive_v30() {
        let base = AiSettings::default();
        // Free: 지식 폴더 신규 추가 / 즉시 실행 동작 선택은 E10
        let add_folder = AiSettings {
            knowledge_folders: vec!["C:\\Docs".into()],
            ..base.clone()
        };
        assert_eq!(
            check_ai_pro_write(&base, &add_folder, false).unwrap_err(),
            "E10:PRO_REQUIRED"
        );
        assert!(check_ai_pro_write(&base, &add_folder, true).is_ok());
        let instant = AiSettings {
            quick_clipboard_action: "summarize".into(),
            ..base.clone()
        };
        assert_eq!(
            check_ai_pro_write(&base, &instant, false).unwrap_err(),
            "E10:PRO_REQUIRED"
        );

        // 체험 만료 후에도 기존 Pro 값을 유지하거나 줄이는 저장은 허용 (비파괴)
        let prev_pro = AiSettings {
            knowledge_folders: vec!["C:\\Docs".into(), "D:\\Code".into()],
            quick_clipboard_action: "translate".into(),
            ..base.clone()
        };
        let mut keep = prev_pro.clone();
        keep.ghost_opacity = 50;
        assert!(check_ai_pro_write(&prev_pro, &keep, false).is_ok());
        let shrink = AiSettings {
            knowledge_folders: vec!["c:\\docs".into()],
            ..prev_pro.clone()
        };
        assert!(check_ai_pro_write(&prev_pro, &shrink, false).is_ok());
    }

    #[test]
    fn validate_ai_settings_rejects_new_missing_folder_but_keeps_existing() {
        let tmp = std::env::temp_dir();
        let tmp_s = tmp.to_string_lossy().to_string();
        let missing = tmp.join("wobble_missing_folder_v05_xyz").to_string_lossy().to_string();
        let prev = AiSettings::default();
        let ok = AiSettings {
            knowledge_folders: vec![tmp_s.clone()],
            ..prev.clone()
        };
        assert!(validate_ai_settings(&prev, &ok, "Ctrl+Alt+F").is_ok());
        let bad = AiSettings {
            knowledge_folders: vec![missing.clone()],
            ..prev.clone()
        };
        assert_eq!(
            validate_ai_settings(&prev, &bad, "Ctrl+Alt+F").unwrap_err(),
            "E23:INVALID_KNOWLEDGE_FOLDER"
        );
        // 이미 등록돼 있던 폴더가 사라진 경우는 저장 허용 + 뷰에 missing 표시
        let prev_with_missing = AiSettings {
            knowledge_folders: vec![missing.clone()],
            ..prev.clone()
        };
        assert!(validate_ai_settings(&prev_with_missing, &prev_with_missing, "Ctrl+Alt+F").is_ok());
        assert_eq!(prev_with_missing.to_view().missing_knowledge_folders, vec![missing]);
        // spotlight와 중복되는 단축키는 E19
        let dup = AiSettings {
            quick_clipboard_shortcut: "Ctrl+Alt+F".into(),
            ..prev.clone()
        };
        assert_eq!(
            validate_ai_settings(&prev, &dup, "ctrl+alt+f").unwrap_err(),
            "E19:SHORTCUT_CONFLICT"
        );
        // openai_compat 활성 + URL 누락은 E21
        let compat = AiSettings {
            provider: "openai_compat".into(),
            ..prev.clone()
        };
        assert_eq!(
            validate_ai_settings(&prev, &compat, "Ctrl+Alt+F").unwrap_err(),
            "E21:INVALID_ENDPOINT_URL"
        );
        // 웹훅 http:// 는 E22
        let hook = AiSettings {
            webhook_url: "http://hooks.example.com".into(),
            ..prev
        };
        assert_eq!(
            validate_ai_settings(&AiSettings::default(), &hook, "Ctrl+Alt+F").unwrap_err(),
            "E22:INVALID_WEBHOOK_URL"
        );
    }
}
