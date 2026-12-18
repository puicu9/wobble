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

/** AI 프로바이더 종류 (v0.5: 5종) */
export type AiProvider = "gemini" | "openai" | "claude" | "ollama" | "openai_compat";

/** 전역 클립보드 AX 단축키 실행 모드 */
export type QuickClipboardAction = "attach" | "summarize" | "translate" | "explain_error";

/** 연결 테스트 및 스트리밍 오류 원인별 진단 코드 */
export type DiagnosisKind =
  | "ok"
  | "ollama_unreachable"
  | "ollama_model_missing"
  | "auth_failed"
  | "proxy_or_tls"
  | "rate_limit"
  | "unknown";

/** AI 펫 전문 역할 종류 */
export type AiRole = "general" | "dev" | "writer" | "tutor" | "coach";

/** 사용자 정의 커스텀 퀵 스킬 항목 */
export interface CustomSkill {
  id: string;
  label: string;
  prompt: string;
  category?: string;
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

/** UI 노출용 프로바이더 설정 (평문 api_key 미포함, V26/V31) */
export interface ProviderConfigView {
  has_api_key: boolean;
  api_key_masked: string;
  model: string;
  base_url: string;
}

/** save_ai_settings / test_ai_connection / list_ai_models 입력용 프로바이더 업데이트 구조체 */
export interface ProviderConfigUpdateInput {
  api_key_update?: string | null;
  clear_api_key?: boolean;
  model: string;
  base_url: string;
}

/** 로컬 MCP 환경변수 UI 조회 뷰 (V26 마스킹) */
export interface McpEnvVarView {
  key: string;
  is_secret: boolean;
  value_display: string;
  has_value: boolean;
}

/** 로컬 MCP 환경변수 저장/테스트 입력 DTO */
export interface McpEnvVarInput {
  key: string;
  is_secret: boolean;
  value_update?: string | null;
  clear_value?: boolean;
}

/** MCP 전송 유형 (F50) */
export type McpTransport = "stdio" | "http";

/** MCP 툴 위험도 (F50) */
export type McpToolRisk = "readonly" | "destructive" | "remote" | "default";

/** 로컬/원격 MCP 서버 설정 UI 조회 뷰 */
export interface McpServerConfigView {
  id: string;
  name: string;
  enabled: boolean;
  transport?: McpTransport;
  command: string;
  args: string[];
  cwd?: string | null;
  env: McpEnvVarView[];
  endpoint_url?: string;
  has_auth_token?: boolean;
  auth_token_masked?: string;
}

/** 로컬/원격 MCP 서버 설정 저장/테스트 입력 DTO */
export interface McpServerConfigInput {
  id: string;
  name: string;
  enabled: boolean;
  transport?: McpTransport;
  command: string;
  args: string[];
  cwd?: string | null;
  env: McpEnvVarInput[];
  endpoint_url?: string;
  auth_token_update?: string | null;
  clear_auth_token?: boolean;
}

/** 비침습 음성 입력(STT) 제공자 */
export type SttProvider = "active_openai" | "local_whisper" | "custom_endpoint";

/** 비침습 음성(STT/TTS) 설정 UI 조회 뷰 */
export interface VoiceSettingsView {
  stt_enabled: boolean;
  stt_provider: SttProvider | string;
  stt_base_url: string;
  stt_model: string;
  stt_lang: "auto" | "ko" | "en" | string;
  stt_auto_send: boolean;
  has_stt_api_key: boolean;
  stt_api_key_masked: string;
  voice_shortcut: string;
  tts_enabled: boolean;
  tts_auto_read: boolean;
  tts_voice: string;
  tts_rate: number;
}

/** 비침습 음성(STT/TTS) 설정 수정 입력 DTO */
export interface VoiceSettingsUpdateInput {
  stt_enabled: boolean;
  stt_provider: SttProvider | string;
  stt_base_url: string;
  stt_model: string;
  stt_lang: "auto" | "ko" | "en" | string;
  stt_auto_send: boolean;
  stt_api_key_update?: string | null;
  clear_stt_api_key?: boolean;
  voice_shortcut: string;
  tts_enabled: boolean;
  tts_auto_read: boolean;
  tts_voice: string;
  tts_rate: number;
}

/** 다단계 AX 워크플로우 단계 유형 (F45, F51) */
export type AxWorkflowStepKind =
  | "ai_prompt"
  | "extract_todos"
  | "save_note"
  | "send_webhook"
  | "copy_clipboard"
  | "knowledge_search"
  | "mcp_tool"
  | "ocr_file";

/** 다단계 AX 워크플로우 단일 단계 (F45, F51) */
export interface AxWorkflowStep {
  kind: AxWorkflowStepKind | string;
  label: string;
  prompt_template?: string | null;
  note_profile?: string | null;
  knowledge_query?: string | null;
  mcp_server_id?: string | null;
  mcp_tool_name?: string | null;
  mcp_args_template?: string | null;
  ocr_file_path?: string | null;
  disabled_by_import?: boolean;
}

/** 다단계 AX 워크플로우 정의 (F45, F51: 2~5단계) */
export interface AxWorkflow {
  id: string;
  name: string;
  description: string;
  steps: AxWorkflowStep[];
  shortcut?: string | null;
  schedule_enabled?: boolean;
  schedule_time?: string | null;
}

/** F47 백그라운드 지식 역색인 상태 */
export type KnowledgeIndexState = "idle" | "indexing" | "paused" | "error";

export interface KnowledgeIndexFailure {
  file_path: string;
  file_name: string;
  reason: string;
  occurred_at: number;
}

export interface KnowledgeIndexStatus {
  state: KnowledgeIndexState;
  processed_files: number;
  total_files: number;
  indexed_chunks: number;
  office_files: number;
  watcher_active: boolean;
  ollama_embed_active: boolean;
  updated_at: number;
  failures: KnowledgeIndexFailure[];
}

export interface KnowledgeSearchHit {
  file_path: string;
  file_name: string;
  page_or_sheet?: string | null;
  snippet: string;
  score: number;
  ocr: boolean;
  reranked_by_embed: boolean;
}

/** F48 스마트 라우팅 & 프라이버시 */
export type PrivacyMode = "standard" | "local_preferred" | "local_only";

export interface RoutingChainEntry {
  provider: AiProvider;
  model: string;
  enabled: boolean;
}

export interface RoutingRules {
  vision_provider?: AiProvider | null;
  vision_model?: string | null;
  long_context_provider?: AiProvider | null;
  long_context_model?: string | null;
  long_context_threshold_chars: number;
  secret_force_local_ollama: boolean;
}

export interface AiRoutingSettings {
  privacy_mode: PrivacyMode;
  allow_cloud_fallback: boolean;
  chain: RoutingChainEntry[];
  rules: RoutingRules;
  compact_history_enabled: boolean;
}

/** F49 앱 컨텍스트 & OS 로컬 OCR */
export interface AppContextProfile {
  id: string;
  exe_names: string[];
  display_name: string;
  recommended_role: AiRole | string;
  recommended_skill_ids: string[];
  builtin: boolean;
}

export interface AppContextSettings {
  enabled: boolean;
  custom_profiles: AppContextProfile[];
  user_blocklist: string[];
}

export interface DetectedAppContext {
  exe_name: string;
  blocked: boolean;
  profile?: AppContextProfile | null;
}

export interface OcrSettings {
  bg_folder_ocr_enabled: boolean;
  preferred_lang: string;
}

export interface OcrLanguageStatus {
  available: boolean;
  installed_tags: string[];
  recommended_tag: string;
}

export interface OcrExtractResult {
  file_path: string;
  file_name: string;
  pages_processed: number;
  total_pages: number;
  truncated_by_plan: boolean;
  text: string;
  ocr: true;
}

/** F50 Claude Desktop 가져오기 & 병렬 HIL */
export interface ClaudeImportPreviewServer {
  name: string;
  command: string;
  args: string[];
  env: { key: string; value_masked: string; is_secret_suggested: boolean; raw_value: string }[];
  already_exists: boolean;
}

export interface ClaudeImportPreviewResult {
  file_path: string;
  servers: ClaudeImportPreviewServer[];
}

export interface McpBatchApprovalItem {
  call_id: string;
  server_id: string;
  server_name: string;
  transport: McpTransport;
  tool_name: string;
  arguments_json: string;
  risk: McpToolRisk;
  read_only_hint: boolean;
  destructive_hint: boolean;
  allow_session_eligible: boolean;
}

export interface McpBatchApprovalDecision {
  call_id: string;
  approved: boolean;
  allow_for_session: boolean;
}

export interface McpSessionAllowEntry {
  server_id: string;
  server_name: string;
  tool_name: string;
}

/** F51 .wobblepack v2 */
export interface WobblePackMeta {
  name: string;
  description: string;
  author: string;
  version: string;
  exported_at: number;
  webhook_urls?: string[];
  mcp_server_refs?: string[];
}

export interface WobblePackV2 {
  schema: 2;
  skills: CustomSkill[];
  workflows: AxWorkflow[];
  app_profiles: AppContextProfile[];
  meta: WobblePackMeta;
  signature?: string | null;
}

export interface WobblePackImportPreview {
  file_path: string;
  verified_official: boolean;
  meta: WobblePackMeta;
  skills: CustomSkill[];
  workflows: AxWorkflow[];
  app_profiles: AppContextProfile[];
  disabled_webhook_count: number;
  disabled_mcp_ref_count: number;
  permission_warnings: string[];
}

export interface WobblePackImportApplied {
  imported_skills: number;
  imported_workflows: number;
  imported_profiles: number;
  disabled_external_steps: number;
}

export interface ExportWobblePackParams {
  targetPath: string;
  skillIds: string[];
  workflowIds: string[];
  appProfileIds: string[];
  packName: string;
  author: string;
  description: string;
}

export interface ApplyWobblePackParams {
  filePath: string;
  selectedSkillIds: string[];
  selectedWorkflowIds: string[];
  selectedProfileIds: string[];
}

export interface ExecuteMcpToolDirectParams {
  requestId: string;
  serverId: string;
  toolName: string;
  argumentsJson: string;
}

/** UI 반환 및 ai-settings-changed 이벤트 전용 AI 설정 뷰 (평문 키 완전 차단) */
export interface AiSettingsView {
  provider: AiProvider;
  provider_configs: Record<AiProvider, ProviderConfigView>;
  bubble_shortcut: string;
  ghost_shortcut: string;
  ghost_opacity: number;
  quick_clipboard_shortcut: string;
  quick_clipboard_action: QuickClipboardAction;
  note_file_path: string;
  webhook_url: string;
  daily_briefing_time: string;
  knowledge_folders: string[];
  missing_knowledge_folders: string[];
  save_chat_history: boolean;
  ai_role: AiRole | string;
  custom_skills: CustomSkill[];
  mcp_servers?: McpServerConfigView[];
  voice?: VoiceSettingsView;
  ax_workflows?: AxWorkflow[];
  routing?: AiRoutingSettings;
  app_context?: AppContextSettings;
  ocr?: OcrSettings;
  knowledge_ollama_embed?: boolean;
}

/** save_ai_settings / test_ai_connection / list_ai_models 입력 DTO */
export interface AiSettingsUpdateInput {
  provider: AiProvider;
  provider_configs: Record<AiProvider, ProviderConfigUpdateInput>;
  bubble_shortcut: string;
  ghost_shortcut: string;
  ghost_opacity: number;
  quick_clipboard_shortcut: string;
  quick_clipboard_action: QuickClipboardAction;
  note_file_path: string;
  webhook_url: string;
  daily_briefing_time: string;
  knowledge_folders: string[];
  save_chat_history: boolean;
  ai_role: AiRole | string;
  custom_skills: CustomSkill[];
  mcp_servers?: McpServerConfigInput[];
  voice?: VoiceSettingsUpdateInput;
  ax_workflows?: AxWorkflow[];
  routing?: AiRoutingSettings;
  app_context?: AppContextSettings;
  ocr?: OcrSettings;
  knowledge_ollama_embed?: boolean;
}

/** 참고 출처 배지 (F39, F42 page_or_sheet) */
export interface SourceCitation {
  kind: "note" | "knowledge_file" | "attachment";
  label: string;
  file_path?: string | null;
  page_or_sheet?: string | null;
  reranked_by_embed?: boolean;
}

/** MCP 툴 실행 기록 (F43, F50) */
export interface ToolExecutionRecord {
  call_id: string;
  server_name: string;
  tool_name: string;
  arguments_preview: string;
  status: "approved" | "rejected" | "error";
  output_preview?: string | null;
  transport?: string | null;
  risk?: string | null;
}

/** 영구 대화 메시지 레코드 (F40, F43, F45, F48) */
export interface ChatMessageRecord {
  id: string;
  role: "user" | "assistant";
  content: string;
  created_at: number;
  target_title?: string | null;
  ai_role?: AiRole | string | null;
  provider?: AiProvider | string | null;
  model?: string | null;
  aborted?: boolean;
  sources?: SourceCitation[];
  attachment_names?: string[];
  tool_calls?: ToolExecutionRecord[];
  workflow_name?: string | null;
  routed_provider?: string | null;
  fallback_from?: string | null;
  history_compacted?: boolean;
}

/** 영구 대화 세션 (F40) */
export interface ChatSession {
  id: string;
  title: string;
  created_at: number;
  updated_at: number;
  messages: ChatMessageRecord[];
}

/** chat_sessions.json 최상위 저장 구조 (F40) */
export interface ChatSessionsStore {
  version: number;
  active_session_id: string | null;
  sessions: ChatSession[];
  /** P15: 비Pro 새 대화가 기존 Pro 20세션 보존을 위해 디스크 저장을 건너뛴 응답이면 true (응답 전용) */
  skipped_save_non_destructive?: boolean;
}

/** 말풍선 첨부 항목 (ask_pet_ai_stream 입력 및 read_attachment_file 반환 공통) */
export interface ChatAttachment {
  kind: "text" | "image" | "clipboard" | "office";
  name: string;
  size_bytes: number;
  text_content?: string | null;
  image_base64?: string | null;
  file_path?: string | null;
  doc_type?: "pdf" | "docx" | "xlsx" | null;
  page_or_sheet_count?: number | null;
  ocr?: boolean | null;
}

/** 지식 폴더 색인 요약 (F42) */
export interface KnowledgeIndexSummary {
  total_files: number;
  office_files: number;
  skipped_no_text_files: number;
  skipped_other_files: number;
  updated_at: number;
}

/** MCP 진단 유형 (F43, F50) */
export type McpDiagnosisKind =
  | "ok"
  | "command_not_found"
  | "spawn_failed"
  | "timeout"
  | "protocol_error"
  | "remote_auth_failed"
  | "remote_connect_failed"
  | "unknown";

/** MCP 툴 정보 (F43, F50) */
export interface McpToolInfo {
  name: string;
  description: string;
  read_only_hint?: boolean;
  destructive_hint?: boolean;
}

/** MCP 서버 연결 테스트 결과 (F43) */
export interface McpServerTestResult {
  ok: boolean;
  diagnosis_kind: McpDiagnosisKind;
  hint_key: string;
  detail: string;
  tools: McpToolInfo[];
  latency_ms: number;
}

/** STT 전사 결과 (F44) */
export interface VoiceTranscribeResult {
  text: string;
  provider: SttProvider | string;
  latency_ms: number;
}

/** 연결 테스트 원인별 진단 결과 (F38) */
export interface AiConnectionDiagnosis {
  kind: DiagnosisKind;
  ok: boolean;
  provider: AiProvider | string;
  model: string;
  detail: string;
  hint_key: string;
  latency_ms: number;
}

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

/** AI 펫 스트리밍 질문 요청 파라미터 (F37, F39) */
export interface AskPetAiStreamParams {
  requestId: string;
  mode: PetAiMode | string;
  prompt?: string;
  includeScreen?: boolean;
  includeNotes?: boolean;
  includeKnowledge?: boolean;
  noteProfile?: string;
  useClipboard?: boolean;
  imageBase64?: string;
  targetTitle?: string;
  history?: ChatTurn[];
  aiRole?: AiRole | string;
  customPrompt?: string;
  attachments?: ChatAttachment[];
  includeMcp?: boolean;
  images?: string[];
  overrideProvider?: string;
  overrideModel?: string;
}

/** AI 스트리밍 청크 이벤트 페이로드 */
export interface AiStreamChunkPayload {
  request_id: string;
  delta: string;
}

/** AI 스트리밍 완료 이벤트 페이로드 */
export interface AiStreamDonePayload {
  request_id: string;
  full_text: string;
  provider: string;
  model: string;
  target_title: string | null;
  sources: SourceCitation[];
  aborted: boolean;
  tool_calls?: ToolExecutionRecord[];
  /** F43: 도구 거절·최대 라운드 초과 시 "E27" (응답 끝에 `[E27] ...` 안내 문구가 함께 붙음) */
  notice_code?: "E27" | string | null;
  /** F48 라우팅/폴백 메타 */
  routed_provider?: string | null;
  fallback_from?: string | null;
  fallback_reason?: string | null;
  history_compacted?: boolean;
}

export type AiStreamDonePayloadV07 = AiStreamDonePayload;

/** AI 스트리밍 오류 이벤트 페이로드 */
export interface AiStreamErrorPayload {
  request_id: string;
  code: "E14" | "E15" | "E16" | "E18" | "E20" | "E21" | "E23" | "E25" | "E26" | "E27" | "E28" | "E29" | "E30" | "E31" | "E32" | "E33" | "E34" | string;
  message: string;
  diagnosis_kind: DiagnosisKind | null;
  partial_text?: string | null;
  can_continue_other_model?: boolean;
  next_provider?: string | null;
  next_model?: string | null;
}

export type AiStreamErrorPayloadV07 = AiStreamErrorPayload;

/** F47 knowledge-index-progress 이벤트 페이로드 */
export type KnowledgeIndexProgressPayload = KnowledgeIndexStatus;

/** F49 app-context-detected 이벤트 페이로드 */
export type AppContextDetectedPayload = DetectedAppContext;

/** F50 ai-tool-batch-approval-required 이벤트 페이로드 */
export interface AiToolBatchApprovalRequiredPayload {
  request_id: string;
  calls: McpBatchApprovalItem[];
  mode: "native" | "bridge";
  round: number;
  max_rounds: number;
  from_tool_output: boolean;
}

/** F51 workflow-trigger 이벤트 페이로드 */
export interface WorkflowTriggerPayload {
  id: number;
  created_at_ms: number;
  workflow_id: string;
  source: "shortcut" | "schedule";
}

/** F43 HIL MCP 툴 승인 요청 이벤트 페이로드 */
export interface AiToolApprovalRequiredPayload {
  request_id: string;
  call_id: string;
  server_id: string;
  server_name: string;
  tool_name: string;
  arguments_json: string;
  round: number;
  max_rounds: number;
}

/** F43 MCP 툴 실행 결과 이벤트 페이로드 */
export interface AiToolResultPayload {
  request_id: string;
  call_id: string;
  server_name: string;
  tool_name: string;
  status: "approved" | "rejected" | "error";
  output_preview: string;
  secret_detected: boolean;
  secret_sample?: string | null;
}

/** F44 Pro 전역 음성 단축키 이벤트 페이로드 */
export interface QuickVoiceInputPayload {
  id: number;
  created_at_ms: number;
}

/** 전역 클립보드 AX 이벤트 페이로드 */
export interface QuickClipboardAxPayload {
  /** N3: 단조 증가 이벤트 id (리스너/버퍼 중복 처리 방지용) */
  id: number;
  /** 발생 시각 (UNIX ms) */
  created_at_ms: number;
  text: string;
  action: QuickClipboardAction;
  is_empty: boolean;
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

/** 현재 저장된 AI 어시스턴트 설정 조회 (평문 키 미포함 뷰) */
export function getaisettings(): Promise<AiSettingsView> {
  return invoke("get_ai_settings");
}

/** AI 어시스턴트 설정 저장 */
export function saveaisettings(ai: AiSettingsUpdateInput): Promise<AiSettingsView> {
  return invoke("save_ai_settings", { ai });
}

/** AI 연결 테스트 실행 (5종 원인별 진단 반환) */
export function testaiconnection(ai?: AiSettingsUpdateInput): Promise<AiConnectionDiagnosis> {
  return invoke("test_ai_connection", { ai });
}

/** 프로바이더에서 사용 가능한 모델 목록 조회 */
export function listaimodels(ai?: AiSettingsUpdateInput): Promise<AiModelOption[]> {
  return invoke("list_ai_models", { ai });
}

/** 펫 AI 스트리밍 질문/액션 실행 */
export function askpetaistream(params: AskPetAiStreamParams): Promise<void> {
  return invoke("ask_pet_ai_stream", {
    requestId: params.requestId,
    mode: params.mode,
    prompt: params.prompt,
    includeScreen: params.includeScreen,
    includeNotes: params.includeNotes,
    includeKnowledge: params.includeKnowledge,
    noteProfile: params.noteProfile,
    useClipboard: params.useClipboard,
    imageBase64: params.imageBase64,
    targetTitle: params.targetTitle,
    history: params.history,
    aiRole: params.aiRole,
    customPrompt: params.customPrompt,
    attachments: params.attachments,
    includeMcp: params.includeMcp,
    images: params.images,
    overrideProvider: params.overrideProvider,
    overrideModel: params.overrideModel,
  });
}

/** 진행 중인 AI 스트리밍 취소 */
export function cancelpetai(requestId: string): Promise<boolean> {
  return invoke("cancel_pet_ai", { requestId });
}

/** 펫 AI 단발 질문/액션 실행 (포모도로 코칭 하위 호환용) */
export function askpetai(params: {
  mode: PetAiMode | string;
  prompt?: string;
}): Promise<AiResponse> {
  return invoke("ask_pet_ai", {
    mode: params.mode,
    prompt: params.prompt,
  });
}

/** 웹훅 URL 검증 및 테스트 메시지 1건 전송 */
export function testwebhook(webhookUrl?: string): Promise<void> {
  return invoke("test_webhook", { webhookUrl: webhookUrl || undefined });
}

/** 말풍선 첨부 파일 읽기 (V32 확장자·용량 검증) */
export function readattachmentfile(path: string): Promise<ChatAttachment> {
  return invoke("read_attachment_file", { path });
}

/** 로컬 출처 파일 OS 기본 앱으로 열기 (경로 탈출 검증) */
export function openlocalsource(path: string): Promise<void> {
  return invoke("open_local_source", { path });
}

/** N3: 리스너 등록 전에 발생해 아직 소비되지 않은 클립보드 AX 페이로드를 1회 꺼낸다 */
export function takependingquickclipboardax(): Promise<QuickClipboardAxPayload | null> {
  return invoke("take_pending_quick_clipboard_ax");
}

/** F42: 지식 폴더 텍스트+오피스 재색인 및 캐시 갱신 */
export function reindexknowledgefolders(): Promise<KnowledgeIndexSummary> {
  return invoke("reindex_knowledge_folders");
}

/** F42: 현재 지식 폴더 색인 요약 조회 */
export function getknowledgeindexsummary(): Promise<KnowledgeIndexSummary> {
  return invoke("get_knowledge_index_summary");
}

/** F43: 로컬 MCP(stdio) 서버 연결 및 툴 목록 테스트 */
export function testmcpserver(server: McpServerConfigInput): Promise<McpServerTestResult> {
  return invoke("test_mcp_server", { server });
}

/** F43: 앱 재시작 없이 로컬 MCP 자식 프로세스 강제 정리 후 재연결 */
export function restartmcpserver(serverId: string): Promise<McpServerTestResult> {
  return invoke("restart_mcp_server", { serverId });
}

/** F43: HIL 툴 실행 승인/거절 응답 전달 */
export function respondmcptoolapproval(
  requestId: string,
  callId: string,
  approved: boolean,
): Promise<boolean> {
  return invoke("respond_mcp_tool_approval", { requestId, callId, approved });
}

/** F43: MCP 툴 출력 시크릿 감지 시 사용자 결정("mask" | "raw" | "cancel") 전달 */
export function respondmcptoolsecretdecision(
  requestId: string,
  callId: string,
  decision: "mask" | "raw" | "cancel",
): Promise<boolean> {
  return invoke("respond_mcp_tool_secret_decision", { requestId, callId, decision });
}

/** F44: 녹음 오디오(Base64 WAV/WebM)를 로컬 Whisper/BYOK STT로 전사 */
export function transcribevoiceaudio(params: {
  audioBase64: string;
  mimeType: string;
  durationSecs: number;
}): Promise<VoiceTranscribeResult> {
  return invoke("transcribe_voice_audio", params);
}

/** F45: 단일 대화 세션을 Markdown(.md) 또는 JSON(.json)으로 원자적 내보내기 */
export function exportchatsession(
  sessionId: string,
  format: "md" | "json",
  targetPath: string,
): Promise<void> {
  return invoke("export_chat_session", { sessionId, format, targetPath });
}

/** F45: 전체 대화 세션 JSON 일괄 백업 (Pro 전용) */
export function exportallchatsessions(targetPath: string): Promise<void> {
  return invoke("export_all_chat_sessions", { targetPath });
}

/** F45: 리스너 등록 전에 발생한 전역 음성 단축키 페이로드를 1회 꺼낸다 */
export function takependingquickvoiceinput(): Promise<QuickVoiceInputPayload | null> {
  return invoke("take_pending_quick_voice_input");
}

/** F47: 백그라운드 지식 역색인 상태 조회 */
export function getKnowledgeIndexStatus(): Promise<KnowledgeIndexStatus> {
  return invoke("get_knowledge_index_status");
}

/** F47: 백그라운드 지식 역색인 일시정지/재개 */
export function pauseKnowledgeIndexing(paused: boolean): Promise<KnowledgeIndexStatus> {
  return invoke("pause_knowledge_indexing", { paused });
}

/** F47/F51: 지식 역색인 검색 */
export function searchKnowledgeIndex(query: string, limit?: number): Promise<KnowledgeSearchHit[]> {
  return invoke("search_knowledge_index", { query, limit });
}

/** F49: 포그라운드 앱 컨텍스트 1회 감지 */
export function detectForegroundAppContext(): Promise<DetectedAppContext> {
  return invoke("detect_foreground_app_context");
}

/** F49: OS 내장 로컬 OCR 언어팩 확인 */
export function checkLocalOcrLanguages(): Promise<OcrLanguageStatus> {
  return invoke("check_local_ocr_languages");
}

/** F49: 스캔 PDF OS 내장 로컬 OCR 실행 (HIL 승인 후 호출) */
export function runLocalOcrOnFile(filePath: string, maxPages?: number): Promise<OcrExtractResult> {
  return invoke("run_local_ocr_on_file", { filePath, maxPages });
}

/** F50: claude_desktop_config.json 가져오기 미리보기 */
export function previewClaudeDesktopConfig(filePath: string): Promise<ClaudeImportPreviewResult> {
  return invoke("preview_claude_desktop_config", { filePath });
}

/** F50: MCP 2.0 병렬 묶음 승인 응답 전달 */
export function respondMcpBatchApproval(
  requestId: string,
  decisions: McpBatchApprovalDecision[],
): Promise<boolean> {
  return invoke("respond_mcp_batch_approval", { requestId, decisions });
}

/** F50: 현재 세션 허용된 로컬 읽기 전용 툴 목록 */
export function listMcpSessionAllows(): Promise<McpSessionAllowEntry[]> {
  return invoke("list_mcp_session_allows");
}

/** F50: 세션 허용 즉시 해제 */
export function revokeMcpSessionAllow(serverId: string, toolName: string): Promise<boolean> {
  return invoke("revoke_mcp_session_allow", { serverId, toolName });
}

/** F51: .wobblepack v2 내보내기 (Pro) */
export function exportWobblePack(params: ExportWobblePackParams): Promise<void> {
  return invoke("export_wobble_pack", { ...params });
}

/** F51: .wobblepack v2 가져오기 미리보기 & 서명/권한 요약 */
export function previewWobblePack(filePath: string): Promise<WobblePackImportPreview> {
  return invoke("preview_wobble_pack", { filePath });
}

/** F51: .wobblepack v2 가져오기 적용 */
export function applyWobblePackImport(params: ApplyWobblePackParams): Promise<WobblePackImportApplied> {
  return invoke("apply_wobble_pack_import", { ...params });
}

/** F51: 대기 중인 워크플로우 트리거 1회 소비 */
export function takePendingWorkflowTrigger(): Promise<WorkflowTriggerPayload | null> {
  return invoke("take_pending_workflow_trigger");
}

/** F51: 워크플로우 mcp_tool 단계 직접 실행 (HIL 필수 경유) */
export function executeMcpToolDirect(params: ExecuteMcpToolDirectParams): Promise<ToolExecutionRecord> {
  return invoke("execute_mcp_tool_direct", { ...params });
}

/** 저장된 다중 대화 세션 목록 조회 */
export function listchatsessions(): Promise<ChatSessionsStore> {
  return invoke("list_chat_sessions");
}

/** 대화 세션 저장 (Pro 20세션 FIFO / save_chat_history 토글 준수) */
export function savechatsession(
  session: ChatSession,
  setActive?: boolean,
): Promise<ChatSessionsStore> {
  return invoke("save_chat_session", { session, setActive });
}

/** 대화 세션 삭제 */
export function deletechatsession(sessionId: string): Promise<ChatSessionsStore> {
  return invoke("delete_chat_session", { sessionId });
}

/** 저장된 대화 세션 전체 삭제 */
export function clearchatsessions(): Promise<ChatSessionsStore> {
  return invoke("clear_chat_sessions");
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
