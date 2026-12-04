use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_store::StoreExt;

use crate::images;
use crate::shake::ShakeConfig;
use crate::spotlight;

const STORE_FILE: &str = "settings.json";
const STORE_KEY: &str = "settings";
const PET_STORE_KEY: &str = "pet";
const FIRST_RUN_KEY: &str = "first_run_done";
const CURSOR_SHAPES: [&str; 4] = ["ring", "target", "crosshair", "arrow"];
const CURSOR_MODES: [&str; 3] = ["shape", "emoji", "image"];
#[allow(dead_code)]
const EMOJI_STYLES: [&str; 2] = ["single", "cycle"];
const CHARACTER_ORDERS: [&str; 2] = ["sequence", "random"];
const CHARACTER_CYCLES: [&str; 2] = ["shake", "timer"];
const PET_KINDS: [&str; 7] = ["cat", "dog", "rabbit", "bear", "fox", "panda", "image"];
const HOTSPOTS: [&str; 2] = ["center", "top-left"];
const REAL_CURSORS: [&str; 2] = ["hide", "show"];
const TOGGLES: [&str; 2] = ["on", "off"];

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
    /// 이모지 표시 방식 (single 하나 고정 | cycle 캐릭터 순환)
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
    /// 클릭 물결 색상 (#rrggbb)
    pub ripple_color: String,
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
        }
    }
}

impl AppSettings {
    /// 허용 범위를 벗어난 값을 기본값 또는 경계값으로 보정한다.
    fn normalized(mut self) -> Self {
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
        // v0.1에서는 캐릭터 순환을 숨기므로 기존 "cycle"·"character" 저장값도 항상 "single"로 고정
        self.emoji_style = defaults.emoji_style;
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
        let shortcut = self.spotlight_shortcut.trim().to_string();
        self.spotlight_shortcut = if shortcut.is_empty() {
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
}

/// 데스크톱 펫 설정값 (커서 설정과 별도 키로 저장, 트레이 ↔ Rust ↔ 펫 창 공유)
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PetSettings {
    /// 펫 표시 여부
    pub pet_enabled: bool,
    /// 캐릭터 종류 (cat | dog | rabbit | bear | fox | panda)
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
        self.pet_size = self.pet_size.clamp(48, 160);
        self.pet_speed = self.pet_speed.clamp(1, 10);
        self
    }
}

/// 전역 설정 상태 (Tauri managed state)
pub struct SettingsState {
    settings: Mutex<AppSettings>,
    pet: Mutex<PetSettings>,
}

impl SettingsState {
    pub fn new(settings: AppSettings, pet: PetSettings) -> Self {
        Self {
            settings: Mutex::new(settings),
            pet: Mutex::new(pet),
        }
    }

    /// 흔들기 판별 기준과 강조 유지 시간을 반환한다.
    pub fn shake_params(&self) -> (ShakeConfig, Duration) {
        let settings = self.settings.lock().unwrap();
        (
            ShakeConfig::from_sensitivity(settings.sensitivity),
            Duration::from_millis(settings.hold_ms),
        )
    }

    /// 흔들기 강조 중 실제 커서를 숨길지 여부를 반환한다.
    pub fn hides_real_cursor(&self) -> bool {
        self.settings.lock().unwrap().real_cursor == "hide"
    }

    /// 현재 커서 설정을 반환한다.
    pub fn current(&self) -> AppSettings {
        self.settings.lock().unwrap().clone()
    }

    /// 클릭 물결 효과 사용 여부를 반환한다.
    pub fn ripple_enabled(&self) -> bool {
        self.settings.lock().unwrap().click_ripple == "on"
    }

    /// 스포트라이트 단축키를 반환한다.
    pub fn spotlight_shortcut(&self) -> String {
        self.settings.lock().unwrap().spotlight_shortcut.clone()
    }

    /// 현재 펫 설정을 반환한다.
    pub fn pet_settings(&self) -> PetSettings {
        self.pet.lock().unwrap().clone()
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

/// 저장된 설정을 불러온다. 저장값이 없거나 읽기에 실패하면 기본값을 사용한다.
pub fn load(app: &AppHandle) -> AppSettings {
    read_store::<AppSettings>(app, STORE_KEY).normalized()
}

/// 저장된 펫 설정을 불러온다. 저장값이 없거나 읽기에 실패하면 기본값을 사용한다.
pub fn load_pet(app: &AppHandle) -> PetSettings {
    read_store::<PetSettings>(app, PET_STORE_KEY).normalized()
}

/// 현재 설정 조회
#[tauri::command]
pub fn get_settings(state: State<'_, SettingsState>) -> AppSettings {
    state.current()
}

/// 설정 저장 후 모든 창에 settings-changed 이벤트 전송
#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    state: State<'_, SettingsState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    apply_settings(&app, &state, settings)
}

/// 커서 설정을 보정해 상태·저장소에 반영하고 변경 이벤트를 보낸다. (커맨드·프리셋 공통)
/// 단축키가 바뀌었거나 아직 등록되지 않은 상태면 다시 등록하고, 등록에 실패하면 이전 단축키를 유지한다.
pub fn apply_settings(
    app: &AppHandle,
    state: &SettingsState,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let mut settings = settings.normalized();
    let previous = state.spotlight_shortcut();
    if !spotlight::is_registered(&settings.spotlight_shortcut)
        && spotlight::register(app, &settings.spotlight_shortcut).is_err()
    {
        let _ = spotlight::register(app, &previous);
        settings.spotlight_shortcut = previous;
    }
    *state.settings.lock().unwrap() = settings.clone();
    write_store(app, STORE_KEY, &settings)?;

    app.emit("settings-changed", &settings)
        .map_err(|e| e.to_string())?;
    Ok(settings)
}

/// 현재 펫 설정 조회
#[tauri::command]
pub fn get_pet_settings(state: State<'_, SettingsState>) -> PetSettings {
    state.pet_settings()
}

/// 펫 설정 저장 후 모든 창에 pet-settings-changed 이벤트 전송
#[tauri::command]
pub fn save_pet_settings(
    app: AppHandle,
    state: State<'_, SettingsState>,
    pet: PetSettings,
) -> Result<PetSettings, String> {
    store_pet(&app, &state, pet)
}

/// 펫 표시 여부만 변경한다. (트레이 메뉴에서 호출)
pub fn set_pet_enabled(app: &AppHandle, enabled: bool) -> Result<PetSettings, String> {
    let state = app.state::<SettingsState>();
    let pet = PetSettings {
        pet_enabled: enabled,
        ..state.pet_settings()
    };
    store_pet(app, &state, pet)
}

/// 펫 설정을 보정해 상태·저장소에 반영하고 변경 이벤트를 보낸다. (커맨드·트레이 공통)
fn store_pet(
    app: &AppHandle,
    state: &SettingsState,
    pet: PetSettings,
) -> Result<PetSettings, String> {
    let pet = pet.normalized();
    *state.pet.lock().unwrap() = pet.clone();
    write_store(app, PET_STORE_KEY, &pet)?;

    app.emit("pet-settings-changed", &pet)
        .map_err(|e| e.to_string())?;
    Ok(pet)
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
            emoji_style: "cycle".into(),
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
    }

    #[test]
    fn app_settings_preserves_emoji_when_forcing_single_and_validates_length() {
        let cycled = AppSettings {
            cursor_mode: "emoji".into(),
            emoji_style: "cycle".into(),
            emoji: " 🦄 ".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(cycled.emoji_style, "single");
        assert_eq!(cycled.emoji, "🦄");

        let legacy_char = AppSettings {
            cursor_mode: "character".into(),
            emoji: "🐱".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(legacy_char.cursor_mode, "emoji");
        assert_eq!(legacy_char.emoji_style, "single");
        assert_eq!(legacy_char.emoji, "🐱");

        let too_long = AppSettings {
            emoji: "🐶".repeat(17),
            ..Default::default()
        }
        .normalized();
        assert_eq!(too_long.emoji, "🐶");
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
        };
        let norm = dirty.normalized();
        assert_eq!(norm.pet_kind, "cat");
        assert_eq!(norm.pet_color, "#f4a259");
        assert_eq!(norm.pet_size, 160);
        assert_eq!(norm.pet_speed, 1);
        assert_eq!(norm.pet_image_file, "");

        let valid = PetSettings {
            pet_kind: "image".into(),
            pet_color: "#7a5230".into(),
            pet_size: 48,
            pet_speed: 10,
            pet_image_file: "pet-123.png".into(),
            ..Default::default()
        }
        .normalized();
        assert_eq!(valid.pet_kind, "image");
        assert_eq!(valid.pet_color, "#7a5230");
        assert_eq!(valid.pet_image_file, "pet-123.png");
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
}
