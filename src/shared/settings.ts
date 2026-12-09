import { invoke } from "@tauri-apps/api/core";
import type { PetAccessory } from "./animals";
import { formatmin, formatsec } from "./i18n";

/** 펫 동물 종류 */
export type PetKind = "cat" | "dog" | "rabbit" | "bear" | "fox" | "panda";

export type { PetAccessory };

/** 클릭 물결 지원 버튼 */
export type RippleButton = "left" | "right" | "middle";

/** 언어 설정값 */
export type LanguageSetting = "auto" | "ko" | "en";

/** 언어 상태 (설정 창 ↔ Rust 공유) */
export interface LanguageInfo {
  setting: LanguageSetting;
  resolved: "ko" | "en";
}

/** 라이선스/체험 플랜 구분 */
export type PlanKind = "free" | "trial" | "expired" | "pro";

/** 엔타이틀먼트 상태 정보 (Rust EntitlementInfo와 동일 구조) */
export interface EntitlementInfo {
  plan: PlanKind;
  is_pro: boolean;
  trial_days_left: number;
  trial_started_at: number;
  license_id_masked: string;
  license_key_masked: string;
  seats: number;
  store_edition: boolean;
  /** 라이선스 기능 활성 여부 (false이면 라이선스 UI 숨김, 전체 기능 개방) */
  licensing_enabled: boolean;
}

/** 앱 설정값 (Rust AppSettings와 동일 구조) */
export interface AppSettings {
  cursor_mode: "shape" | "emoji" | "image";
  cursor_shape: "ring" | "target" | "crosshair" | "arrow";
  cursor_size: number;
  fill_color: string;
  fill_opacity: number;
  stroke_color: string;
  stroke_width: number;
  emoji_style: "single" | "cycle";
  emoji: string;
  image_file: string;
  character_order: "sequence" | "random";
  character_cycle: "shake" | "timer";
  character_interval_ms: number;
  hotspot: "center" | "top-left";
  sensitivity: number;
  hold_ms: number;
  real_cursor: "hide" | "show";
  spotlight_shortcut: string;
  spotlight_radius: number;
  spotlight_dim: number;
  click_ripple: "on" | "off";
  ripple_color: string;
  ripple_buttons: RippleButton[];
  ripple_right_color: string;
  ripple_middle_color: string;
}

/** 데스크톱 펫 설정값 (Rust PetSettings와 동일 구조, 커서 설정과 별도 저장) */
export interface PetSettings {
  pet_enabled: boolean;
  pet_kind: PetKind | "image";
  pet_color: string;
  pet_size: number;
  pet_speed: number;
  pet_follow_shake: boolean;
  pet_image_file: string;
  pet_hide_fullscreen: boolean;
  pet_accessory: PetAccessory;
  pomodoro_work_min: number;
  pomodoro_break_min: number;
  wellness_interval_min: number;
}

/** 데스크톱 펫 기본 설정값 */
export const DEFAULT_PET: PetSettings = {
  pet_enabled: false,
  pet_kind: "cat",
  pet_color: "#f4a259",
  pet_size: 96,
  pet_speed: 5,
  pet_follow_shake: true,
  pet_image_file: "",
  pet_hide_fullscreen: true,
  pet_accessory: "none",
  pomodoro_work_min: 25,
  pomodoro_break_min: 5,
  wellness_interval_min: 0,
};

/** AI 프로바이더 종류 */
export type AiProvider = "gemini" | "openai" | "claude" | "ollama";

/** AI 펫 전문 역할 종류 */
export type AiRole = "general" | "dev" | "writer" | "tutor" | "coach";

/** 사용자 정의 커스텀 퀵 스킬 항목 */
export interface CustomSkill {
  id: string;
  label: string;
  prompt: string;
}

/** 다턴 대화 턴 단위 (Rust ChatTurn과 동일 구조) */
export interface ChatTurn {
  role: "user" | "assistant";
  content: string;
}

/** 오늘의 할 일 항목 (Rust TodoItem과 동일 구조) */
export interface TodoItem {
  id: string;
  text: string;
  done: boolean;
  created_at: number;
}

/** 로컬 가치 카운터 (Rust UsageStats와 동일 구조) */
export interface UsageStats {
  ai_help_count: number;
  pomodoro_sessions: number;
  completed_todos: number;
}

/** AI 펫 어시스턴트 설정값 (Rust AiSettings와 동일 구조) */
export interface AiSettings {
  provider: AiProvider;
  api_key: string;
  model: string;
  base_url: string;
  bubble_shortcut: string;
  ghost_shortcut: string;
  ghost_opacity: number;
  note_file_path: string;
  webhook_url: string;
  daily_briefing_time: string;
  ai_role: AiRole | string;
  custom_skills: CustomSkill[];
}

/** AI 펫 어시스턴트 기본 설정값 */
export const DEFAULT_AI: AiSettings = {
  provider: "gemini",
  api_key: "",
  model: "",
  base_url: "http://localhost:11434",
  bubble_shortcut: "Ctrl+Alt+A",
  ghost_shortcut: "Ctrl+Shift+G",
  ghost_opacity: 36,
  note_file_path: "",
  webhook_url: "",
  daily_briefing_time: "",
  ai_role: "general",
  custom_skills: [],
};

/** AI 응답 페이로드 (Rust AiResponse와 동일 구조) */
export interface AiResponse {
  text: string;
  provider: string;
  model: string;
  target_title: string | null;
}

/** 사용 가능한 AI 모델 항목 (Rust AiModelOption과 동일 구조) */
export interface AiModelOption {
  id: string;
  label: string;
}

/** 포모도로 타이머 스냅샷 (Rust PomodoroSnapshot와 동일 구조) */
export interface PomodoroSnapshot {
  phase: "idle" | "focus" | "break";
  running: boolean;
  remaining_secs: number;
  total_secs: number;
  completed_sessions: number;
}

/** 화면 캡처 결과 (Rust CaptureResult와 동일 구조) */
export interface CaptureResult {
  base64_png: string;
  width: number;
  height: number;
  target_title: string;
}

/** 캡처 가능한 창·모니터 대상 정보 (Rust CaptureTarget과 동일 구조) */
export interface CaptureTarget {
  id: string;
  kind: "monitor" | "window" | string;
  title: string;
  hwnd: number;
  x: number;
  y: number;
  width: number;
  height: number;
}

/** AI 펫 액션 모드 */
export type PetAiMode =
  | "screen_analyze"
  | "translate"
  | "summarize"
  | "explain_error"
  | "polish"
  | "organize"
  | "pomodoro_coach"
  | "chat";

/** AI 펫 질문 요청 파라미터 */
export interface AskPetAiParams {
  mode: PetAiMode | string;
  prompt?: string;
  include_screen?: boolean;
  include_notes?: boolean;
  note_profile?: string;
  use_clipboard?: boolean;
  imageBase64?: string;
  targetTitle?: string;
  history?: ChatTurn[];
  ai_role?: AiRole | string;
  custom_prompt?: string;
}

/** 앱 아이콘 종류 (Rust app_icon::ICONS와 동일) */
export type AppIcon = "n2" | "n2a" | "n2b" | "n2c";

/** 현재 저장된 커서 설정 조회 (설정 창 편집용) */
export function getsettings(): Promise<AppSettings> {
  return invoke("get_settings");
}

/** 현재 엔타이틀먼트가 반영된 런타임 커서 설정 조회 (오버레이·물결 창용) */
export function getruntimesettings(): Promise<AppSettings> {
  return invoke("get_runtime_settings");
}

/** 설정 저장 (Rust가 보정한 최종값 반환) */
export function savesettings(settings: AppSettings): Promise<AppSettings> {
  return invoke("save_settings", { settings });
}

/** 현재 저장된 펫 설정 조회 (설정 창 편집용) */
export function getpetsettings(): Promise<PetSettings> {
  return invoke("get_pet_settings");
}

/** 현재 엔타이틀먼트가 반영된 런타임 펫 설정 조회 (펫 창용) */
export function getruntimepetsettings(): Promise<PetSettings> {
  return invoke("get_runtime_pet_settings");
}

/** 펫 설정 저장 (Rust가 보정한 최종값 반환) */
export function savepetsettings(pet: PetSettings): Promise<PetSettings> {
  return invoke("save_pet_settings", { pet });
}

/** 커서 이미지 저장 (원본 바이트 전송, 저장된 파일명 반환) */
export function savecursorimage(data: ArrayBuffer, ext: string): Promise<string> {
  return invoke("save_cursor_image", data, { headers: { "x-file-ext": ext } });
}

/** 펫 이미지 저장 (원본 바이트 전송, 저장된 파일명 반환) */
export function savepetimage(data: ArrayBuffer, ext: string): Promise<string> {
  return invoke("save_pet_image", data, { headers: { "x-file-ext": ext } });
}

/** 현재 앱 아이콘 조회 */
export function getappicon(): Promise<AppIcon> {
  return invoke("get_app_icon");
}

/** 앱 아이콘 변경 (트레이·설정 창 아이콘에 즉시 반영) */
export function setappicon(icon_key: AppIcon): Promise<AppIcon> {
  return invoke("set_app_icon", { icon_key });
}

/** 현재 커서 설정을 프리셋 파일(.json)로 내보내기 */
export function exportpreset(path: string): Promise<void> {
  return invoke("export_preset", { path });
}

/** 프리셋 파일을 가져와 적용 (적용된 최종 설정 반환) */
export function importpreset(path: string): Promise<AppSettings> {
  return invoke("import_preset", { path });
}

/** 첫 실행 자동 열기 안내 배너 표시 여부를 1회 조회·소비한다. */
export function takefirstrunbanner(): Promise<boolean> {
  return invoke("take_first_run_banner");
}

/** 현재 표시 언어 설정·해석 언어 조회 */
export function getlanguage(): Promise<LanguageInfo> {
  return invoke("get_language");
}

/** 표시 언어 변경 */
export function setlanguage(language: LanguageSetting): Promise<LanguageInfo> {
  return invoke("set_language", { language });
}

/** 현재 Pro 라이선스·체험 엔타이틀먼트 조회 */
export function getentitlement(): Promise<EntitlementInfo> {
  return invoke("get_entitlement");
}

/** 7일 Pro 무료 체험 시작 */
export function starttrial(): Promise<EntitlementInfo> {
  return invoke("start_trial");
}

/** 오프라인 WOB1 라이선스 키 활성화 */
export function activatelicense(key: string): Promise<EntitlementInfo> {
  return invoke("activate_license", { key });
}

/** 저장된 라이선스 키 해제 */
export function deactivatelicense(): Promise<EntitlementInfo> {
  return invoke("deactivate_license");
}

/** 번들된 서드파티 오픈소스 라이선스 전문 조회 */
export function getthirdpartynotices(): Promise<string> {
  return invoke("get_third_party_notices");
}

/** 현재 저장된 AI 어시스턴트 설정 조회 */
export function getaisettings(): Promise<AiSettings> {
  return invoke("get_ai_settings");
}

/** AI 어시스턴트 설정 저장 */
export function saveaisettings(ai: AiSettings): Promise<AiSettings> {
  return invoke("save_ai_settings", { ai });
}

/** AI 연결 테스트 실행 */
export function testaiconnection(ai?: AiSettings): Promise<string> {
  return invoke("test_ai_connection", { ai });
}

/** 프로바이더에서 사용 가능한 모델 목록 조회 */
export function listaimodels(ai?: AiSettings): Promise<AiModelOption[]> {
  return invoke("list_ai_models", { ai });
}

/** 펫 AI 질문/액션 실행 */
export function askpetai(params: AskPetAiParams): Promise<AiResponse> {
  return invoke("ask_pet_ai", {
    mode: params.mode,
    prompt: params.prompt,
    includeScreen: params.include_screen,
    includeNotes: params.include_notes,
    noteProfile: params.note_profile,
    useClipboard: params.use_clipboard,
    imageBase64: params.imageBase64,
    targetTitle: params.targetTitle,
    history: params.history,
    aiRole: params.ai_role,
    customPrompt: params.custom_prompt,
  });
}

/** 오늘의 할 일 목록 조회 */
export function gettodos(): Promise<TodoItem[]> {
  return invoke("get_todos");
}

/** 오늘의 할 일 목록 저장 */
export function savetodos(todos: TodoItem[]): Promise<TodoItem[]> {
  return invoke("save_todos", { todos });
}

/** 로컬 가치 카운터 조회 */
export function getusagestats(): Promise<UsageStats> {
  return invoke("get_usage_stats");
}

/** 현재 앱 버전 조회 */
export function getappversion(): Promise<string> {
  return invoke("get_app_version");
}

/** 현재 포모도로 타이머 상태 조회 */
export function getpomodorostate(): Promise<PomodoroSnapshot> {
  return invoke("get_pomodoro_state");
}

/** 포모도로 시작 또는 일시정지 해제 */
export function startpomodoro(): Promise<PomodoroSnapshot> {
  return invoke("start_pomodoro");
}

/** 포모도로 일시정지 */
export function pausepomodoro(): Promise<PomodoroSnapshot> {
  return invoke("pause_pomodoro");
}

/** 포모도로 리셋 */
export function resetpomodoro(): Promise<PomodoroSnapshot> {
  return invoke("reset_pomodoro");
}

/** 펫 표정 전환 요청 */
export function setpetmood(mood: string): Promise<void> {
  return invoke("set_pet_mood", { mood });
}

/** AI 말풍선 창 표시 */
export function showpetbubble(): Promise<void> {
  return invoke("show_pet_bubble");
}

/** AI 말풍선 창 숨김 */
export function hidepetbubble(): Promise<void> {
  return invoke("hide_pet_bubble");
}

/** AI 말풍선 창 토글 */
export function togglepetbubble(): Promise<boolean> {
  return invoke("toggle_pet_bubble");
}

/** 클립보드 텍스트 읽기 */
export function getclipboardtext(): Promise<string> {
  return invoke("get_clipboard_text");
}

/** 클립보드 텍스트 쓰기 */
export function setclipboardtext(text: string): Promise<void> {
  return invoke("set_clipboard_text", { text });
}

/** 현재 활성 창 또는 화면 캡처 */
export function capturescreen(): Promise<CaptureResult> {
  return invoke("capture_screen");
}

/** 캡처 가능한 창·모니터 목록 조회 */
export function listcapturetargets(): Promise<CaptureTarget[]> {
  return invoke("list_capture_targets");
}

/** 지정한 창·모니터·영역 캡처 */
export function capturetarget(params: {
  kind: string;
  hwnd?: number;
  x?: number;
  y?: number;
  width?: number;
  height?: number;
}): Promise<CaptureResult> {
  return invoke("capture_target", params);
}

/** 전체 화면 영역 선택 오버레이 열기 */
export function openregionselector(): Promise<void> {
  return invoke("open_region_selector");
}

/** 영역 선택 완료 후 물리 픽셀 좌표로 캡처 실행 */
export function finishregionselection(x: number, y: number, width: number, height: number): Promise<void> {
  return invoke("finish_region_selection", { x, y, width, height });
}

/** 호버 중인 창 선택 완료 후 해당 창(hwnd) 캡처 실행 */
export function finishwindowselection(hwnd: number): Promise<void> {
  return invoke("finish_window_selection", { hwnd });
}

/** 물리 좌표 (x, y)에 위치한 최상단 창 정보 조회 */
export function hittestwindow(x: number, y: number): Promise<CaptureTarget | null> {
  return invoke("hit_test_window", { x, y });
}

/** PNG Base64 이미지를 Canvas로 디코딩해 경량 JPEG Base64(접두사 제외)로 압축한다. 실패 시 원본 반환. */
export function compresspngtojpeg(base64png: string, quality = 0.82): Promise<string> {
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => {
      try {
        const canvas = document.createElement("canvas");
        canvas.width = img.naturalWidth || img.width;
        canvas.height = img.naturalHeight || img.height;
        const ctx = canvas.getContext("2d");
        if (!ctx) {
          resolve(base64png);
          return;
        }
        ctx.fillStyle = "#ffffff";
        ctx.fillRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(img, 0, 0);
        const dataurl = canvas.toDataURL("image/jpeg", quality);
        const prefix = "data:image/jpeg;base64,";
        if (dataurl.startsWith(prefix)) {
          resolve(dataurl.slice(prefix.length));
        } else {
          resolve(base64png);
        }
      } catch {
        resolve(base64png);
      }
    };
    img.onerror = () => resolve(base64png);
    img.src = base64png.startsWith("data:") ? base64png : `data:image/png;base64,${base64png}`;
  });
}

/** 영역 선택 취소 후 말풍선 창 복귀 */
export function cancelregionselection(): Promise<void> {
  return invoke("cancel_region_selection");
}

/** 최근 노트 항목 */
export interface RecentNoteItem {
  timestamp: string;
  title: string;
  content: string;
}

/** 노트 미리보기 패널 데이터 */
export interface NotePreviewData {
  file_path: string;
  file_name: string;
  exists: boolean;
  recent_notes: RecentNoteItem[];
}

/** AI 말풍선 창 고정(핀) 상태 설정 */
export function setpetbubblepinned(pinned: boolean): Promise<void> {
  return invoke("set_pet_bubble_pinned", { pinned });
}

/** AI 말풍선 기본 논리 크기 설정 (사이드 패널 제외) */
export function setpetbubblesize(
  width: number,
  height: number,
  anchorRightBottom = false,
): Promise<[number, number]> {
  return invoke("set_pet_bubble_size", { width, height, anchorRightBottom });
}

/** 펫 위로 드롭된 파일 페이로드 */
export interface DroppedPetPayload {
  kind: "image" | "text";
  title: string;
  text?: string | null;
  base64_png?: string | null;
}

/** 펫 위로 드롭된 파일 읽기 */
export function readdroppedfileforpet(path: string): Promise<DroppedPetPayload> {
  return invoke("read_dropped_file_for_pet", { path });
}

/** AI 말풍선 노트 사이드 패널 열기/닫기 및 창 너비 확장/복원 */
export function setpetbubblesidepanel(
  open: boolean,
  panelWidth = 320,
): Promise<"right" | "left" | "closed"> {
  return invoke("set_pet_bubble_side_panel", { open, panelWidth });
}

/** 노트 파일 경로 및 최근 노트 목록 조회 */
export function getnotepreviewdata(limit = 8, profile?: string): Promise<NotePreviewData> {
  return invoke("get_note_preview_data", { limit, profile: profile || undefined });
}

/** 노트 파일 또는 노트 폴더를 OS 기본 앱으로 열기 */
export function opennotelocation(openFolder = false, profile?: string): Promise<void> {
  return invoke("open_note_location", { openFolder, profile: profile || undefined });
}

/** AI 응답 Markdown에서 실행 가능한 할 일 목록 추출 */
export function extractactionitems(content: string): Promise<string[]> {
  return invoke("extract_action_items", { content });
}

/** 노트나 브리핑을 설정된 외부 웹훅(Slack / Discord 등)으로 전송 */
export function sendnotetowebhook(params: {
  title?: string;
  content: string;
}): Promise<void> {
  return invoke("send_note_to_webhook", params);
}

/** 고스트 모드(반투명 + 클릭 통과) 상태 조회 */
export function getghostmode(): Promise<boolean> {
  return invoke("get_ghost_mode");
}

/** 고스트 모드(반투명 + 클릭 통과) 설정 */
export function setghostmode(enabled: boolean): Promise<boolean> {
  return invoke("set_ghost_mode", { enabled });
}

/** 고스트 모드 토글 */
export function toggleghostmode(): Promise<boolean> {
  return invoke("toggle_ghost_mode");
}

/** 정리된 AI 응답을 Markdown 노트 파일 끝에 이어쓰기 */
export function appendnotetofile(params: {
  path?: string;
  title?: string;
  content: string;
  profile?: string;
}): Promise<string> {
  return invoke("append_note_to_file", params);
}

/** 커서 효과 일시정지 토글 */
export function togglepause(): Promise<boolean> {
  return invoke("toggle_pause");
}

/** 스포트라이트 토글 */
export function togglespotlight(): Promise<boolean> {
  return invoke("toggle_spotlight");
}

/** 설정 창 열기 */
export function opensettingswindow(): Promise<void> {
  return invoke("open_settings_window");
}

const OUTPUT_FORMATS: Partial<Record<string, (value: number) => string>> = {
  px: (value) => `${value}px`,
  pct: (value) => `${Math.round(value * 100)}%`,
  sec: (value) => formatsec(value),
  min: (value) => formatmin(value),
};

/** 폼 내 output[data-for] 요소의 값을 단위(px·%·초/s·hex)에 맞춰 표시한다. */
export function formatoutputs(form: HTMLFormElement, values: object): void {
  const record = values as Record<string, unknown>;
  form.querySelectorAll<HTMLOutputElement>("output[data-for]").forEach((outputel) => {
    const raw = record[outputel.dataset.for ?? ""];
    const formatter = OUTPUT_FORMATS[outputel.dataset.format ?? ""];
    outputel.textContent = formatter && typeof raw === "number" ? formatter(raw) : String(raw ?? "");
  });
}
