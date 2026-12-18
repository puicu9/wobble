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
/// v0.7 F51: Pro 커스텀 스킬 최대 12개 (v0.6 4개에서 상향)
pub(crate) const MAX_CUSTOM_SKILLS: usize = 12;
/// v0.7 F51: Free가 팩 가져오기로 보유할 수 있는 스킬 상한
pub(crate) const FREE_IMPORT_SKILLS: usize = 4;
const MAX_SKILL_LABEL_LEN: usize = 20;
/// v0.7 F51: 스킬 프롬프트 최대 2,000자 (v0.6 500자에서 상향)
const MAX_SKILL_PROMPT_LEN: usize = 2_000;
/// v0.7 F51: 스킬 카테고리 최대 24자
const MAX_SKILL_CATEGORY_LEN: usize = 24;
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

/// 사용자 정의 AI 퀵 스킬 칩 항목 (v0.7: Pro 최대 12개 · 프롬프트 2,000자 · 카테고리)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomSkill {
    pub id: String,
    pub label: String,
    pub prompt: String,
    /// v0.7 F51: 카테고리 (기본 "", 최대 24자)
    pub category: String,
}

/// 지원 AI 프로바이더 5종 (v0.5: `openai_compat` 추가)
pub const AI_PROVIDERS: [&str; 5] = ["gemini", "openai", "claude", "ollama", "openai_compat"];
/// 전역 클립보드 AX 단축키 동작 4종 (`attach` 외 3종은 Pro 즉시 실행 모드)
pub const QUICK_CLIPBOARD_ACTIONS: [&str; 4] = ["attach", "summarize", "translate", "explain_error"];
/// 로컬 지식 폴더 최대 등록 개수 (Pro 전용)
pub const MAX_KNOWLEDGE_FOLDERS: usize = 3;
/// Ollama 기본 엔드포인트
pub const DEFAULT_OLLAMA_BASE_URL: &str = "http://localhost:11434";

// ===================================================================
// v0.6 F43: 로컬 MCP(stdio) 서버 설정
// ===================================================================

/// MCP 서버 최대 등록 개수 (v0.7: 로컬 stdio 3 + 원격 http 2 = 5슬롯 — 런타임 투영은 `mcp_server_limit`)
pub const MAX_MCP_SERVERS: usize = 5;
/// v0.7 F50: 로컬 stdio 서버 최대 개수 (Pro)
pub const MAX_MCP_STDIO_SERVERS: usize = 3;
/// v0.7 F50: 원격 Streamable HTTP 서버 최대 개수 (Pro)
pub const MAX_MCP_HTTP_SERVERS: usize = 2;
/// v0.7 F50: 원격 MCP 엔드포인트 URL 최대 길이
pub const MAX_MCP_URL_CHARS: usize = 512;
/// MCP 서버 이름 최대 길이
pub const MAX_MCP_NAME_CHARS: usize = 32;
/// MCP 실행 명령 최대 길이
pub const MAX_MCP_COMMAND_CHARS: usize = 260;
/// MCP 인자·환경변수 최대 개수
pub const MAX_MCP_ARGS: usize = 16;
pub const MAX_MCP_ENV: usize = 16;

/// 엔타이틀먼트별 로컬 stdio MCP 서버 사용 개수 (Free 1 / Pro 3)
pub fn mcp_server_limit(is_pro: bool) -> usize {
    if is_pro { MAX_MCP_STDIO_SERVERS } else { 1 }
}

/// v0.7 F50: 엔타이틀먼트별 원격 Streamable HTTP MCP 서버 사용 개수 (Free 0 / Pro 2)
pub fn mcp_remote_server_limit(is_pro: bool) -> usize {
    if is_pro { MAX_MCP_HTTP_SERVERS } else { 0 }
}

/// 엔타이틀먼트별 MCP 도구 호출 최대 라운드 (v0.7: Free 1 / Pro 5)
pub fn mcp_max_rounds(is_pro: bool) -> u32 {
    if is_pro { 5 } else { 1 }
}

/// 저장/런타임 MCP 환경변수 (`is_secret`이면 디스크 "dpapi:...", 메모리 평문 — Debug 마스킹 V26)
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredMcpEnvVar {
    pub key: String,
    pub is_secret: bool,
    pub value: String,
}

impl std::fmt::Debug for StoredMcpEnvVar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let value = if self.is_secret {
            mask_api_key(&self.value)
        } else {
            self.value.clone()
        };
        f.debug_struct("StoredMcpEnvVar")
            .field("key", &self.key)
            .field("is_secret", &self.is_secret)
            .field("value", &value)
            .finish()
    }
}

/// UI 조회용 MCP 환경변수 (시크릿은 마스킹 값만 노출)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct McpEnvVarView {
    pub key: String,
    pub is_secret: bool,
    pub value_display: String,
    pub has_value: bool,
}

/// UI 수정용 MCP 환경변수 (`value_update`가 None/공백이면 기존 값 유지)
#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct McpEnvVarInput {
    pub key: String,
    pub is_secret: bool,
    pub value_update: Option<String>,
    pub clear_value: bool,
}

impl std::fmt::Debug for McpEnvVarInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpEnvVarInput")
            .field("key", &self.key)
            .field("is_secret", &self.is_secret)
            .field("value_update", &self.value_update.as_deref().map(mask_api_key))
            .field("clear_value", &self.clear_value)
            .finish()
    }
}

/// v0.7 F50: MCP 전송 방식 2종
pub const MCP_TRANSPORTS: [&str; 2] = ["stdio", "http"];

/// 저장/런타임 MCP 서버 설정 (Debug는 env·Bearer 토큰 마스킹 수동 구현 — V26)
/// v0.7: `transport`가 비어 있거나 "http"가 아니면 stdio로 취급한다(v0.6 settings.json 하위 호환).
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredMcpServerConfig {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// v0.7 F50: "stdio" | "http"
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: Vec<StoredMcpEnvVar>,
    /// v0.7 F50: 원격 Streamable HTTP 엔드포인트 (https:// 필수, localhost 예외)
    pub endpoint_url: String,
    /// v0.7 F50: 원격 Bearer 토큰 (디스크 "dpapi:...", 메모리 평문 — V26)
    pub auth_token: String,
}

impl std::fmt::Debug for StoredMcpServerConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredMcpServerConfig")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("enabled", &self.enabled)
            .field("transport", &self.transport_kind())
            .field("command", &self.command)
            .field("args", &self.args)
            .field("cwd", &self.cwd)
            .field("env", &self.env)
            .field("endpoint_url", &self.endpoint_url)
            .field("auth_token", &mask_api_key(&self.auth_token))
            .finish()
    }
}

impl StoredMcpServerConfig {
    /// 정규화된 전송 방식 ("http" 외에는 모두 "stdio")
    pub fn transport_kind(&self) -> &'static str {
        if self.transport.trim().eq_ignore_ascii_case("http") { "http" } else { "stdio" }
    }

    /// 원격 Streamable HTTP 서버 여부
    pub fn is_http(&self) -> bool {
        self.transport_kind() == "http"
    }

    /// UI 조회 뷰로 변환한다. (시크릿 값·Bearer 토큰은 `mask_api_key`만 반환 — V26)
    pub fn to_view(&self) -> McpServerConfigView {
        McpServerConfigView {
            id: self.id.clone(),
            name: self.name.clone(),
            enabled: self.enabled,
            transport: self.transport_kind().to_string(),
            endpoint_url: self.endpoint_url.clone(),
            has_auth_token: !self.auth_token.is_empty(),
            auth_token_masked: mask_api_key(&self.auth_token),
            command: self.command.clone(),
            args: self.args.clone(),
            cwd: self.cwd.clone(),
            env: self
                .env
                .iter()
                .map(|e| McpEnvVarView {
                    key: e.key.clone(),
                    is_secret: e.is_secret,
                    value_display: if e.is_secret {
                        mask_api_key(&e.value)
                    } else {
                        e.value.clone()
                    },
                    has_value: !e.value.is_empty(),
                })
                .collect(),
        }
    }
}

/// UI 조회용 MCP 서버 설정
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct McpServerConfigView {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// v0.7 F50: "stdio" | "http"
    pub transport: String,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: Vec<McpEnvVarView>,
    /// v0.7 F50: 원격 엔드포인트
    pub endpoint_url: String,
    /// v0.7 F50: Bearer 토큰 등록 여부 (평문 미노출 — V26)
    pub has_auth_token: bool,
    pub auth_token_masked: String,
}

/// UI 수정/테스트용 MCP 서버 설정 (`test_mcp_server`·`save_ai_settings` 공용)
/// Debug는 `auth_token_update` 마스킹 수동 구현 (V26)
#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct McpServerConfigInput {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// v0.7 F50: 생략 시 "stdio"
    pub transport: Option<String>,
    pub command: String,
    pub args: Vec<String>,
    pub cwd: Option<String>,
    pub env: Vec<McpEnvVarInput>,
    /// v0.7 F50: 원격 엔드포인트 (http 전용)
    pub endpoint_url: Option<String>,
    /// v0.7 F50: None/공백이면 기존 DPAPI 토큰 유지
    pub auth_token_update: Option<String>,
    pub clear_auth_token: bool,
}

impl std::fmt::Debug for McpServerConfigInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("McpServerConfigInput")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("enabled", &self.enabled)
            .field("transport", &self.transport)
            .field("command", &self.command)
            .field("args", &self.args)
            .field("cwd", &self.cwd)
            .field("env", &self.env)
            .field("endpoint_url", &self.endpoint_url)
            .field("auth_token_update", &self.auth_token_update.as_deref().map(mask_api_key))
            .field("clear_auth_token", &self.clear_auth_token)
            .finish()
    }
}

/// MCP 서버 입력을 기존 저장값(같은 id)과 병합한다. (미입력 시크릿은 기존 DPAPI 값 유지)
pub fn merge_mcp_server_input(
    previous: &[StoredMcpServerConfig],
    input: McpServerConfigInput,
) -> StoredMcpServerConfig {
    let prev = previous.iter().find(|p| !input.id.trim().is_empty() && p.id == input.id.trim());
    let env = input
        .env
        .into_iter()
        .map(|e| {
            let key = e.key.trim().to_string();
            let prev_value = prev
                .and_then(|p| p.env.iter().find(|pe| pe.key == key))
                .map(|pe| pe.value.clone())
                .unwrap_or_default();
            let value = if e.clear_value {
                String::new()
            } else if let Some(v) = e.value_update.as_deref().filter(|v| !v.trim().is_empty()) {
                v.to_string()
            } else {
                prev_value
            };
            StoredMcpEnvVar {
                key,
                is_secret: e.is_secret,
                value,
            }
        })
        .collect();
    let auth_token = if input.clear_auth_token {
        String::new()
    } else if let Some(t) = input.auth_token_update.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        t.to_string()
    } else {
        prev.map(|p| p.auth_token.clone()).unwrap_or_default()
    };
    let transport = input
        .transport
        .as_deref()
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| t == "http")
        .unwrap_or_else(|| "stdio".to_string());
    StoredMcpServerConfig {
        id: input.id.trim().to_string(),
        name: input.name,
        enabled: input.enabled,
        transport,
        command: input.command,
        args: input.args,
        cwd: input.cwd,
        env,
        endpoint_url: input.endpoint_url.unwrap_or_default().trim().to_string(),
        auth_token,
    }
}

/// v0.7 F50: 원격 MCP 엔드포인트 URL 검증 — `https://` 필수, `http://localhost`·`http://127.0.0.1`만 예외 (그 외 E21)
pub fn validate_mcp_endpoint_url(url: &str) -> Result<(), String> {
    let trimmed = url.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > MAX_MCP_URL_CHARS
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err("E21:INVALID_ENDPOINT_URL".into());
    }
    validate_compat_base_url(trimmed)
}

/// MCP 서버 설정 1건을 검증한다. (빈 이름/명령·길이·개수 초과 E26)
pub(crate) fn validate_mcp_server(server: &StoredMcpServerConfig) -> Result<(), String> {
    const ERR: &str = "E26:MCP_INVALID_CONFIG";
    let name_len = server.name.trim().chars().count();
    let transport = server.transport.trim();
    if !transport.is_empty() && !MCP_TRANSPORTS.iter().any(|t| t.eq_ignore_ascii_case(transport)) {
        return Err(ERR.into());
    }
    // v0.7 F50: 원격 Streamable HTTP 서버는 명령 대신 엔드포인트 URL을 검증한다 (외부 평문 http:// E21)
    if server.is_http() {
        if !(1..=MAX_MCP_NAME_CHARS).contains(&name_len) {
            return Err(ERR.into());
        }
        return validate_mcp_endpoint_url(&server.endpoint_url);
    }
    let cmd_len = server.command.trim().chars().count();
    if !(1..=MAX_MCP_NAME_CHARS).contains(&name_len) || !(1..=MAX_MCP_COMMAND_CHARS).contains(&cmd_len) {
        return Err(ERR.into());
    }
    if server.args.len() > MAX_MCP_ARGS || server.env.len() > MAX_MCP_ENV {
        return Err(ERR.into());
    }
    let mut keys: Vec<String> = Vec::new();
    for e in &server.env {
        let k = e.key.trim();
        if k.is_empty() || k.contains('=') || k.contains('\0') || keys.iter().any(|x| x.eq_ignore_ascii_case(k)) {
            return Err(ERR.into());
        }
        keys.push(k.to_string());
    }
    if let Some(cwd) = server.cwd.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        if !std::path::Path::new(cwd).is_absolute() {
            return Err(ERR.into());
        }
    }
    Ok(())
}

// ===================================================================
// v0.6 F44: 비침습 음성(STT/TTS) 설정
// ===================================================================

/// STT 프로바이더 3종
pub const STT_PROVIDERS: [&str; 3] = ["active_openai", "local_whisper", "custom_endpoint"];
/// STT 언어 3종
pub const STT_LANGS: [&str; 3] = ["auto", "ko", "en"];

/// 디스크 저장 & 런타임 음성 설정 (`stt_api_key`는 DPAPI 암호화, Debug 마스킹 — V26)
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StoredVoiceSettings {
    pub stt_enabled: bool,
    pub stt_provider: String,
    pub stt_base_url: String,
    pub stt_model: String,
    pub stt_lang: String,
    pub stt_auto_send: bool,
    pub stt_api_key: String,
    pub voice_shortcut: String,
    pub tts_enabled: bool,
    pub tts_auto_read: bool,
    pub tts_voice: String,
    pub tts_rate: f32,
}

impl Default for StoredVoiceSettings {
    fn default() -> Self {
        Self {
            stt_enabled: false,
            stt_provider: "active_openai".into(),
            stt_base_url: String::new(),
            stt_model: "whisper-1".into(),
            stt_lang: "auto".into(),
            stt_auto_send: false,
            stt_api_key: String::new(),
            voice_shortcut: String::new(),
            tts_enabled: true,
            tts_auto_read: false,
            tts_voice: String::new(),
            tts_rate: 1.0,
        }
    }
}

impl std::fmt::Debug for StoredVoiceSettings {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StoredVoiceSettings")
            .field("stt_enabled", &self.stt_enabled)
            .field("stt_provider", &self.stt_provider)
            .field("stt_base_url", &self.stt_base_url)
            .field("stt_model", &self.stt_model)
            .field("stt_lang", &self.stt_lang)
            .field("stt_api_key", &mask_api_key(&self.stt_api_key))
            .field("voice_shortcut", &self.voice_shortcut)
            .field("tts_enabled", &self.tts_enabled)
            .field("tts_auto_read", &self.tts_auto_read)
            .field("tts_rate", &self.tts_rate)
            .finish_non_exhaustive()
    }
}

impl StoredVoiceSettings {
    /// 허용 범위를 벗어난 값을 보정한다.
    fn normalized(mut self) -> Self {
        let d = Self::default();
        let provider = self.stt_provider.trim().to_ascii_lowercase();
        self.stt_provider = if STT_PROVIDERS.contains(&provider.as_str()) { provider } else { d.stt_provider };
        let lang = self.stt_lang.trim().to_ascii_lowercase();
        self.stt_lang = if STT_LANGS.contains(&lang.as_str()) { lang } else { d.stt_lang };
        self.stt_base_url = self.stt_base_url.trim().trim_end_matches('/').to_string();
        self.stt_model = self.stt_model.trim().chars().take(64).collect();
        if self.stt_model.is_empty() {
            self.stt_model = d.stt_model;
        }
        self.stt_api_key = self.stt_api_key.trim().to_string();
        let vs = self.voice_shortcut.trim().to_string();
        self.voice_shortcut = if is_reserved_global_shortcut(&vs) { String::new() } else { vs };
        self.tts_voice = self.tts_voice.trim().chars().take(120).collect();
        self.tts_rate = if self.tts_rate.is_finite() { self.tts_rate.clamp(0.7, 1.5) } else { 1.0 };
        self
    }

    /// UI 조회 뷰로 변환한다. (평문 `stt_api_key` 미포함)
    pub fn to_view(&self) -> VoiceSettingsView {
        VoiceSettingsView {
            stt_enabled: self.stt_enabled,
            stt_provider: self.stt_provider.clone(),
            stt_base_url: self.stt_base_url.clone(),
            stt_model: self.stt_model.clone(),
            stt_lang: self.stt_lang.clone(),
            stt_auto_send: self.stt_auto_send,
            has_stt_api_key: !self.stt_api_key.is_empty(),
            stt_api_key_masked: mask_api_key(&self.stt_api_key),
            voice_shortcut: self.voice_shortcut.clone(),
            tts_enabled: self.tts_enabled,
            tts_auto_read: self.tts_auto_read,
            tts_voice: self.tts_voice.clone(),
            tts_rate: self.tts_rate,
        }
    }

    /// UI 입력과 기존 값을 병합한다. (키 미입력 시 기존 DPAPI 키 유지)
    fn merged_with(&self, input: VoiceSettingsUpdateInput) -> Self {
        let stt_api_key = if input.clear_stt_api_key {
            String::new()
        } else if let Some(k) = input.stt_api_key_update.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
            k.to_string()
        } else {
            self.stt_api_key.clone()
        };
        Self {
            stt_enabled: input.stt_enabled,
            stt_provider: input.stt_provider,
            stt_base_url: input.stt_base_url,
            stt_model: input.stt_model,
            stt_lang: input.stt_lang,
            stt_auto_send: input.stt_auto_send,
            stt_api_key,
            voice_shortcut: input.voice_shortcut,
            tts_enabled: input.tts_enabled,
            tts_auto_read: input.tts_auto_read,
            tts_voice: input.tts_voice,
            tts_rate: input.tts_rate,
        }
    }
}

/// UI 조회용 음성 설정 뷰 (평문 키 없음)
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VoiceSettingsView {
    pub stt_enabled: bool,
    pub stt_provider: String,
    pub stt_base_url: String,
    pub stt_model: String,
    pub stt_lang: String,
    pub stt_auto_send: bool,
    pub has_stt_api_key: bool,
    pub stt_api_key_masked: String,
    pub voice_shortcut: String,
    pub tts_enabled: bool,
    pub tts_auto_read: bool,
    pub tts_voice: String,
    pub tts_rate: f32,
}

/// UI 수정 입력 DTO (Debug는 `stt_api_key_update` 마스킹 수동 구현)
#[derive(Clone, Deserialize)]
#[serde(default)]
pub struct VoiceSettingsUpdateInput {
    pub stt_enabled: bool,
    pub stt_provider: String,
    pub stt_base_url: String,
    pub stt_model: String,
    pub stt_lang: String,
    pub stt_auto_send: bool,
    pub stt_api_key_update: Option<String>,
    pub clear_stt_api_key: bool,
    pub voice_shortcut: String,
    pub tts_enabled: bool,
    pub tts_auto_read: bool,
    pub tts_voice: String,
    pub tts_rate: f32,
}

impl Default for VoiceSettingsUpdateInput {
    fn default() -> Self {
        let d = StoredVoiceSettings::default();
        Self {
            stt_enabled: d.stt_enabled,
            stt_provider: d.stt_provider,
            stt_base_url: d.stt_base_url,
            stt_model: d.stt_model,
            stt_lang: d.stt_lang,
            stt_auto_send: d.stt_auto_send,
            stt_api_key_update: None,
            clear_stt_api_key: false,
            voice_shortcut: d.voice_shortcut,
            tts_enabled: d.tts_enabled,
            tts_auto_read: d.tts_auto_read,
            tts_voice: d.tts_voice,
            tts_rate: d.tts_rate,
        }
    }
}

impl std::fmt::Debug for VoiceSettingsUpdateInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VoiceSettingsUpdateInput")
            .field("stt_enabled", &self.stt_enabled)
            .field("stt_provider", &self.stt_provider)
            .field("stt_base_url", &self.stt_base_url)
            .field("stt_api_key_update", &self.stt_api_key_update.as_deref().map(mask_api_key))
            .field("clear_stt_api_key", &self.clear_stt_api_key)
            .field("voice_shortcut", &self.voice_shortcut)
            .finish_non_exhaustive()
    }
}

// ===================================================================
// v0.6 F45: 다단계 AX 워크플로우
// ===================================================================

/// 커스텀 워크플로우 최대 개수 (v0.7 Pro 12개)
pub const MAX_AX_WORKFLOWS: usize = 12;
/// 허용 단계 종류 8종 (v0.7 F51: knowledge_search · mcp_tool · ocr_file 추가)
pub const AX_STEP_KINDS: [&str; 8] = [
    "ai_prompt",
    "extract_todos",
    "save_note",
    "send_webhook",
    "copy_clipboard",
    "knowledge_search",
    "mcp_tool",
    "ocr_file",
];
/// v0.7 F51: 단계 수 상한 (Free 런타임 3 / Pro 5)
pub const MAX_WORKFLOW_STEPS: usize = 5;
const MAX_WORKFLOW_NAME_CHARS: usize = 24;
const MAX_WORKFLOW_DESC_CHARS: usize = 80;
const MAX_STEP_LABEL_CHARS: usize = 24;
/// v0.7 F51: 단계 프롬프트·MCP 인자 템플릿 최대 2,000자 (v0.6 1,500자에서 상향)
const MAX_STEP_PROMPT_CHARS: usize = 2_000;
/// v0.7 F51: 지식 검색어·OCR 경로 등 보조 필드 최대 길이
const MAX_STEP_AUX_CHARS: usize = 520;

/// 워크플로우 단계 1개
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AxWorkflowStep {
    /// `AX_STEP_KINDS` 8종 중 하나
    pub kind: String,
    /// 최대 24자
    pub label: String,
    /// 최대 2,000자 (변수 6종 치환)
    pub prompt_template: Option<String>,
    pub note_profile: Option<String>,
    /// v0.7 F51: knowledge_search 검색어 (생략 시 {{input}})
    pub knowledge_query: Option<String>,
    /// v0.7 F51: mcp_tool 대상 서버 ID
    pub mcp_server_id: Option<String>,
    /// v0.7 F51: mcp_tool 도구 이름
    pub mcp_tool_name: Option<String>,
    /// v0.7 F51: mcp_tool JSON 인자 템플릿
    pub mcp_args_template: Option<String>,
    /// v0.7 F51: ocr_file 파일 경로 (생략 시 {{file}})
    pub ocr_file_path: Option<String>,
    /// v0.7 F51: 외부 팩에서 유입된 웹훅/MCP 단계는 기본 true(비활성) — 사용자가 직접 활성화
    pub disabled_by_import: bool,
}

/// 다단계 AX 워크플로우 (v0.7: 2..=5단계, Free 런타임 상한 3단계)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AxWorkflow {
    pub id: String,
    /// 최대 24자
    pub name: String,
    /// 최대 80자
    pub description: String,
    pub steps: Vec<AxWorkflowStep>,
    /// v0.7 F51: Pro 전역 단축키 (E19 충돌 검증)
    pub shortcut: Option<String>,
    /// v0.7 F51: Pro 브리핑 스케줄러 연결 (기본 false)
    pub schedule_enabled: bool,
    /// v0.7 F51: "HH:MM" (비어 있으면 daily_briefing_time 공유)
    pub schedule_time: Option<String>,
}

impl AxWorkflow {
    /// 정리된 전역 단축키 (빈 값이면 None)
    pub fn shortcut_key(&self) -> Option<&str> {
        self.shortcut.as_deref().map(str::trim).filter(|s| !s.is_empty())
    }
}

/// 커스텀 워크플로우 목록을 검증한다. (최대 12개, 2~5단계, 허용 8종, 길이 상한 — 위반 시 E29)
pub(crate) fn validate_ax_workflows(workflows: &[AxWorkflow]) -> Result<(), String> {
    if workflows.len() > MAX_AX_WORKFLOWS {
        return Err("E29:WORKFLOWS_MAX_12".into());
    }
    let mut ids: Vec<&str> = Vec::new();
    for wf in workflows {
        const ERR: &str = "E29:INVALID_WORKFLOW";
        let name_len = wf.name.trim().chars().count();
        if !(1..=MAX_WORKFLOW_NAME_CHARS).contains(&name_len)
            || wf.description.trim().chars().count() > MAX_WORKFLOW_DESC_CHARS
            || !(2..=MAX_WORKFLOW_STEPS).contains(&wf.steps.len())
        {
            return Err(ERR.into());
        }
        if let Some(t) = wf.schedule_time.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
            if !is_valid_hhmm(t) {
                return Err(ERR.into());
            }
        }
        if !wf.id.is_empty() {
            if ids.contains(&wf.id.as_str()) {
                return Err(ERR.into());
            }
            ids.push(wf.id.as_str());
        }
        for step in &wf.steps {
            if !AX_STEP_KINDS.contains(&step.kind.as_str())
                || step.label.trim().chars().count() > MAX_STEP_LABEL_CHARS
            {
                return Err(ERR.into());
            }
            let len_of = |v: &Option<String>| v.as_deref().map(|p| p.trim().chars().count()).unwrap_or(0);
            let prompt_len = len_of(&step.prompt_template);
            if prompt_len > MAX_STEP_PROMPT_CHARS || (step.kind == "ai_prompt" && prompt_len == 0) {
                return Err(ERR.into());
            }
            if len_of(&step.mcp_args_template) > MAX_STEP_PROMPT_CHARS
                || len_of(&step.knowledge_query) > MAX_STEP_AUX_CHARS
                || len_of(&step.ocr_file_path) > MAX_STEP_AUX_CHARS
                || len_of(&step.mcp_server_id) > 64
                || len_of(&step.mcp_tool_name) > 128
            {
                return Err(ERR.into());
            }
            if step.kind == "mcp_tool" && (len_of(&step.mcp_server_id) == 0 || len_of(&step.mcp_tool_name) == 0) {
                return Err(ERR.into());
            }
            if let Some(args) = step.mcp_args_template.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
                // 변수 치환 전 템플릿은 `{{...}}` 자리표시자를 포함할 수 있으므로 문자열 리터럴로 감싼 JSON 형태만 확인
                if !args.starts_with('{') || !args.ends_with('}') {
                    return Err(ERR.into());
                }
            }
        }
    }
    Ok(())
}

// ===================================================================
// v0.7 F48: 멀티 프로바이더 스마트 라우팅 & 프라이버시
// ===================================================================

/// 프라이버시 모드 3종
pub const PRIVACY_MODES: [&str; 3] = ["standard", "local_preferred", "local_only"];
/// 라우팅 체인 최대 길이 (Pro 3 = 2단계 폴백)
pub const MAX_ROUTING_CHAIN: usize = 3;
/// Free 런타임 체인 길이 (2 = 1단계 폴백)
pub const FREE_ROUTING_CHAIN: usize = 2;
/// 긴 컨텍스트 라우팅 기본 기준 (12,000자)
pub const DEFAULT_LONG_CONTEXT_THRESHOLD: u32 = 12_000;

/// 라우팅 체인 항목 (model이 빈 문자열이면 provider_configs[provider].model 사용)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingChainEntry {
    pub provider: String,
    pub model: String,
    pub enabled: bool,
}

/// Pro 작업별 라우팅 규칙 (비Pro는 비파괴 보존·런타임 무시 — V30)
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingRules {
    pub vision_provider: Option<String>,
    pub vision_model: Option<String>,
    pub long_context_provider: Option<String>,
    pub long_context_model: Option<String>,
    pub long_context_threshold_chars: u32,
    /// E24 시크릿 감지 시 로컬 Ollama 최우선 (기본 true)
    pub secret_force_local_ollama: bool,
}

impl Default for RoutingRules {
    fn default() -> Self {
        Self {
            vision_provider: None,
            vision_model: None,
            long_context_provider: None,
            long_context_model: None,
            long_context_threshold_chars: DEFAULT_LONG_CONTEXT_THRESHOLD,
            secret_force_local_ollama: true,
        }
    }
}

/// 라우팅 & 프라이버시 설정
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiRoutingSettings {
    /// "standard" | "local_preferred" | "local_only"
    pub privacy_mode: String,
    /// 로컬 실패 시 클라우드 자동 폴백 허용 (기본 false — ⚑V7-4 A안)
    pub allow_cloud_fallback: bool,
    /// 최대 3개 (Free 런타임 2개)
    pub chain: Vec<RoutingChainEntry>,
    pub rules: RoutingRules,
    /// Pro 전용 12메시지 초과 히스토리 로컬 압축 (기본 false)
    pub compact_history_enabled: bool,
}

impl Default for AiRoutingSettings {
    fn default() -> Self {
        Self {
            privacy_mode: "standard".into(),
            allow_cloud_fallback: false,
            chain: Vec::new(),
            rules: RoutingRules::default(),
            compact_history_enabled: false,
        }
    }
}

impl AiRoutingSettings {
    fn normalized(mut self) -> Self {
        let mode = self.privacy_mode.trim().to_ascii_lowercase();
        self.privacy_mode = if PRIVACY_MODES.contains(&mode.as_str()) { mode } else { "standard".into() };
        let mut chain: Vec<RoutingChainEntry> = Vec::new();
        for mut e in self.chain.into_iter() {
            e.provider = e.provider.trim().to_ascii_lowercase();
            e.model = e.model.trim().chars().take(128).collect();
            if AI_PROVIDERS.contains(&e.provider.as_str()) {
                chain.push(e);
            }
        }
        chain.truncate(MAX_ROUTING_CHAIN);
        self.chain = chain;
        let norm_provider = |p: Option<String>| {
            p.map(|v| v.trim().to_ascii_lowercase())
                .filter(|v| AI_PROVIDERS.contains(&v.as_str()))
        };
        let norm_model = |m: Option<String>| {
            m.map(|v| v.trim().chars().take(128).collect::<String>()).filter(|v| !v.is_empty())
        };
        self.rules.vision_provider = norm_provider(self.rules.vision_provider.take());
        self.rules.vision_model = norm_model(self.rules.vision_model.take());
        self.rules.long_context_provider = norm_provider(self.rules.long_context_provider.take());
        self.rules.long_context_model = norm_model(self.rules.long_context_model.take());
        self.rules.long_context_threshold_chars = if self.rules.long_context_threshold_chars == 0 {
            DEFAULT_LONG_CONTEXT_THRESHOLD
        } else {
            self.rules.long_context_threshold_chars.clamp(1_000, 500_000)
        };
        self
    }

    /// 로컬 전용 모드 여부
    pub fn is_local_only(&self) -> bool {
        self.privacy_mode == "local_only"
    }
}

/// 엔타이틀먼트별 체인 사용 길이 (Free 2 / Pro 3)
pub fn routing_chain_limit(is_pro: bool) -> usize {
    if is_pro { MAX_ROUTING_CHAIN } else { FREE_ROUTING_CHAIN }
}

/// 비Pro 런타임 라우팅 투영 (체인 2개·규칙 무시·압축 OFF) — 저장 데이터는 비파괴 보존 (V30)
pub fn effective_routing(routing: &AiRoutingSettings, is_pro: bool) -> AiRoutingSettings {
    let mut r = routing.clone();
    r.chain.truncate(routing_chain_limit(is_pro));
    if !is_pro {
        r.rules = RoutingRules {
            secret_force_local_ollama: false,
            ..RoutingRules::default()
        };
        r.compact_history_enabled = false;
    }
    r
}

/// URL 호스트가 이 PC(localhost · 127.0.0.1 · [::1])인지 확인한다.
pub fn is_loopback_url(url: &str) -> bool {
    crate::ai::parse_http_url(url)
        .map(|(_, host, _, _)| {
            let h = host.trim().trim_matches(|c| c == '[' || c == ']').to_ascii_lowercase();
            h == "localhost" || h == "127.0.0.1" || h == "::1"
        })
        .unwrap_or(false)
}

/// 프로바이더·엔드포인트가 로컬 실행 대상인지 판별한다. (Ollama·openai_compat은 loopback 호스트일 때만 로컬)
pub fn is_local_endpoint(provider: &str, base_url: &str) -> bool {
    match provider {
        "ollama" => {
            let url = if base_url.trim().is_empty() { DEFAULT_OLLAMA_BASE_URL } else { base_url };
            is_loopback_url(url)
        }
        "openai_compat" => is_loopback_url(base_url),
        _ => false,
    }
}

/// `local_only` 모드에서 원격 전송을 차단한다. (E30 — 원격 LLM·STT·웹훅·원격 MCP 공통 게이트)
pub fn enforce_privacy_mode(ai_settings: &AiSettings, is_remote: bool) -> Result<(), String> {
    if is_remote && ai_settings.routing.is_local_only() {
        return Err("E30:LOCAL_ONLY_BLOCKED".into());
    }
    Ok(())
}

// ===================================================================
// v0.7 F49: 비침습 앱 인식 · 로컬 OCR 설정
// ===================================================================

/// 사용자 앱 프로필 최대 개수 (Pro)
pub const MAX_APP_PROFILES: usize = 10;
/// 사용자 추가 차단 exe 최대 개수
pub const MAX_APP_BLOCKLIST: usize = 30;
/// OCR 언어 선택지
pub const OCR_LANGS: [&str; 3] = ["auto", "ko-KR", "en-US"];

/// 앱 컨텍스트 프로필 (내장 5종 + Pro 사용자 프로필)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppContextProfile {
    pub id: String,
    /// 소문자 exe명 (예: ["code.exe"])
    pub exe_names: Vec<String>,
    pub display_name: String,
    pub recommended_role: String,
    /// 최대 2개
    pub recommended_skill_ids: Vec<String>,
    pub builtin: bool,
}

/// 앱 인식 설정 (기본 OFF — ⚑V7-8 A안)
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppContextSettings {
    pub enabled: bool,
    pub custom_profiles: Vec<AppContextProfile>,
    pub user_blocklist: Vec<String>,
}

/// exe명 정규화 (경로 제거·소문자·공백 제거)
pub(crate) fn normalize_exe_name(raw: &str) -> String {
    let t = raw.trim().trim_matches('"');
    let base = t.rsplit(['\\', '/']).next().unwrap_or(t);
    base.trim().to_lowercase()
}

impl AppContextSettings {
    pub(crate) fn normalized(mut self) -> Self {
        let mut block: Vec<String> = Vec::new();
        for b in &self.user_blocklist {
            let n = normalize_exe_name(b);
            if !n.is_empty() && n.chars().count() <= 64 && !block.contains(&n) {
                block.push(n);
            }
        }
        block.truncate(MAX_APP_BLOCKLIST);
        self.user_blocklist = block;
        let mut used: Vec<String> = Vec::new();
        for (idx, p) in self.custom_profiles.iter_mut().enumerate() {
            p.id = p.id.trim().to_string();
            if p.id.is_empty() || used.contains(&p.id) {
                p.id = format!("app_{}", idx + 1);
            }
            used.push(p.id.clone());
            p.builtin = false;
            p.display_name = p.display_name.trim().chars().take(32).collect();
            let mut exes: Vec<String> = Vec::new();
            for e in &p.exe_names {
                let n = normalize_exe_name(e);
                if !n.is_empty() && n.chars().count() <= 64 && !exes.contains(&n) {
                    exes.push(n);
                }
            }
            exes.truncate(8);
            p.exe_names = exes;
            let role = p.recommended_role.trim().to_ascii_lowercase();
            p.recommended_role = if AI_ROLES.contains(&role.as_str()) { role } else { "general".into() };
            p.recommended_skill_ids = p
                .recommended_skill_ids
                .iter()
                .map(|s| s.trim().chars().take(64).collect::<String>())
                .filter(|s| !s.is_empty())
                .take(2)
                .collect();
        }
        self.custom_profiles.truncate(MAX_APP_PROFILES);
        self
    }
}

/// 로컬 OCR 설정
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OcrSettings {
    /// Pro 전용 지식 폴더 스캔 PDF 백그라운드 OCR (기본 false)
    pub bg_folder_ocr_enabled: bool,
    /// "auto" | "ko-KR" | "en-US"
    pub preferred_lang: String,
}

impl Default for OcrSettings {
    fn default() -> Self {
        Self {
            bg_folder_ocr_enabled: false,
            preferred_lang: "auto".into(),
        }
    }
}

impl OcrSettings {
    fn normalized(mut self) -> Self {
        let lang = self.preferred_lang.trim();
        self.preferred_lang = OCR_LANGS
            .iter()
            .find(|l| l.eq_ignore_ascii_case(lang))
            .map(|l| l.to_string())
            .unwrap_or_else(|| "auto".into());
        self
    }
}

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
    /// v0.6 F43: 로컬 MCP(stdio) 서버 목록 (Free 1 / Pro 3)
    pub mcp_servers: Vec<StoredMcpServerConfig>,
    /// v0.6 F44: 음성(STT/TTS) 설정
    pub voice: StoredVoiceSettings,
    /// v0.6 F45: 커스텀 AX 워크플로우 (v0.7 Pro 최대 12개)
    pub ax_workflows: Vec<AxWorkflow>,
    /// v0.7 F48: 스마트 라우팅 & 프라이버시
    pub routing: AiRoutingSettings,
    /// v0.7 F49: 비침습 앱 인식
    pub app_context: AppContextSettings,
    /// v0.7 F49: OS 내장 로컬 OCR
    pub ocr: OcrSettings,
    /// v0.7 F47: (Pro 선택) 로컬 Ollama 임베딩 재순위 (기본 false)
    pub knowledge_ollama_embed: bool,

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
            .field("mcp_servers", &self.mcp_servers)
            .field("voice", &self.voice)
            .field("ax_workflows", &self.ax_workflows.len())
            .field("routing", &self.routing)
            .field("app_context", &self.app_context)
            .field("ocr", &self.ocr)
            .field("knowledge_ollama_embed", &self.knowledge_ollama_embed)
            .field("legacy_api_key", &mask_api_key(&self.api_key))
            .finish_non_exhaustive()
    }
}

/// UI 반환 및 `ai-settings-changed` 이벤트 전용 뷰 (평문 키 완전 차단)
/// v0.6: `tts_rate: f32` 포함으로 `Eq`는 derive하지 않는다.
#[derive(Clone, Debug, PartialEq, Serialize)]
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
    pub mcp_servers: Vec<McpServerConfigView>,
    pub voice: VoiceSettingsView,
    pub ax_workflows: Vec<AxWorkflow>,
    /// v0.7 F48~F49
    pub routing: AiRoutingSettings,
    pub app_context: AppContextSettings,
    pub ocr: OcrSettings,
    pub knowledge_ollama_embed: bool,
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
    /// v0.6: None(필드 생략)이면 기존 값 보존 — 프로바이더만 저장하는 호출의 데이터 소실 방지
    pub mcp_servers: Option<Vec<McpServerConfigInput>>,
    pub voice: Option<VoiceSettingsUpdateInput>,
    pub ax_workflows: Option<Vec<AxWorkflow>>,
    /// v0.7: None(필드 생략)이면 기존 값 보존 — 부분 저장 시 데이터 소실 원천 차단
    pub routing: Option<AiRoutingSettings>,
    pub app_context: Option<AppContextSettings>,
    pub ocr: Option<OcrSettings>,
    pub knowledge_ollama_embed: Option<bool>,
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
            mcp_servers: None,
            voice: None,
            ax_workflows: None,
            routing: None,
            app_context: None,
            ocr: None,
            knowledge_ollama_embed: None,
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
            mcp_servers: Vec::new(),
            voice: StoredVoiceSettings::default(),
            ax_workflows: Vec::new(),
            routing: AiRoutingSettings::default(),
            app_context: AppContextSettings::default(),
            ocr: OcrSettings::default(),
            knowledge_ollama_embed: false,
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
            skill.category = skill.category.trim().to_string();
        }
        // v0.6 F43: MCP 서버 공백 정리·ID 보정 (개수·길이 검증은 validate_ai_settings에서 E26)
        let mut used_ids: Vec<String> = Vec::new();
        for (idx, server) in self.mcp_servers.iter_mut().enumerate() {
            server.id = server.id.trim().to_string();
            if server.id.is_empty() || used_ids.contains(&server.id) {
                let mut n = idx + 1;
                while used_ids.contains(&format!("mcp_{n}")) {
                    n += 1;
                }
                server.id = format!("mcp_{n}");
            }
            used_ids.push(server.id.clone());
            server.name = server.name.trim().to_string();
            server.transport = server.transport_kind().to_string();
            server.endpoint_url = server.endpoint_url.trim().to_string();
            server.auth_token = server.auth_token.trim().to_string();
            server.command = server.command.trim().to_string();
            server.args = server.args.iter().map(|a| a.trim().to_string()).filter(|a| !a.is_empty()).collect();
            server.cwd = server.cwd.as_deref().map(str::trim).filter(|c| !c.is_empty()).map(str::to_string);
            for e in server.env.iter_mut() {
                e.key = e.key.trim().to_string();
            }
        }
        // v0.6 F44: 음성 설정 보정 (tts_rate 0.7..=1.5)
        self.voice = self.voice.normalized();
        // v0.6 F45: 워크플로우 공백 정리·ID 보정
        for (idx, wf) in self.ax_workflows.iter_mut().enumerate() {
            wf.id = wf.id.trim().to_string();
            if wf.id.is_empty() {
                wf.id = format!("wf_{}", idx + 1);
            }
            wf.name = wf.name.trim().to_string();
            wf.description = wf.description.trim().to_string();
            for step in wf.steps.iter_mut() {
                step.kind = step.kind.trim().to_ascii_lowercase();
                step.label = step.label.trim().to_string();
                step.prompt_template = step.prompt_template.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(str::to_string);
                step.note_profile = step.note_profile.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(str::to_string);
                let clean = |v: &Option<String>| v.as_deref().map(str::trim).filter(|p| !p.is_empty()).map(str::to_string);
                step.knowledge_query = clean(&step.knowledge_query);
                step.mcp_server_id = clean(&step.mcp_server_id);
                step.mcp_tool_name = clean(&step.mcp_tool_name);
                step.mcp_args_template = clean(&step.mcp_args_template);
                step.ocr_file_path = clean(&step.ocr_file_path);
                // 외부 연동이 아닌 단계는 가져오기 비활성 표시를 갖지 않는다
                if !matches!(step.kind.as_str(), "send_webhook" | "mcp_tool") {
                    step.disabled_by_import = false;
                }
            }
            // v0.7 F51: 단축키는 예약 키면 해제, 스케줄 시각은 HH:MM만 유지
            wf.shortcut = wf
                .shortcut
                .as_deref()
                .map(str::trim)
                .filter(|k| !k.is_empty() && !is_reserved_global_shortcut(k))
                .map(str::to_string);
            wf.schedule_time = wf
                .schedule_time
                .as_deref()
                .map(str::trim)
                .filter(|t| is_valid_hhmm(t))
                .map(str::to_string);
        }
        // v0.7 F48~F49 보정
        self.routing = self.routing.normalized();
        self.app_context = self.app_context.normalized();
        self.ocr = self.ocr.normalized();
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
            mcp_servers: self.mcp_servers.iter().map(StoredMcpServerConfig::to_view).collect(),
            voice: self.voice.to_view(),
            ax_workflows: self.ax_workflows.clone(),
            routing: self.routing.clone(),
            app_context: self.app_context.clone(),
            ocr: self.ocr.clone(),
            knowledge_ollama_embed: self.knowledge_ollama_embed,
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
        // v0.6: MCP 시크릿 환경변수·커스텀 STT 키도 DPAPI 암호화 (V26)
        for server in stored.mcp_servers.iter_mut() {
            for e in server.env.iter_mut() {
                if e.is_secret && !e.value.is_empty() {
                    e.value = dpapi::protect(&e.value)?;
                }
            }
            // v0.7 F50: 원격 MCP Bearer 토큰 DPAPI 암호화 (V26)
            if !server.auth_token.is_empty() {
                server.auth_token = dpapi::protect(&server.auth_token)?;
            }
        }
        if !stored.voice.stt_api_key.is_empty() {
            stored.voice.stt_api_key = dpapi::protect(&stored.voice.stt_api_key)?;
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
        // v0.6: None이면 이전 값 보존 (데이터 소실 방지)
        mcp_servers: match input.mcp_servers {
            Some(list) => list
                .into_iter()
                .map(|s| merge_mcp_server_input(&previous.mcp_servers, s))
                .collect(),
            None => previous.mcp_servers.clone(),
        },
        voice: match input.voice {
            Some(v) => previous.voice.merged_with(v),
            None => previous.voice.clone(),
        },
        ax_workflows: input.ax_workflows.unwrap_or_else(|| previous.ax_workflows.clone()),
        routing: input.routing.unwrap_or_else(|| previous.routing.clone()),
        app_context: input.app_context.unwrap_or_else(|| previous.app_context.clone()),
        ocr: input.ocr.unwrap_or_else(|| previous.ocr.clone()),
        knowledge_ollama_embed: input.knowledge_ollama_embed.unwrap_or(previous.knowledge_ollama_embed),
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

/// 전역 단축키(v0.6: spotlight/bubble/ghost/quick_clipboard/voice 5종)의 예약 키·중복을 검사한다. (V35·V38, E19 일원화)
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
    // v0.6: MCP 시크릿 환경변수·커스텀 STT 키 복호화 (실패 시 빈 값 폴백)
    for server in ai.mcp_servers.iter_mut() {
        for e in server.env.iter_mut() {
            if e.is_secret && !e.value.is_empty() {
                match dpapi::unprotect_or_legacy(&e.value) {
                    Ok((plain, migrated)) => {
                        e.value = plain;
                        needs_persist |= migrated;
                    }
                    Err(_) => e.value.clear(),
                }
            }
        }
        // v0.7 F50: 원격 MCP Bearer 토큰 복호화 (실패 시 빈 값 폴백)
        if !server.auth_token.trim().is_empty() {
            match dpapi::unprotect_or_legacy(&server.auth_token) {
                Ok((plain, migrated)) => {
                    server.auth_token = plain;
                    needs_persist |= migrated;
                }
                Err(_) => server.auth_token.clear(),
            }
        }
    }
    if !ai.voice.stt_api_key.trim().is_empty() {
        match dpapi::unprotect_or_legacy(&ai.voice.stt_api_key) {
            Ok((plain, migrated)) => {
                ai.voice.stt_api_key = plain;
                needs_persist |= migrated;
            }
            Err(_) => ai.voice.stt_api_key.clear(),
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

/// 커스텀 퀵 스킬 칩 입력값을 검증한다. (v0.7: 최대 12개, label 1~20자, prompt 1~2,000자, category ≤24자)
pub(crate) fn validate_custom_skills(skills: &[CustomSkill]) -> Result<(), String> {
    if skills.len() > MAX_CUSTOM_SKILLS {
        return Err("E19:CUSTOM_SKILLS_MAX_12".into());
    }
    for skill in skills {
        let label_len = skill.label.trim().chars().count();
        let prompt_len = skill.prompt.trim().chars().count();
        if !(1..=MAX_SKILL_LABEL_LEN).contains(&label_len)
            || !(1..=MAX_SKILL_PROMPT_LEN).contains(&prompt_len)
            || skill.category.trim().chars().count() > MAX_SKILL_CATEGORY_LEN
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
    // v0.6 F43: Free는 MCP 서버 1개까지만 새로 추가 가능 (기존 Pro 시절 서버 유지·삭제는 허용)
    let adds_server = next
        .mcp_servers
        .iter()
        .any(|s| !previous.mcp_servers.iter().any(|p| p.id == s.id));
    if adds_server && next.mcp_servers.len() > mcp_server_limit(false) {
        return Err("E10:PRO_REQUIRED".into());
    }
    // v0.7 F50: Free는 원격 Streamable HTTP 서버 0개 (기존 Pro 시절 원격 서버는 유지·삭제만 허용)
    let adds_remote = next.mcp_servers.iter().any(|s| {
        s.is_http() && !previous.mcp_servers.iter().any(|p| p.id == s.id && p.is_http() && p.endpoint_url == s.endpoint_url)
    });
    if adds_remote {
        return Err("E10:PRO_REQUIRED".into());
    }
    // v0.6 F44: 전역 음성 단축키·응답 자동 읽기는 Pro 전용
    if !next.voice.voice_shortcut.is_empty()
        && normalize_shortcut_key(&next.voice.voice_shortcut)
            != normalize_shortcut_key(&previous.voice.voice_shortcut)
    {
        return Err("E10:PRO_REQUIRED".into());
    }
    if next.voice.tts_auto_read && !previous.voice.tts_auto_read {
        return Err("E10:PRO_REQUIRED".into());
    }
    // v0.6 F45: 커스텀 워크플로우는 Pro 전용 (기존 값 그대로 두거나 비우는 저장은 허용 — V30)
    if !next.ax_workflows.is_empty() && next.ax_workflows != previous.ax_workflows {
        return Err("E10:PRO_REQUIRED".into());
    }
    // v0.7 F48: Free는 체인 2개(1단계 폴백)까지 — 규칙·히스토리 압축은 Pro 전용 (기존 값 보존·축소는 허용)
    let r = &next.routing;
    let pr = &previous.routing;
    if r.chain.len() > FREE_ROUTING_CHAIN && r.chain != pr.chain {
        return Err("E10:PRO_REQUIRED".into());
    }
    if r.rules != pr.rules && r.rules != RoutingRules::default() {
        return Err("E10:PRO_REQUIRED".into());
    }
    if r.compact_history_enabled && !pr.compact_history_enabled {
        return Err("E10:PRO_REQUIRED".into());
    }
    // v0.7 F49: 사용자 앱 프로필·지식 폴더 백그라운드 OCR은 Pro 전용
    if !next.app_context.custom_profiles.is_empty()
        && next.app_context.custom_profiles != previous.app_context.custom_profiles
    {
        return Err("E10:PRO_REQUIRED".into());
    }
    if next.ocr.bg_folder_ocr_enabled && !previous.ocr.bg_folder_ocr_enabled {
        return Err("E10:PRO_REQUIRED".into());
    }
    // v0.7 F47: 로컬 Ollama 임베딩 재순위는 Pro 전용
    if next.knowledge_ollama_embed && !previous.knowledge_ollama_embed {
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
    // v0.7 F51: 기존 5종 전역 단축키 + Pro 워크플로우 단축키 통합 충돌 검사 (E19)
    let mut all_shortcuts: Vec<&str> = vec![
        spotlight_shortcut,
        &next.bubble_shortcut,
        &next.ghost_shortcut,
        &next.quick_clipboard_shortcut,
        &next.voice.voice_shortcut,
    ];
    all_shortcuts.extend(next.ax_workflows.iter().filter_map(AxWorkflow::shortcut_key));
    check_shortcut_conflicts(&all_shortcuts)?;
    // v0.6 F43 / v0.7 F50: MCP 서버 설정 (로컬 3 + 원격 2, E26)
    let http_count = next.mcp_servers.iter().filter(|s| s.is_http()).count();
    let stdio_count = next.mcp_servers.len() - http_count;
    if next.mcp_servers.len() > MAX_MCP_SERVERS
        || stdio_count > MAX_MCP_STDIO_SERVERS
        || http_count > MAX_MCP_HTTP_SERVERS
    {
        return Err("E26:MCP_SERVERS_MAX".into());
    }
    for server in &next.mcp_servers {
        validate_mcp_server(server)?;
    }
    // v0.6 F44: STT URL은 localhost/127.0.0.1만 http:// 허용, 원격은 https:// 필수 (E21)
    if next.voice.stt_provider != "active_openai" && !next.voice.stt_base_url.is_empty() {
        validate_compat_base_url(&next.voice.stt_base_url)?;
    }
    // v0.6 F45: 커스텀 워크플로우 (E29)
    validate_ax_workflows(&next.ax_workflows)?;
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
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let result = apply_settings(&app, &state, settings, entitlement.is_pro());
    crate::error_i18n::localize_result(&app, result)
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
        let mut all: Vec<&str> = vec![
            &settings.spotlight_shortcut,
            &ai.bubble_shortcut,
            &ai.ghost_shortcut,
            &ai.quick_clipboard_shortcut,
            &ai.voice.voice_shortcut,
        ];
        // v0.7 F51: 워크플로우 단축키와의 충돌도 E19로 차단
        all.extend(ai.ax_workflows.iter().filter_map(AxWorkflow::shortcut_key));
        check_shortcut_conflicts(&all)?;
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
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let result = store_pet(&app, &state, pet, entitlement.is_pro());
    crate::error_i18n::localize_result(&app, result)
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

/// 전역 단축키 슬롯 4종 (AI 설정 소속 — 스포트라이트는 AppSettings 소속이라 제외)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShortcutSlot {
    Bubble,
    Ghost,
    QuickClipboard,
    Voice,
}

pub(crate) const SHORTCUT_SLOTS: [ShortcutSlot; 4] = [
    ShortcutSlot::Bubble,
    ShortcutSlot::Ghost,
    ShortcutSlot::QuickClipboard,
    ShortcutSlot::Voice,
];

/// N5: 단축키 재등록 → 저장을 하나의 트랜잭션으로 처리한다.
/// - 변경된 슬롯만 새 값으로 등록하고, 등록 실패 슬롯은 즉시 이전 값으로 되돌린다.
/// - `persist`(디스크 저장)가 실패하면 이번에 변경 성공한 슬롯만 이전 정상 값으로 재등록(롤백)한 뒤 오류를 반환한다.
/// 반환: 슬롯별 최종 적용 값 (SHORTCUT_SLOTS 순서)
pub(crate) fn apply_shortcuts_then_persist<FReg, FPersist>(
    previous: [&str; 4],
    next: [&str; 4],
    mut register: FReg,
    persist: FPersist,
) -> Result<[String; 4], String>
where
    FReg: FnMut(ShortcutSlot, &str) -> Result<(), String>,
    FPersist: FnOnce(&[String; 4]) -> Result<(), String>,
{
    let mut finals: [String; 4] = previous.map(str::to_string);
    let mut changed = [false; 4];
    for (i, slot) in SHORTCUT_SLOTS.iter().enumerate() {
        if next[i] == previous[i] {
            continue;
        }
        if register(*slot, next[i]).is_ok() {
            finals[i] = next[i].to_string();
            changed[i] = true;
        } else {
            let _ = register(*slot, previous[i]);
        }
    }
    if let Err(e) = persist(&finals) {
        for (i, slot) in SHORTCUT_SLOTS.iter().enumerate() {
            if changed[i] {
                let _ = register(*slot, previous[i]);
            }
        }
        return Err(e);
    }
    Ok(finals)
}

/// v0.7 F51: 런타임에 등록할 워크플로우 단축키 목록 `(workflow_id, shortcut)` (비Pro는 빈 목록 — V30)
pub(crate) fn effective_workflow_shortcuts(ai: &AiSettings, is_pro: bool) -> Vec<(String, String)> {
    if !is_pro {
        return Vec::new();
    }
    ai.ax_workflows
        .iter()
        .filter_map(|wf| wf.shortcut_key().map(|k| (wf.id.clone(), k.to_string())))
        .collect()
}

/// v0.7 F51 N5: 워크플로우 단축키 재등록 → 디스크 저장을 하나의 트랜잭션으로 처리한다.
/// 등록 실패 또는 저장 실패 시 이전 워크플로우 단축키 목록으로 재등록(롤백)한 뒤 오류를 반환한다.
pub(crate) fn persist_with_workflow_shortcuts<FReg, FPersist>(
    previous: &[(String, String)],
    next: &[(String, String)],
    mut register: FReg,
    persist: FPersist,
) -> Result<(), String>
where
    FReg: FnMut(&[(String, String)]) -> Result<(), String>,
    FPersist: FnOnce() -> Result<(), String>,
{
    let changed = previous != next;
    if changed {
        if let Err(e) = register(next) {
            let _ = register(previous);
            return Err(e);
        }
    }
    if let Err(e) = persist() {
        if changed {
            let _ = register(previous);
        }
        return Err(e);
    }
    Ok(())
}

/// 비Pro는 전역 음성 단축키를 저장값과 무관하게 해제 상태로 투영한다. (V30)
pub(crate) fn effective_voice_shortcut(ai: &AiSettings, is_pro: bool) -> String {
    if is_pro {
        ai.voice.voice_shortcut.clone()
    } else {
        String::new()
    }
}

/// AI 설정 저장 후 모든 창에 ai-settings-changed(마스킹 뷰) 이벤트 전송
/// 단축키 4종(bubble/ghost/quick_clipboard/voice)이 바뀌었으면 전역 단축키를 재등록하고, 등록 실패 시 이전 단축키를 유지한다.
/// 저장 실패 시에는 변경한 단축키를 이전 정상 값으로 자동 롤백한다. (N5)
/// 저장소(`settings.json`)에는 DPAPI로 암호화된 키·시크릿만 기록한다.
#[tauri::command]
pub fn save_ai_settings(
    app: AppHandle,
    state: State<'_, SettingsState>,
    entitlement: State<'_, EntitlementState>,
    ai: AiSettingsUpdateInput,
) -> Result<AiSettingsView, String> {
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let result = save_ai_settings_impl(&app, &state, entitlement.is_pro(), ai);
    crate::error_i18n::localize_result(&app, result)
}

fn save_ai_settings_impl(
    app: &AppHandle,
    state: &SettingsState,
    is_pro: bool,
    ai: AiSettingsUpdateInput,
) -> Result<AiSettingsView, String> {
    let previous = state.ai_settings();
    // 예약 키는 normalized()가 기본값으로 바꾸기 전에 원본으로 검사해 E19로 거부한다
    let voice_raw = ai.voice.as_ref().map(|v| v.voice_shortcut.clone()).unwrap_or_default();
    // v0.7 F51: 워크플로우 단축키 원본도 예약 키 검사 (normalized()가 조용히 지우기 전에 E19)
    let wf_raw: Vec<String> = ai
        .ax_workflows
        .as_ref()
        .map(|list| list.iter().filter_map(|w| w.shortcut.clone()).collect())
        .unwrap_or_default();
    for s in [
        &ai.bubble_shortcut,
        &ai.ghost_shortcut,
        &ai.quick_clipboard_shortcut,
        &voice_raw,
    ]
    .into_iter()
    .chain(wf_raw.iter())
    {
        if !s.trim().is_empty() && is_reserved_global_shortcut(s) {
            return Err("E19:SHORTCUT_RESERVED".into());
        }
    }
    if dedupe_knowledge_folders(&ai.knowledge_folders).len() > MAX_KNOWLEDGE_FOLDERS {
        return Err("E19:KNOWLEDGE_MAX_3".into());
    }
    let mut ai = merge_ai_update(&previous, ai).normalized();
    validate_ai_settings(&previous, &ai, &state.spotlight_shortcut())?;
    check_ai_pro_write(&previous, &ai, is_pro)?;

    let prev_voice = effective_voice_shortcut(&previous, is_pro);
    let next_voice = effective_voice_shortcut(&ai, is_pro);
    let previous_slots = [
        previous.bubble_shortcut.as_str(),
        previous.ghost_shortcut.as_str(),
        previous.quick_clipboard_shortcut.as_str(),
        prev_voice.as_str(),
    ];
    let next_slots = [
        ai.bubble_shortcut.clone(),
        ai.ghost_shortcut.clone(),
        ai.quick_clipboard_shortcut.clone(),
        next_voice.clone(),
    ];
    let prev_wf = effective_workflow_shortcuts(&previous, is_pro);
    let next_wf = effective_workflow_shortcuts(&ai, is_pro);
    let mut to_persist = ai.clone();
    let finals = apply_shortcuts_then_persist(
        previous_slots,
        [next_slots[0].as_str(), next_slots[1].as_str(), next_slots[2].as_str(), next_slots[3].as_str()],
        |slot, value| match slot {
            ShortcutSlot::Bubble => crate::register_bubble_shortcut(app, value),
            ShortcutSlot::Ghost => crate::register_ghost_shortcut(app, value),
            ShortcutSlot::QuickClipboard => crate::register_quick_clipboard_shortcut(app, value),
            ShortcutSlot::Voice => crate::register_voice_shortcut(app, value),
        },
        |finals| {
            to_persist.bubble_shortcut = finals[0].clone();
            to_persist.ghost_shortcut = finals[1].clone();
            to_persist.quick_clipboard_shortcut = finals[2].clone();
            // 음성 단축키 등록 실패 시에만 이전 저장값으로 되돌린다 (비Pro 투영 해제는 저장값을 지우지 않음 — V30)
            if is_pro && finals[3] != next_voice {
                to_persist.voice.voice_shortcut = previous.voice.voice_shortcut.clone();
            }
            // v0.7 F51 N5: 워크플로우 단축키 등록·저장 실패 시 이전 목록으로 롤백 (상위 4슬롯도 함께 롤백됨)
            // 메모리 상태에는 복호화된 평문 키를 유지하고, 디스크 저장 시에만 DPAPI 암호화 적용
            persist_with_workflow_shortcuts(
                &prev_wf,
                &next_wf,
                |list| crate::register_workflow_shortcuts(app, list),
                || write_store(app, AI_STORE_KEY, &to_persist.to_stored()?),
            )
        },
    )?;
    ai.bubble_shortcut = finals[0].clone();
    ai.ghost_shortcut = finals[1].clone();
    ai.quick_clipboard_shortcut = finals[2].clone();
    if is_pro && finals[3] != next_voice {
        ai.voice.voice_shortcut = previous.voice.voice_shortcut.clone();
    }
    *state.ai.lock().unwrap_or_else(|e| e.into_inner()) = ai.clone();

    // R4: 저장 성공 후 삭제·비활성화된 MCP 서버의 풀 프로세스를 즉시 종료한다 (앱 종료까지 잔존 방지)
    // kill + wait가 저장 응답을 막지 않도록 별도 스레드에서 수행
    let stop_ids = crate::mcp::servers_to_stop(&previous.mcp_servers, &ai.mcp_servers);
    if !stop_ids.is_empty() {
        std::thread::spawn(move || {
            for id in stop_ids {
                crate::mcp::stop_server(&id);
            }
        });
    }

    let view = ai.to_view();
    app.emit("ai-settings-changed", &view)
        .map_err(|e| e.to_string())?;
    Ok(view)
}

/// v0.7 F51: 단축키 변경이 없는 AI 설정 갱신(팩 가져오기 등)을 검증·저장·이벤트 발행까지 한 번에 처리한다.
/// 단축키·MCP 서버 구성은 바꾸지 않는 호출 전용이며, 디스크 저장 실패 시 메모리 상태를 바꾸지 않는다.
pub(crate) fn persist_ai_settings_direct(
    app: &AppHandle,
    state: &SettingsState,
    next: AiSettings,
) -> Result<AiSettingsView, String> {
    let previous = state.ai_settings();
    let next = next.normalized();
    validate_ai_settings(&previous, &next, &state.spotlight_shortcut())?;
    write_store(app, AI_STORE_KEY, &next.to_stored()?)?;
    *state.ai.lock().unwrap_or_else(|e| e.into_inner()) = next.clone();
    let view = next.to_view();
    app.emit("ai-settings-changed", &view).map_err(|e| e.to_string())?;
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
    // N2: 오류 상세를 현재 UI 언어로 현지화
    let result = save_todos_impl(&app, &state, entitlement.is_pro(), todos);
    crate::error_i18n::localize_result(&app, result)
}

fn save_todos_impl(
    app: &AppHandle,
    state: &SettingsState,
    is_pro: bool,
    todos: Vec<TodoItem>,
) -> Result<Vec<TodoItem>, String> {
    if !is_pro {
        return Err("E10:PRO_REQUIRED".into());
    }
    let normalized = validate_and_normalize_todos(todos)?;
    let newly_done = {
        let mut guard = state.todos.lock().unwrap_or_else(|e| e.into_inner());
        let delta = count_newly_completed_todos(&guard, &normalized);
        *guard = normalized.clone();
        delta
    };
    write_store(app, TODOS_STORE_KEY, &normalized)?;
    if newly_done > 0 {
        update_usage_stats(app, state, |stats| {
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
    let result = set_language_impl(&app, &state, language);
    // N2: 오류 상세를 변경 후 UI 언어로 현지화
    crate::error_i18n::localize_result(&app, result)
}

fn set_language_impl(
    app: &AppHandle,
    state: &SettingsState,
    language: String,
) -> Result<LanguageInfo, String> {
    let normalized = normalize_language(&language);
    *state.language.lock().unwrap_or_else(|e| e.into_inner()) = normalized.clone();
    write_store(app, LANGUAGE_STORE_KEY, &normalized)?;
    let info = state.language_info();

    if let Some(window) = app.get_webview_window("settings") {
        let title = if info.resolved == "ko" {
            "Wobble 설정"
        } else {
            "Wobble Settings"
        };
        let _ = window.set_title(title);
    }
    tray::refresh_menu(app);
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
                category: String::new(),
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
            category: String::new(),
        };
        assert!(validate_custom_skills(&vec![valid_skill.clone(); 12]).is_ok());

        // v0.7: 12개 초과 거부 (V27 → F51)
        let err_max = validate_custom_skills(&vec![valid_skill.clone(); 13]).unwrap_err();
        assert!(err_max.starts_with("E19:"));

        // 빈 라벨 / 20자 초과 라벨 거부
        let empty_label = CustomSkill {
            id: "s2".into(),
            label: "   ".into(),
            prompt: "ok".into(),
            category: String::new(),
        };
        assert!(validate_custom_skills(&[empty_label]).unwrap_err().starts_with("E19:"));

        let long_label = CustomSkill {
            id: "s3".into(),
            label: "가".repeat(21),
            prompt: "ok".into(),
            category: String::new(),
        };
        assert!(validate_custom_skills(&[long_label]).unwrap_err().starts_with("E19:"));

        // 500자 초과 프롬프트 거부
        let long_prompt = CustomSkill {
            id: "s4".into(),
            label: "테스트".into(),
            prompt: "a".repeat(2_001),
            category: String::new(),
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

    #[test]
    fn five_shortcuts_conflict_escape_and_win_blocked_v38() {
        let five = ["Ctrl+Alt+F", "Ctrl+Alt+A", "Ctrl+Shift+G", "Ctrl+Alt+Q", "Ctrl+Alt+V"];
        assert!(check_shortcut_conflicts(&five).is_ok());
        // voice가 다른 4종과 겹치면 E19 (대소문자·순서 무시)
        assert_eq!(
            check_shortcut_conflicts(&["Ctrl+Alt+F", "Ctrl+Alt+A", "Ctrl+Shift+G", "Ctrl+Alt+Q", "alt+ctrl+q"]).unwrap_err(),
            "E19:SHORTCUT_CONFLICT"
        );
        for reserved in ["Esc", "escape", "Win+V", "Super+Shift+V"] {
            assert_eq!(
                check_shortcut_conflicts(&["Ctrl+Alt+F", "", "", "", reserved]).unwrap_err(),
                "E19:SHORTCUT_RESERVED"
            );
        }
        // validate_ai_settings도 voice_shortcut을 5번째로 검사
        let mut next = AiSettings::default();
        next.voice.voice_shortcut = "Ctrl+Alt+A".into();
        assert_eq!(
            validate_ai_settings(&AiSettings::default(), &next, "Ctrl+Alt+F").unwrap_err(),
            "E19:SHORTCUT_CONFLICT"
        );
        next.voice.voice_shortcut = "Ctrl+Alt+F".into();
        assert_eq!(
            validate_ai_settings(&AiSettings::default(), &next, "ctrl+alt+f").unwrap_err(),
            "E19:SHORTCUT_CONFLICT"
        );
        // normalized()는 예약 음성 단축키를 해제("")로 보정
        let mut v = AiSettings::default();
        v.voice.voice_shortcut = "Win+H".into();
        assert_eq!(v.normalized().voice.voice_shortcut, "");
    }

    #[test]
    fn stt_url_and_voice_normalization_v38() {
        let mut next = AiSettings::default();
        next.voice.stt_provider = "custom_endpoint".into();
        next.voice.stt_base_url = "http://stt.example.com/v1".into();
        assert_eq!(
            validate_ai_settings(&AiSettings::default(), &next, "Ctrl+Alt+F").unwrap_err(),
            "E21:INVALID_ENDPOINT_URL"
        );
        next.voice.stt_provider = "local_whisper".into();
        next.voice.stt_base_url = "http://127.0.0.1:8000/v1".into();
        assert!(validate_ai_settings(&AiSettings::default(), &next, "Ctrl+Alt+F").is_ok());
        // tts_rate 0.7..=1.5 클램프·잘못된 프로바이더/언어 기본값 보정
        let mut v = AiSettings::default();
        v.voice.tts_rate = 3.0;
        v.voice.stt_provider = "bogus".into();
        v.voice.stt_lang = "jp".into();
        let n = v.normalized();
        assert_eq!(n.voice.tts_rate, 1.5);
        assert_eq!(n.voice.stt_provider, "active_openai");
        assert_eq!(n.voice.stt_lang, "auto");
        let mut low = AiSettings::default();
        low.voice.tts_rate = f32::NAN;
        assert_eq!(low.normalized().voice.tts_rate, 1.0);
        // 커스텀 STT 키: 뷰·Debug에 평문 없음 (V26)
        let mut k = AiSettings::default();
        k.voice.stt_api_key = "stt-secret-key-123456".into();
        let view = k.to_view();
        assert!(view.voice.has_stt_api_key);
        assert_eq!(view.voice.stt_api_key_masked, "stt••••3456");
        assert!(!serde_json::to_string(&view).unwrap().contains("stt-secret-key-123456"));
        assert!(!format!("{k:?}").contains("stt-secret-key-123456"));
        let input = VoiceSettingsUpdateInput { stt_api_key_update: Some("new-secret-999999".into()), ..Default::default() };
        assert!(!format!("{input:?}").contains("new-secret-999999"));
    }

    #[test]
    fn merge_none_preserves_v06_fields_and_dpapi_secrets_v37() {
        let mut prev = AiSettings::default();
        prev.mcp_servers = vec![StoredMcpServerConfig {
            id: "mcp_1".into(),
            name: "fs".into(),
            enabled: true,
            command: "node".into(),
            env: vec![StoredMcpEnvVar { key: "TOKEN".into(), is_secret: true, value: "tok-secret-12345".into() }],
            ..Default::default()
        }];
        prev.voice.stt_api_key = "stt-key-abcdef".into();
        prev.ax_workflows = vec![wf("w1", 2)];
        // v0.6 필드를 생략(None)한 저장은 기존 값을 그대로 보존 (데이터 소실 방지)
        let merged = merge_ai_update(&prev, AiSettingsUpdateInput::default()).normalized();
        // v0.7: 정규화로 transport 기본값("stdio")만 채워지고 나머지는 그대로 보존
        assert_eq!(merged.mcp_servers, prev.clone().normalized().mcp_servers);
        assert_eq!(merged.mcp_servers[0].transport, "stdio");
        assert_eq!(merged.voice.stt_api_key, "stt-key-abcdef");
        assert_eq!(merged.ax_workflows, prev.ax_workflows);
        // 음성 입력에서 키 미입력 → 기존 키 유지, clear → 삭제
        let keep = merge_ai_update(&prev, AiSettingsUpdateInput { voice: Some(VoiceSettingsUpdateInput::default()), ..Default::default() });
        assert_eq!(keep.voice.stt_api_key, "stt-key-abcdef");
        let clear = merge_ai_update(&prev, AiSettingsUpdateInput { voice: Some(VoiceSettingsUpdateInput { clear_stt_api_key: true, ..Default::default() }), ..Default::default() });
        assert_eq!(clear.voice.stt_api_key, "");
        // 디스크 저장본은 시크릿 환경변수·STT 키만 "dpapi:" 암호화
        #[cfg(target_os = "windows")]
        {
            let stored = merged.to_stored().unwrap();
            assert!(stored.mcp_servers[0].env[0].value.starts_with("dpapi:"));
            assert!(stored.voice.stt_api_key.starts_with("dpapi:"));
            let json = serde_json::to_string(&stored).unwrap();
            assert!(!json.contains("tok-secret-12345") && !json.contains("stt-key-abcdef"));
            let (plain, _) = dpapi::unprotect_or_legacy(&stored.mcp_servers[0].env[0].value).unwrap();
            assert_eq!(plain, "tok-secret-12345");
        }
        // UI 뷰는 마스킹만 노출
        let view = merged.to_view();
        assert_eq!(view.mcp_servers[0].env[0].value_display, "tok••••2345");
        assert!(!serde_json::to_string(&view).unwrap().contains("tok-secret-12345"));
    }

    fn mcp(id: &str) -> StoredMcpServerConfig {
        StoredMcpServerConfig { id: id.into(), name: format!("srv {id}"), enabled: true, command: "node".into(), ..Default::default() }
    }

    #[test]
    fn mcp_free_pro_limits_and_non_destructive_v30_v37() {
        assert_eq!((mcp_server_limit(false), mcp_server_limit(true)), (1, 3));
        assert_eq!((mcp_max_rounds(false), mcp_max_rounds(true)), (1, 5));
        assert_eq!((mcp_remote_server_limit(false), mcp_remote_server_limit(true)), (0, 2));
        let empty = AiSettings::default();
        let one = AiSettings { mcp_servers: vec![mcp("a")], ..Default::default() };
        let two = AiSettings { mcp_servers: vec![mcp("a"), mcp("b")], ..Default::default() };
        // Free: 1개는 허용, 2번째 추가는 E10
        assert!(check_ai_pro_write(&empty, &one, false).is_ok());
        assert_eq!(check_ai_pro_write(&one, &two, false).unwrap_err(), "E10:PRO_REQUIRED");
        assert!(check_ai_pro_write(&one, &two, true).is_ok());
        // Pro 시절 2개를 그대로 두거나 줄이는 비Pro 저장은 허용 (V30)
        assert!(check_ai_pro_write(&two, &two, false).is_ok());
        assert!(check_ai_pro_write(&two, &one, false).is_ok());
        // v0.7: 로컬 stdio 4개 초과·빈 이름/명령·인자 17개는 E26
        let four = AiSettings { mcp_servers: vec![mcp("a"), mcp("b"), mcp("c"), mcp("d")], ..Default::default() };
        assert_eq!(validate_ai_settings(&empty, &four, "Ctrl+Alt+F").unwrap_err(), "E26:MCP_SERVERS_MAX");
        let mut bad = mcp("x");
        bad.name = String::new();
        assert!(validate_mcp_server(&bad).unwrap_err().starts_with("E26:"));
        let mut many = mcp("y");
        many.args = vec!["a".into(); MAX_MCP_ARGS + 1];
        assert!(validate_mcp_server(&many).is_err());
        let mut long_cmd = mcp("z");
        long_cmd.command = "c".repeat(MAX_MCP_COMMAND_CHARS + 1);
        assert!(validate_mcp_server(&long_cmd).is_err());
        // ID 누락·중복은 normalized()가 보정
        let dup = AiSettings { mcp_servers: vec![mcp(""), mcp("mcp_1"), mcp("mcp_1")], ..Default::default() }.normalized();
        let ids: Vec<_> = dup.mcp_servers.iter().map(|s| s.id.clone()).collect();
        assert_eq!(ids.len(), 3);
        assert!(ids[0] != ids[1] && ids[1] != ids[2] && ids[0] != ids[2]);
        // 음성 단축키·응답 자동 읽기는 Pro 전용
        let mut vs = AiSettings::default();
        vs.voice.voice_shortcut = "Ctrl+Alt+V".into();
        assert_eq!(check_ai_pro_write(&empty, &vs, false).unwrap_err(), "E10:PRO_REQUIRED");
        assert!(check_ai_pro_write(&vs, &vs, false).is_ok());
        assert_eq!(effective_voice_shortcut(&vs, false), "");
        assert_eq!(effective_voice_shortcut(&vs, true), "Ctrl+Alt+V");
        let mut auto = AiSettings::default();
        auto.voice.tts_auto_read = true;
        assert_eq!(check_ai_pro_write(&empty, &auto, false).unwrap_err(), "E10:PRO_REQUIRED");
    }

    fn wf(id: &str, steps: usize) -> AxWorkflow {
        AxWorkflow {
            id: id.into(),
            name: "요약 후 저장".into(),
            description: "설명".into(),
            steps: (0..steps)
                .map(|i| {
                    if i == 0 {
                        AxWorkflowStep { kind: "ai_prompt".into(), label: "요약".into(), prompt_template: Some("요약: {{input}}".into()), ..Default::default() }
                    } else {
                        AxWorkflowStep { kind: "save_note".into(), label: "저장".into(), ..Default::default() }
                    }
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn ax_workflow_validation_and_pro_gating_v39() {
        assert!(validate_ax_workflows(&[wf("a", 2), wf("b", 3)]).is_ok());
        assert_eq!(validate_ax_workflows(&[wf("a", 1)]).unwrap_err(), "E29:INVALID_WORKFLOW");
        // v0.7 F51: 2..=5단계, 최대 12개
        assert!(validate_ax_workflows(&[wf("a", 5)]).is_ok());
        assert_eq!(validate_ax_workflows(&[wf("a", 6)]).unwrap_err(), "E29:INVALID_WORKFLOW");
        let thirteen: Vec<AxWorkflow> = (0..13).map(|i| wf(&format!("w{i}"), 2)).collect();
        assert_eq!(validate_ax_workflows(&thirteen).unwrap_err(), "E29:WORKFLOWS_MAX_12");
        let mut bad_kind = wf("a", 2);
        bad_kind.steps[1].kind = "run_shell".into();
        assert_eq!(validate_ax_workflows(&[bad_kind]).unwrap_err(), "E29:INVALID_WORKFLOW");
        let mut long_prompt = wf("a", 2);
        long_prompt.steps[0].prompt_template = Some("가".repeat(2_001));
        assert!(validate_ax_workflows(&[long_prompt]).is_err());
        let mut ok_prompt = wf("a", 2);
        ok_prompt.steps[0].prompt_template = Some("가".repeat(2_000));
        assert!(validate_ax_workflows(&[ok_prompt]).is_ok());
        let mut empty_prompt = wf("a", 2);
        empty_prompt.steps[0].prompt_template = None;
        assert!(validate_ax_workflows(&[empty_prompt]).is_err());
        let mut no_name = wf("a", 2);
        no_name.name = "  ".into();
        assert!(validate_ax_workflows(&[no_name]).is_err());
        assert!(validate_ax_workflows(&[wf("same", 2), wf("same", 3)]).is_err());
        // validate_ai_settings 경유 E29
        let next = AiSettings { ax_workflows: vec![wf("a", 1)], ..Default::default() };
        assert_eq!(validate_ai_settings(&AiSettings::default(), &next, "Ctrl+Alt+F").unwrap_err(), "E29:INVALID_WORKFLOW");
        // 비Pro: 커스텀 추가는 E10, 기존 값 유지·전체 삭제는 허용 (V30)
        let prev = AiSettings::default();
        let with = AiSettings { ax_workflows: vec![wf("a", 2)], ..Default::default() };
        assert_eq!(check_ai_pro_write(&prev, &with, false).unwrap_err(), "E10:PRO_REQUIRED");
        assert!(check_ai_pro_write(&with, &with, false).is_ok());
        assert!(check_ai_pro_write(&with, &prev, false).is_ok());
        assert!(check_ai_pro_write(&prev, &with, true).is_ok());
    }

    #[test]
    fn shortcut_rollback_when_persist_fails_n5() {
        use std::cell::RefCell;
        let calls: RefCell<Vec<(ShortcutSlot, String)>> = RefCell::new(Vec::new());
        let prev = ["Ctrl+Alt+A", "Ctrl+Shift+G", "Ctrl+Alt+Q", ""];
        let next = ["Ctrl+Alt+B", "Ctrl+Shift+G", "Ctrl+Alt+W", "Ctrl+Alt+V"];
        // 저장 실패 → 변경 성공한 슬롯(bubble·quick·voice)만 이전 값으로 재등록 후 오류 반환
        let err = apply_shortcuts_then_persist(
            prev,
            next,
            |slot, v| {
                calls.borrow_mut().push((slot, v.to_string()));
                Ok(())
            },
            |_| Err("disk full".to_string()),
        )
        .unwrap_err();
        assert_eq!(err, "disk full");
        assert_eq!(
            *calls.borrow(),
            vec![
                (ShortcutSlot::Bubble, "Ctrl+Alt+B".to_string()),
                (ShortcutSlot::QuickClipboard, "Ctrl+Alt+W".to_string()),
                (ShortcutSlot::Voice, "Ctrl+Alt+V".to_string()),
                (ShortcutSlot::Bubble, "Ctrl+Alt+A".to_string()),
                (ShortcutSlot::QuickClipboard, "Ctrl+Alt+Q".to_string()),
                (ShortcutSlot::Voice, String::new()),
            ]
        );
        // 등록 실패 슬롯은 즉시 이전 값으로 복구되고, 저장 성공 시 최종 값이 반환된다
        calls.borrow_mut().clear();
        let persisted: RefCell<Option<[String; 4]>> = RefCell::new(None);
        let finals = apply_shortcuts_then_persist(
            prev,
            next,
            |slot, v| {
                calls.borrow_mut().push((slot, v.to_string()));
                if slot == ShortcutSlot::QuickClipboard && v == "Ctrl+Alt+W" {
                    Err("in use".into())
                } else {
                    Ok(())
                }
            },
            |f| {
                *persisted.borrow_mut() = Some(f.clone());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(finals, ["Ctrl+Alt+B", "Ctrl+Shift+G", "Ctrl+Alt+Q", "Ctrl+Alt+V"].map(String::from));
        assert_eq!(persisted.borrow().clone().unwrap(), finals);
        assert!(calls.borrow().contains(&(ShortcutSlot::QuickClipboard, "Ctrl+Alt+Q".to_string())));
        // 변경 없음 → 등록 호출 없음
        calls.borrow_mut().clear();
        apply_shortcuts_then_persist(prev, prev, |s, v| {
            calls.borrow_mut().push((s, v.to_string()));
            Ok(())
        }, |_| Ok(()))
        .unwrap();
        assert!(calls.borrow().is_empty());
    }
}
