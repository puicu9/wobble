import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { setresolvedlang, t, type I18nKey } from "../shared/i18n";
import {
  appendnotetofile,
  askpetai,
  askpetaistream,
  cancelpetai,
  capturescreen,
  compresspngtojpeg,
  deletechatsession,
  exportallchatsessions,
  exportchatsession,
  extractactionitems,
  getaisettings,
  getentitlement,
  getghostmode,
  getlanguage,
  getnotepreviewdata,
  getpetsettings,
  getpomodorostate,
  gettodos,
  hidepetbubble,
  listchatsessions,
  openlocalsource,
  opennotelocation,
  openregionselector,
  opensettingswindow,
  pausepomodoro,
  readattachmentfile,
  resetpomodoro,
  respondmcptoolapproval,
  restartmcpserver,
  respondmcptoolsecretdecision,
  saveaisettings,
  savechatsession,
  savetodos,
  takependingquickclipboardax,
  takependingquickvoiceinput,
  getKnowledgeIndexStatus,
  detectForegroundAppContext,
  listMcpSessionAllows,
  revokeMcpSessionAllow,
  takePendingWorkflowTrigger,
  executeMcpToolDirect,
  runLocalOcrOnFile,
  checkLocalOcrLanguages,
  sendnotetowebhook,
  setclipboardtext,
  getclipboardtext,
  setpetbubblepinned,
  setpetbubblesidepanel,
  setpetbubblesize,
  startpomodoro,
  starttrial,
  toggleghostmode,
  togglepause,
  togglespotlight,
  type AiProvider,
  type AiRole,
  type AiSettingsUpdateInput,
  type AiSettingsView,
  type AiStreamChunkPayload,
  type AiStreamDonePayload,
  type AiStreamErrorPayload,
  type AiToolApprovalRequiredPayload,
  type AiToolBatchApprovalRequiredPayload,
  type AppContextDetectedPayload,
  type KnowledgeIndexProgressPayload,
  type WorkflowTriggerPayload,
  type AiToolResultPayload,
  type AxWorkflow,
  type CaptureResult,
  type ChatAttachment,
  type ChatMessageRecord,
  type ChatSession,
  type ChatSessionsStore,
  type ChatTurn,
  type CustomSkill,
  type DiagnosisKind,
  type DroppedPetPayload,
  type EntitlementInfo,
  type LanguageInfo,
  type NotePreviewData,
  type PomodoroSnapshot,
  type ProviderConfigUpdateInput,
  type QuickClipboardAxPayload,
  type QuickVoiceInputPayload,
  type RecentNoteItem,
  type SourceCitation,
  type TodoItem,
  type ToolExecutionRecord,
} from "../shared/settings";
import { rendersafemarkdown } from "./markdown";
import { isremotecloudprovider, masksecrets, scanforsecrets } from "./secret-guard";
import { buildslashcommands, filterslashcommands, type SlashCommandItem } from "./slash-palette";
import { speakLocalTts, stopLocalTts, VoiceRecorderController } from "./voice-recorder";
import { executeAxWorkflow } from "./workflow-runner";
import { OcrHilController } from "./ocr-hil";
import { McpBatchApprovalController } from "./mcp-batch-approval";

interface PomodoroCompletePayload {
  completed_phase: "focus" | "break";
  next_phase: string;
  completed_sessions: number;
}

interface ChatMessageItem {
  id: string;
  role: "user" | "assistant";
  content: string;
  created_at: number;
  targetTitle?: string | null;
  aiRole?: AiRole | string | null;
  provider?: string | null;
  model?: string | null;
  aborted?: boolean;
  streaming?: boolean;
  sources?: SourceCitation[];
  attachmentNames?: string[];
  toolCalls?: ToolExecutionRecord[];
  workflowName?: string | null;
  routedProvider?: string | null;
  fallbackFrom?: string | null;
}

interface SubmissionSnapshot {
  mode: string;
  prompt?: string;
  include_screen?: boolean;
  use_clipboard?: boolean;
  imageBase64?: string;
  targetTitle?: string;
  ai_role?: AiRole | string;
  custom_prompt?: string;
  userDisplay?: string;
  attachments: ChatAttachment[];
  rawInputText: string;
  pendingCapture: CaptureResult | null;
  attachScreenState: boolean;
}

const MAX_CHAT_MESSAGES = 12; // LLM 전송 다턴 맥락 최대 6턴
const MAX_SESSION_MESSAGES = 60;
const DEFAULT_BUBBLE_W = 400;
const DEFAULT_BUBBLE_H = 520;
const PRO_ROLES: ReadonlySet<AiRole> = new Set(["dev", "writer", "tutor", "coach"]);
const PROVIDER_ORDER: AiProvider[] = ["gemini", "openai", "claude", "ollama", "openai_compat"];
const PROVIDER_DEFAULT_MODELS: Record<AiProvider, string> = {
  gemini: "gemini-2.5-flash",
  openai: "gpt-4o-mini",
  claude: "claude-3-5-haiku-latest",
  ollama: "llama3.2-vision",
  openai_compat: "gpt-4o-mini",
};
const ROLE_LABEL_KEYS: Record<AiRole, I18nKey> = {
  general: "role_general",
  dev: "role_dev",
  writer: "role_writer",
  tutor: "role_tutor",
  coach: "role_coach",
};

const bubblerootel = document.getElementById("bubble-root") as HTMLElement;
const bubblecardel = document.getElementById("bubble-card") as HTMLElement;
const topbarel = document.querySelector(".bubble-topbar") as HTMLElement | null;
const titleel = document.getElementById("bubble-title") as HTMLElement;
const draggripel = document.getElementById("bubble-drag-grip") as HTMLElement;
const bubblestatuspill = document.getElementById("bubble-status-pill") as HTMLElement;
const modelswitcherbtn = document.getElementById("btn-model-switcher") as HTMLButtonElement;
const modelswitcherdot = document.getElementById("model-switcher-dot") as HTMLElement;
const modelswitcherlabel = document.getElementById("model-switcher-label") as HTMLElement;
const modelpopoverel = document.getElementById("model-switcher-popover") as HTMLElement;

const menubarel = document.getElementById("bubble-menubar") as HTMLElement;
const sessionswitcherbtn = document.getElementById("btn-session-switcher") as HTMLButtonElement;
const sessionswitchertitle = document.getElementById("session-switcher-title") as HTMLElement;
const sessionswitchercount = document.getElementById("session-switcher-count") as HTMLElement;
const sessionpopoverel = document.getElementById("session-menu-popover") as HTMLElement;
const sessionsearchinput = document.getElementById("session-search-input") as HTMLInputElement;
const sessionlistel = document.getElementById("session-list") as HTMLElement;
const sessionfooterel = document.getElementById("session-popover-footer") as HTMLElement;

const sessionexportbtn = document.getElementById("btn-session-export") as HTMLButtonElement;
const exportpopoverel = document.getElementById("export-menu-popover") as HTMLElement;
const exportmdbtn = document.getElementById("btn-export-md") as HTMLButtonElement;
const exportmdlabel = document.getElementById("export-md-label") as HTMLElement;
const exportjsonbtn = document.getElementById("btn-export-json") as HTMLButtonElement;
const exportjsonlabel = document.getElementById("export-json-label") as HTMLElement;
const exportallbtn = document.getElementById("btn-export-all") as HTMLButtonElement;
const exportalllabel = document.getElementById("export-all-label") as HTMLElement;

const newchatbtn = document.getElementById("btn-new-chat") as HTMLButtonElement;
const quicknotepanelbtn = document.getElementById("quick-note-panel") as HTMLButtonElement;
const quicknotelabel = document.getElementById("quick-note-label") as HTMLElement;
const focuschatbtn = document.getElementById("btn-focus-chat") as HTMLButtonElement;
const focuschatlabel = document.getElementById("focus-chat-label") as HTMLElement;
const quickghostbtn = document.getElementById("quick-ghost") as HTMLButtonElement;
const quickghostlabel = document.getElementById("quick-ghost-label") as HTMLElement;
const bubbletoolscollapsible = document.getElementById("bubble-tools-collapsible") as HTMLElement;
const bubbletailel = document.getElementById("bubble-tail") as HTMLElement;
const quickresizetogglebtn = document.getElementById("quick-resize-toggle") as HTMLButtonElement;
const quickpinbtn = document.getElementById("quick-pin") as HTMLButtonElement;
const quickpinlabel = document.getElementById("quick-pin-label") as HTMLElement;
const quickpausebtn = document.getElementById("quick-pause") as HTMLButtonElement;
const quickspotlightbtn = document.getElementById("quick-spotlight") as HTMLButtonElement;
const pomogroupel = document.getElementById("quick-pomo-group") as HTMLElement;
const pomotogglebtn = document.getElementById("quick-pomo-toggle") as HTMLButtonElement;
const pomoiconel = document.getElementById("quick-pomo-icon") as HTMLElement;
const pomotimeel = document.getElementById("quick-pomo-time") as HTMLElement;
const pomoresetbtn = document.getElementById("quick-pomo-reset") as HTMLButtonElement;
const quicksettingsbtn = document.getElementById("quick-settings") as HTMLButtonElement;
const quickclosebtn = document.getElementById("quick-close") as HTMLButtonElement;

const wellnessbarel = document.getElementById("wellness-alert-bar") as HTMLElement;
const wellnessmsgel = document.getElementById("wellness-alert-msg") as HTMLElement;
const wellnessokbtn = document.getElementById("btn-wellness-ok") as HTMLButtonElement;
const wellnesssnoozebtn = document.getElementById("btn-wellness-snooze") as HTMLButtonElement;

const briefingalertbar = document.getElementById("briefing-alert-bar") as HTMLElement;
const briefingmsgel = document.getElementById("briefing-alert-msg") as HTMLElement;
const briefingnowbtn = document.getElementById("btn-briefing-now") as HTMLButtonElement;
const briefingdismissbtn = document.getElementById("btn-briefing-dismiss") as HTMLButtonElement;

const captureregionbtn = document.getElementById("btn-capture-region") as HTMLButtonElement;
const capturecurrentbtn = document.getElementById("btn-capture-current") as HTMLButtonElement;
const capturepreviewel = document.getElementById("capture-preview") as HTMLElement;
const capturepreviewimg = document.getElementById("capture-preview-img") as HTMLImageElement;
const capturepreviewtitle = document.getElementById("capture-preview-title") as HTMLElement;
const captureclearbtn = document.getElementById("btn-capture-clear") as HTMLButtonElement;

const roleselectorel = document.getElementById("role-selector") as HTMLElement;
const rolepills = Array.from(document.querySelectorAll<HTMLButtonElement>(".role-pill[data-role]"));
const screenanalyzebtn = document.getElementById("btn-screen-analyze") as HTMLButtonElement;
const screenanalyzelabel = document.getElementById("label-screen-analyze") as HTMLElement;
const chiptranslate = document.getElementById("chip-translate") as HTMLButtonElement;
const chipsummarize = document.getElementById("chip-summarize") as HTMLButtonElement;
const chipexplain = document.getElementById("chip-explain-error") as HTMLButtonElement;
const chippolish = document.getElementById("chip-polish") as HTMLButtonElement;
const chiporganize = document.getElementById("chip-organize") as HTMLButtonElement;
const actionchips = [chiptranslate, chipsummarize, chipexplain, chippolish, chiporganize];
const customskillsel = document.getElementById("custom-skill-chips") as HTMLElement;

const todotogglebtn = document.getElementById("todo-toggle-btn") as HTMLButtonElement;
const todotitlelabel = document.getElementById("todo-title-label") as HTMLElement;
const todocountpill = document.getElementById("todo-count-pill") as HTMLElement;
const dailybriefingbtn = document.getElementById("btn-daily-briefing") as HTMLButtonElement;
const todobodyel = document.getElementById("todo-drawer-body") as HTMLElement;
const todoaddform = document.getElementById("todo-add-form") as HTMLFormElement;
const todoinput = document.getElementById("todo-input") as HTMLInputElement;
const todoaddbtn = document.getElementById("btn-todo-add") as HTMLButtonElement;
const todolistel = document.getElementById("todo-list") as HTMLUListElement;
const todocleardonebtn = document.getElementById("btn-todo-clear-done") as HTMLButtonElement;

const responseel = document.getElementById("bubble-response") as HTMLElement;
const probannerel = document.getElementById("bubble-pro-banner") as HTMLElement;
const protitleel = document.getElementById("bubble-pro-title") as HTMLElement;
const prodescel = document.getElementById("bubble-pro-desc") as HTMLElement;
const protrialbtn = document.getElementById("btn-pro-trial") as HTMLButtonElement;
const prosettingsbtn = document.getElementById("btn-pro-settings") as HTMLButtonElement;
const proclosebtn = document.getElementById("btn-pro-close") as HTMLButtonElement;

const placeholderel = document.getElementById("bubble-placeholder") as HTMLElement;
const chatthreadel = document.getElementById("chat-thread") as HTMLElement;

const wfprogressbar = document.getElementById("wf-progress-bar") as HTMLElement;
const wfprogresstitle = document.getElementById("wf-progress-title") as HTMLElement;
const wfprogresscounter = document.getElementById("wf-progress-counter") as HTMLElement;
const wfstopbtn = document.getElementById("btn-wf-stop") as HTMLButtonElement;
const wfstepperel = document.getElementById("wf-stepper") as HTMLOListElement;
const wfbarfillel = document.getElementById("wf-bar-fill") as HTMLElement;

const officewarnbanner = document.getElementById("office-warn-banner") as HTMLElement;
const officewarntitle = document.getElementById("office-warn-title") as HTMLElement;
const officewarndesc = document.getElementById("office-warn-desc") as HTMLElement;
const btne25capture = document.getElementById("btn-e25-capture") as HTMLButtonElement;
const btne25close = document.getElementById("btn-e25-close") as HTMLButtonElement;

const mcpapprovalcard = document.getElementById("mcp-approval-card") as HTMLElement;
const mcphilheading = document.getElementById("mcp-hil-heading") as HTMLElement;
const mcphilround = document.getElementById("mcp-hil-round") as HTMLElement;
const mcphilserver = document.getElementById("mcp-hil-server") as HTMLElement;
const mcphiltool = document.getElementById("mcp-hil-tool") as HTMLElement;
const mcphilargs = document.getElementById("mcp-hil-args") as HTMLElement;
const mcpapprovebtn = document.getElementById("btn-mcp-approve") as HTMLButtonElement;
const mcprejectbtn = document.getElementById("btn-mcp-reject") as HTMLButtonElement;
const mcphileschint = document.getElementById("mcp-hil-esc-hint") as HTMLElement;
const loadingel = document.getElementById("bubble-loading") as HTMLElement;
const thinkinglabelel = document.getElementById("label-thinking") as HTMLElement;
const errorel = document.getElementById("bubble-error") as HTMLElement;
const errortitleel = document.getElementById("bubble-error-title") as HTMLElement;
const errordiagcodeel = document.getElementById("bubble-error-diag-code") as HTMLElement;
const errordescel = document.getElementById("bubble-error-desc") as HTMLElement;
const errorretrybtn = document.getElementById("btn-error-retry") as HTMLButtonElement;
const errorsettingsbtn = document.getElementById("btn-error-settings") as HTMLButtonElement;
const errormcprestartbtn = document.getElementById("btn-error-mcp-restart") as HTMLButtonElement;
const toastel = document.getElementById("bubble-toast") as HTMLElement;

const secretguardbar = document.getElementById("secret-guard-bar") as HTMLElement;
const secretguardtitle = document.getElementById("secret-guard-title") as HTMLElement;
const secretguardsample = document.getElementById("secret-guard-sample") as HTMLElement;
const secretguarddesc = document.getElementById("secret-guard-desc") as HTMLElement;
const secretmasksendbtn = document.getElementById("btn-secret-mask-send") as HTMLButtonElement;
const secretrawsendbtn = document.getElementById("btn-secret-raw-send") as HTMLButtonElement;
const secretcancelbtn = document.getElementById("btn-secret-cancel") as HTMLButtonElement;

const slashpaletteel = document.getElementById("slash-palette") as HTMLElement;
const attachchipbarel = document.getElementById("attachment-chip-bar") as HTMLElement;

const formel = document.getElementById("bubble-form") as HTMLFormElement;
const attachbtn = document.getElementById("btn-attach-screen") as HTMLButtonElement;
const attachfilebtn = document.getElementById("btn-attach-file") as HTMLButtonElement;
const attachknowledgebtn = document.getElementById("btn-attach-knowledge") as HTMLButtonElement;
const attachmcpbtn = document.getElementById("btn-attach-mcp") as HTMLButtonElement;
const mcpactivecountel = document.getElementById("mcp-active-count") as HTMLElement;
const voicerecordbtn = document.getElementById("btn-voice-record") as HTMLButtonElement;
const voicerecordbar = document.getElementById("voice-record-bar") as HTMLElement;
const voicereclabel = document.getElementById("voice-rec-label") as HTMLElement;
const voicerectimer = document.getElementById("voice-rec-timer") as HTMLElement;
const voicewaveel = document.getElementById("voice-wave") as HTMLElement;
const voicerecprovidertag = document.getElementById("voice-rec-provider-tag") as HTMLElement;
const voicestopbtn = document.getElementById("btn-voice-stop") as HTMLButtonElement;
const voicecancelbtn = document.getElementById("btn-voice-cancel") as HTMLButtonElement;
const promptinput = document.getElementById("bubble-prompt-input") as HTMLTextAreaElement;
const sendbtn = document.getElementById("btn-send") as HTMLButtonElement;
const stopbtn = document.getElementById("btn-stop") as HTMLButtonElement;

const dropoverlayel = document.getElementById("bubble-drop-overlay") as HTMLElement;
const dropoverlaytitle = document.getElementById("drop-overlay-title") as HTMLElement;
const dropoverlaydesc = document.getElementById("drop-overlay-desc") as HTMLElement;
const dropoverlayslots = document.getElementById("drop-overlay-slots") as HTMLElement;

let ispinned = false;
let ispaused = false;
let attachscreen = false;
let attachknowledge = false;
let attachmcp = false;
let busy = false;
let isstreaming = false;
let activerequestid: string | null = null;
let hasfirstchunk = false;
let pendingMcpApproval: AiToolApprovalRequiredPayload | null = null;
let pendingMcpSecret: AiToolResultPayload | null = null;
/** F43: 승인 카드의 call_id → server_id (툴 오류 E26 배너의 [🔄 재시작] 대상 식별용) */
const mcpCallServerIds = new Map<string, string>();
/** F43: E26 배너 [🔄 재시작] 대상 서버 id */
let mcpRestartServerId: string | null = null;
/** F43: 스트림 중 툴 오류 E26 배너를 띄운 요청 id (완료 이벤트가 배너를 지우지 않도록) */
let mcpErrorRequestId: string | null = null;
let activeTtsMsgId: string | null = null;
let isWorkflowRunning = false;
let workflowAbortFlag = false;
let pendingRemoteGuardResolve: ((result: string | null) => void) | null = null;
let ispro = false;
let cantrial = true;
let selectedrole: AiRole = "general";
let customskills: CustomSkill[] = [];
let currentaisettings: AiSettingsView | null = null;
let todos: TodoItem[] = [];
let editingtodoid: string | null = null;
let messages: ChatMessageItem[] = [];
let attachments: ChatAttachment[] = [];
let pendingcapture: CaptureResult | null = null;
let lastsubmission: SubmissionSnapshot | null = null;
let pendingsecretsubmission: SubmissionSnapshot | null = null;

let sessionsstore: ChatSessionsStore = { version: 1, active_session_id: null, sessions: [] };
let activesessionid: string | null = null;

let slashitems: SlashCommandItem[] = [];
let slashactiveidx = 0;

let wellnesstimer: number | undefined;
let wellnesssnoozetimer: number | undefined;
let toasttimer: number | undefined;
let statuspilltimer: number | undefined;
let pomosnap: PomodoroSnapshot = {
  phase: "idle",
  running: false,
  remaining_secs: 25 * 60,
  total_secs: 25 * 60,
  completed_sessions: 0,
};

/** 설정 창을 열고 지정한 탭으로 전환한다. */
async function opensettingstab(tab: "ai" | "pro"): Promise<void> {
  await opensettingswindow();
  window.setTimeout(() => {
    void emit("settings-switch-tab", { tab });
  }, 120);
}

/** 남은 초를 MM:SS 문자열로 변환한다. */
function formatmmss(secs: number): string {
  const safe = Math.max(0, Math.floor(secs));
  const m = String(Math.floor(safe / 60)).padStart(2, "0");
  const s = String(safe % 60).padStart(2, "0");
  return `${m}:${s}`;
}

/** 바이트 크기를 읽기 쉬운 문자열로 포맷한다. */
function formatbytes(bytes: number): string {
  if (bytes < 1024) return `${bytes}B`;
  const kb = Math.round(bytes / 1024);
  if (kb < 1024) return `${kb}KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)}MB`;
}

/** 다중 줄 textarea 높이를 내용에 맞게 30px~88px 사이로 자동 조절한다. */
function resizeinput(): void {
  promptinput.style.height = "auto";
  const next = Math.min(88, Math.max(30, promptinput.scrollHeight));
  promptinput.style.height = `${next}px`;
}

/** 첨부된 캡처 이미지 미리보기 상태를 갱신한다. (F49 멀티 이미지 최대 4장 지원) */
let multiImages: CaptureResult[] = [];

function renderMultiImageTray(): void {
  const tray = document.getElementById("multi-image-tray");
  const countEl = document.getElementById("multi-image-count");
  const compareBtn = document.getElementById("btn-compare-run") as HTMLButtonElement | null;
  const grid = document.getElementById("multi-image-grid");
  if (!tray || !grid) return;

  if (multiImages.length === 0) {
    tray.hidden = true;
    grid.replaceChildren();
    return;
  }

  const maxAllowed = ispro ? 4 : 1;
  if (countEl) countEl.textContent = t("multi_img_count", { count: multiImages.length, max: maxAllowed });
  if (compareBtn) {
    compareBtn.textContent = t("btn_compare_run");
    compareBtn.hidden = multiImages.length < 2;
  }

  grid.replaceChildren();
  multiImages.forEach((cap, idx) => {
    const item = document.createElement("div");
    item.className = "multi-image-thumb";
    item.dataset.index = String(idx + 1);

    const img = document.createElement("img");
    img.src = cap.base64_png.startsWith("data:") ? cap.base64_png : `data:image/png;base64,${cap.base64_png}`;
    img.alt = cap.target_title || `Image ${idx + 1}`;

    const badge = document.createElement("span");
    badge.className = "thumb-idx";
    badge.textContent = String(idx + 1);

    const removeBtn = document.createElement("button");
    removeBtn.type = "button";
    removeBtn.className = "thumb-remove";
    removeBtn.textContent = "×";
    removeBtn.addEventListener("click", () => {
      multiImages.splice(idx, 1);
      pendingcapture = multiImages[0] ?? null;
      if (multiImages.length === 0) {
        capturepreviewimg.removeAttribute("src");
        capturepreviewtitle.textContent = "";
        capturepreviewel.hidden = true;
      } else {
        setpendingcapture(multiImages[0]);
      }
      renderMultiImageTray();
    });

    item.append(img, badge, removeBtn);
    grid.append(item);
  });

  tray.hidden = false;
}

function setpendingcapture(cap: CaptureResult | null): void {
  pendingcapture = cap;
  if (cap) {
    const maxAllowed = ispro ? 4 : 1;
    const already = multiImages.some((m) => m.base64_png === cap.base64_png);
    if (!already) {
      if (multiImages.length >= maxAllowed) {
        if (!ispro) {
          showprobanner();
        } else {
          showerror("E23:IMAGES_MAX_4");
        }
      } else {
        multiImages.push(cap);
      }
    }
    capturepreviewimg.src = cap.base64_png.startsWith("data:")
      ? cap.base64_png
      : `data:image/png;base64,${cap.base64_png}`;
    capturepreviewtitle.textContent = cap.target_title || t("bubble_target_active");
    capturepreviewel.hidden = false;
  } else {
    multiImages = [];
    capturepreviewimg.removeAttribute("src");
    capturepreviewtitle.textContent = "";
    capturepreviewel.hidden = true;
  }
  renderMultiImageTray();
}

/** 미니 토스트 표시 */
function showminitoast(text: string, durationMs = 2400): void {
  window.clearTimeout(toasttimer);
  toastel.textContent = text;
  toastel.hidden = false;
  toasttimer = window.setTimeout(() => {
    toastel.hidden = true;
  }, durationMs);
}

/** E10 비파괴 Pro 전환 배너 표시 */
function showprobanner(): void {
  protitleel.textContent = t("e10_title");
  prodescel.textContent = t("bubble_e10_desc");
  protrialbtn.textContent = t("e10_action_trial");
  protrialbtn.hidden = !cantrial;
  prosettingsbtn.textContent = t("e10_action_pro");
  probannerel.hidden = false;
  responseel.scrollTop = 0;
}

/** 프로바이더 표시 이름 */
function providerdisplayname(provider: AiProvider): string {
  switch (provider) {
    case "gemini":
      return t("ai_provider_gemini");
    case "openai":
      return t("ai_provider_openai");
    case "claude":
      return t("ai_provider_claude");
    case "ollama":
      return t("ai_provider_ollama");
    case "openai_compat":
      return t("ai_provider_openai_compat");
  }
}

/** 프로바이더가 사용 가능하도록 설정되었는지 확인 */
function isproviderconfigured(ai: AiSettingsView, p: AiProvider): boolean {
  const cfg = ai.provider_configs?.[p];
  if (!cfg) return false;
  if (p === "ollama") return Boolean(cfg.base_url?.trim());
  if (p === "openai_compat") return Boolean(cfg.base_url?.trim());
  return Boolean(cfg.has_api_key);
}

/** 상단 빠른 모델 전환 배지 갱신 */
function rendermodelswitcherpill(): void {
  if (!currentaisettings) return;
  const p = currentaisettings.provider;
  const cfg = currentaisettings.provider_configs?.[p];
  const configured = isproviderconfigured(currentaisettings, p);
  const kind = !configured
    ? "unconfigured"
    : p === "ollama"
      ? "local"
      : p === "openai_compat"
        ? "compat"
        : "cloud";
  modelswitcherdot.dataset.kind = kind;
  const modelName = cfg?.model?.trim() || PROVIDER_DEFAULT_MODELS[p] || providerdisplayname(p);
  modelswitcherlabel.textContent = configured ? modelName : `${providerdisplayname(p)} · ${t("model_unconfigured")}`;
}

/** V3 빠른 모델 전환 팝오버 렌더링 */
function rendermodelpopover(): void {
  modelpopoverel.replaceChildren();
  if (!currentaisettings) return;

  const anyConfigured = PROVIDER_ORDER.some((p) => isproviderconfigured(currentaisettings!, p));
  if (!anyConfigured) {
    const empty = document.createElement("p");
    empty.className = "session-empty-note";
    empty.textContent = t("model_empty_state");
    modelpopoverel.append(empty);
  }

  for (const p of PROVIDER_ORDER) {
    const cfg = currentaisettings.provider_configs?.[p];
    const configured = isproviderconfigured(currentaisettings, p);
    const active = currentaisettings.provider === p;

    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = `model-option${configured ? "" : " is-unconfigured"}`;
    btn.setAttribute("role", "option");
    btn.setAttribute("aria-selected", String(active));

    const left = document.createElement("div");
    left.className = "model-option-main";

    const dot = document.createElement("span");
    dot.className = "model-dot";
    dot.dataset.kind = !configured
      ? "unconfigured"
      : p === "ollama"
        ? "local"
        : p === "openai_compat"
          ? "compat"
          : "cloud";

    const name = document.createElement("span");
    name.className = "model-option-name";
    name.textContent = providerdisplayname(p);

    const sub = document.createElement("span");
    sub.className = "model-option-sub mono";
    sub.textContent = cfg?.model?.trim() || PROVIDER_DEFAULT_MODELS[p];

    left.append(dot, name, sub);

    const badge = document.createElement("span");
    badge.className = "model-option-badge";
    badge.textContent = !configured
      ? t("model_unconfigured")
      : p === "ollama"
        ? t("model_local_badge")
        : p === "openai_compat"
          ? t("model_compat_badge")
          : t("model_cloud_badge");

    btn.append(left, badge);
    btn.addEventListener("click", async () => {
      closeallpopovers();
      if (!configured) {
        void opensettingstab("ai");
        return;
      }
      if (!currentaisettings || currentaisettings.provider === p) return;
      try {
        const update = buildaiupdatefromview(currentaisettings, p);
        const saved = await saveaisettings(update);
        applyaisettingsstate(saved);
      } catch (err) {
        showerror(err);
      }
    });
    modelpopoverel.append(btn);
  }

  const footerBtn = document.createElement("button");
  footerBtn.type = "button";
  footerBtn.className = "popover-footer-btn";
  footerBtn.textContent = t("btn_open_provider_settings");
  footerBtn.addEventListener("click", () => {
    closeallpopovers();
    void opensettingstab("ai");
  });
  modelpopoverel.append(footerBtn);
}

/** AiSettingsView에서 프로바이더만 교체한 AiSettingsUpdateInput 생성 (기존 키 보존) */
function buildaiupdatefromview(view: AiSettingsView, nextProvider: AiProvider): AiSettingsUpdateInput {
  const configs = {} as Record<AiProvider, ProviderConfigUpdateInput>;
  for (const p of PROVIDER_ORDER) {
    const slot = view.provider_configs?.[p];
    configs[p] = {
      api_key_update: null,
      clear_api_key: false,
      model: slot?.model ?? "",
      base_url: slot?.base_url ?? (p === "ollama" ? "http://localhost:11434" : ""),
    };
  }
  return {
    provider: nextProvider,
    provider_configs: configs,
    bubble_shortcut: view.bubble_shortcut,
    ghost_shortcut: view.ghost_shortcut,
    ghost_opacity: view.ghost_opacity,
    quick_clipboard_shortcut: view.quick_clipboard_shortcut,
    quick_clipboard_action: view.quick_clipboard_action,
    note_file_path: view.note_file_path,
    webhook_url: view.webhook_url,
    daily_briefing_time: view.daily_briefing_time,
    knowledge_folders: view.knowledge_folders,
    save_chat_history: view.save_chat_history,
    ai_role: view.ai_role,
    custom_skills: view.custom_skills,
  };
}

/** 세션 버튼 라벨 갱신 */
function rendersessionswitcherpill(): void {
  const current = sessionsstore.sessions.find((s) => s.id === activesessionid);
  const rawTitle = current?.title?.trim() || t("bubble_btn_new_chat");
  sessionswitchertitle.textContent = rawTitle.length > 14 ? `${rawTitle.slice(0, 14)}…` : rawTitle;
  const maxLabel = ispro ? 20 : 1;
  sessionswitchercount.textContent = `${sessionsstore.sessions.length}/${maxLabel}`;
}

/** V2 다중 세션 드롭다운 렌더링 */
function rendersessionpopover(): void {
  sessionlistel.replaceChildren();
  const query = sessionsearchinput.value.trim().toLowerCase();
  const list = query
    ? sessionsstore.sessions.filter(
        (s) =>
          s.title.toLowerCase().includes(query) ||
          s.messages.some((m) => m.content.toLowerCase().includes(query)),
      )
    : sessionsstore.sessions;

  if (currentaisettings && !currentaisettings.save_chat_history) {
    const notice = document.createElement("p");
    notice.className = "session-empty-note";
    notice.textContent = t("session_save_off_notice");
    sessionlistel.append(notice);
  } else if (list.length === 0) {
    const empty = document.createElement("p");
    empty.className = "session-empty-note";
    empty.textContent = query ? t("session_search_empty") : t("session_empty");
    sessionlistel.append(empty);
  } else {
    for (const sess of list) {
      const row = document.createElement("div");
      row.className = "session-item";
      row.setAttribute("role", "option");
      row.setAttribute("aria-selected", String(sess.id === activesessionid));

      const selectBtn = document.createElement("button");
      selectBtn.type = "button";
      selectBtn.className = "session-item-btn";
      const titleEl = document.createElement("span");
      titleEl.className = "session-item-title";
      titleEl.textContent = sess.title || t("bubble_btn_new_chat");
      const metaEl = document.createElement("span");
      metaEl.className = "session-item-meta";
      metaEl.textContent = t("session_msg_count", { count: sess.messages.length });
      selectBtn.append(titleEl, metaEl);
      selectBtn.addEventListener("click", () => {
        loadsessionintoui(sess);
        closeallpopovers();
      });

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.className = "session-del-btn";
      delBtn.textContent = "🗑";
      delBtn.setAttribute("aria-label", t("session_delete_aria", { title: sess.title }));
      delBtn.addEventListener("click", async (ev) => {
        ev.stopPropagation();
        try {
          sessionsstore = await deletechatsession(sess.id);
          if (activesessionid === sess.id) {
            const next = sessionsstore.sessions[0] ?? null;
            if (next) loadsessionintoui(next);
            else startnewemptysession();
          }
          rendersessionswitcherpill();
          rendersessionpopover();
        } catch (err) {
          showerror(err);
        }
      });

      row.append(selectBtn, delBtn);
      sessionlistel.append(row);
    }
  }

  if (!ispro) {
    sessionfooterel.textContent = t("session_free_footer");
    sessionfooterel.hidden = false;
  } else {
    sessionfooterel.hidden = true;
  }
}

/** 세션 데이터를 현재 스레드에 로드 */
function loadsessionintoui(sess: ChatSession): void {
  activesessionid = sess.id;
  messages = sess.messages.map((m) => ({
    id: m.id,
    role: m.role,
    content: m.content,
    created_at: m.created_at,
    targetTitle: m.target_title ?? null,
    aiRole: m.ai_role ?? null,
    provider: m.provider ?? null,
    model: m.model ?? null,
    aborted: Boolean(m.aborted),
    sources: m.sources ?? [],
    attachmentNames: m.attachment_names ?? [],
    toolCalls: m.tool_calls ?? [],
    workflowName: m.workflow_name ?? null,
  }));
  rendersessionswitcherpill();
  renderchatthread();
}

/** 새 빈 대화 시작 (기존 세션은 디스크 보존) */
function startnewemptysession(): void {
  activesessionid = null;
  messages = [];
  errorel.hidden = true;
  rendersessionswitcherpill();
  renderchatthread();
}

/** P15: 비저장 안내 토스트를 이미 띄운 세션 ID (세션당 1회) */
const skipsavenoticedsessions = new Set<string>();

/** 현재 스레드를 백엔드 chat_sessions.json에 저장 */
async function persistactivesession(): Promise<void> {
  if (messages.length === 0) return;
  if (currentaisettings && !currentaisettings.save_chat_history) return;
  const nowSec = Math.floor(Date.now() / 1000);
  const firstUser = messages.find((m) => m.role === "user")?.content?.trim() || "";
  const title = (firstUser || messages[0]?.content?.trim() || t("bubble_btn_new_chat")).slice(0, 40);
  const id = activesessionid ?? `sess_${Date.now()}_${Math.random().toString(36).slice(2, 6)}`;
  activesessionid = id;

  const existing = sessionsstore.sessions.find((s) => s.id === id);
  const sessionPayload: ChatSession = {
    id,
    title,
    created_at: existing?.created_at ?? nowSec,
    updated_at: nowSec,
    messages: messages.slice(-MAX_SESSION_MESSAGES).map<ChatMessageRecord>((m) => ({
      id: m.id,
      role: m.role,
      content: m.content,
      created_at: m.created_at,
      target_title: m.targetTitle ?? null,
      ai_role: m.aiRole ?? null,
      provider: m.provider ?? null,
      model: m.model ?? null,
      aborted: Boolean(m.aborted),
      sources: m.sources ?? [],
      attachment_names: m.attachmentNames ?? [],
      tool_calls: m.toolCalls && m.toolCalls.length > 0 ? m.toolCalls : undefined,
      workflow_name: m.workflowName ?? undefined,
    })),
  };

  try {
    sessionsstore = await savechatsession(sessionPayload, true);
    // P15: 비Pro가 Pro 20세션 만석에서 새 대화를 저장하려 한 경우 세션당 1회 안내
    if (sessionsstore.skipped_save_non_destructive === true && !skipsavenoticedsessions.has(id)) {
      skipsavenoticedsessions.add(id);
      showminitoast(t("s11_session_not_saved_pro_full"), 3200);
    }
    rendersessionswitcherpill();
  } catch {
    // 저장 실패 시 메모리 스레드는 유지
  }
}

/** 열린 모든 팝오버 닫기 */
function closeallpopovers(): void {
  slashpaletteel.hidden = true;
  promptinput.setAttribute("aria-activedescendant", "");
  sessionpopoverel.hidden = true;
  sessionswitcherbtn.setAttribute("aria-expanded", "false");
  modelpopoverel.hidden = true;
  modelswitcherbtn.setAttribute("aria-expanded", "false");
  exportpopoverel.hidden = true;
  sessionexportbtn.setAttribute("aria-expanded", "false");
}

/** 첨부 칩 바 렌더링 */
function renderattachmentchips(): void {
  attachchipbarel.replaceChildren();
  if (attachments.length === 0) {
    attachchipbarel.hidden = true;
    return;
  }
  attachchipbarel.hidden = false;

  attachments.forEach((att, idx) => {
    const chip = document.createElement("span");
    chip.className = "attach-chip";
    chip.dataset.kind = att.kind;
    if (att.kind === "office" && att.doc_type) {
      chip.dataset.docType = att.doc_type;
    }

    const icon =
      att.kind === "clipboard"
        ? "📋"
        : att.kind === "image"
          ? "🖼"
          : att.kind === "office" && att.doc_type === "xlsx"
            ? "📊"
            : "📄";
    const iconSpan = document.createElement("span");
    iconSpan.setAttribute("aria-hidden", "true");
    iconSpan.textContent = icon;

    const nameSpan = document.createElement("span");
    nameSpan.className = "attach-chip-name";
    nameSpan.textContent = att.name;

    const metaSpan = document.createElement("span");
    metaSpan.className = "attach-chip-meta mono";
    if (att.kind === "clipboard") {
      metaSpan.textContent = `(${att.text_content?.length ?? att.size_bytes})`;
    } else if (att.kind === "office") {
      const parts: string[] = [];
      if (att.page_or_sheet_count && att.doc_type === "pdf") {
        parts.push(t("attach_office_pages", { count: att.page_or_sheet_count }));
      } else if (att.page_or_sheet_count && att.doc_type === "xlsx") {
        parts.push(t("attach_office_sheets", { count: att.page_or_sheet_count }));
      } else {
        parts.push(formatbytes(att.size_bytes));
      }
      if ((att.text_content?.length ?? 0) >= 12000) {
        parts.push(t("attach_office_excerpt"));
      }
      metaSpan.textContent = `· ${parts.join(" · ")}`;
    } else {
      metaSpan.textContent = `(${formatbytes(att.size_bytes)})`;
    }

    const rmBtn = document.createElement("button");
    rmBtn.type = "button";
    rmBtn.className = "attach-chip-remove";
    rmBtn.textContent = "×";
    rmBtn.setAttribute("aria-label", t("attach_remove_aria", { name: att.name }));
    rmBtn.addEventListener("click", () => {
      attachments.splice(idx, 1);
      renderattachmentchips();
    });

    chip.append(iconSpan, nameSpan, metaSpan, rmBtn);
    attachchipbarel.append(chip);
  });
}

/** 첨부 항목 추가 (Free 1개 / Pro 3개 제한) */
function tryaddattachment(att: ChatAttachment): boolean {
  const maxAllowed = ispro ? 3 : 1;
  if (attachments.length >= maxAllowed) {
    if (!ispro) {
      showprobanner();
    } else {
      showerror("E23:ATTACHMENTS_MAX_3");
    }
    return false;
  }
  attachments.push(att);
  renderattachmentchips();
  return true;
}

let lastAttachedPdfPath = "";

/** 파일 경로로 첨부 읽기 */
async function attachfilepath(path: string): Promise<void> {
  const maxAllowed = ispro ? 3 : 1;
  if (attachments.length >= maxAllowed) {
    if (!ispro) showprobanner();
    else showerror("E23:ATTACHMENTS_MAX_3");
    return;
  }
  if (path.toLowerCase().endsWith(".pdf")) {
    lastAttachedPdfPath = path;
  }
  try {
    const att = await readattachmentfile(path);
    tryaddattachment(att);
  } catch (err) {
    const msg = String(err);
    if (msg.startsWith("E25:") && path.toLowerCase().endsWith(".pdf")) {
      const fileName = path.split(/[/\\]/).pop() ?? path;
      ocrHil.open(path, fileName, 0);
      return;
    }
    showerror(err);
  }
}

/** 역할 선택기 활성 상태 렌더링 */
function renderroles(): void {
  for (const pill of rolepills) {
    const role = pill.dataset.role as AiRole;
    pill.setAttribute("aria-checked", String(role === selectedrole));
    const labelel = pill.querySelector<HTMLElement>("[data-role-label]");
    if (labelel && role in ROLE_LABEL_KEYS) {
      labelel.textContent = t(ROLE_LABEL_KEYS[role]);
    }
  }
}

/** 커스텀 퀵 스킬 칩 렌더링 (0개일 때는 설정 이동 칩 1개) */
function rendercustomskills(): void {
  customskillsel.replaceChildren();
  if (customskills.length === 0) {
    const setupbtn = document.createElement("button");
    setupbtn.type = "button";
    setupbtn.className = "chip-btn chip-btn--setup";
    setupbtn.textContent = t("bubble_custom_skill_setup");
    setupbtn.addEventListener("click", () => {
      void opensettingstab("ai");
    });
    customskillsel.append(setupbtn);
    return;
  }

  for (const skill of customskills.slice(0, 4)) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "chip-btn chip-btn--custom";
    btn.textContent = `⚡ ${skill.label}`;
    btn.title = skill.prompt;
    btn.disabled = busy;
    btn.addEventListener("click", () => {
      if (!ispro) {
        showprobanner();
        return;
      }
      const cap = pendingcapture;
      if (cap) setpendingcapture(null);
      void runai("chat", {
        prompt: skill.label,
        custom_prompt: skill.prompt,
        imageBase64: cap?.base64_png,
        targetTitle: cap?.target_title,
      });
    });
    customskillsel.append(btn);
  }
}

/** Quick Todo 목록 및 카운트 렌더링 (인라인 수정 & 완료 비우기 포함) */
function rendertodos(): void {
  const donecount = todos.filter((item) => item.done).length;
  todocountpill.textContent =
    todos.length === 0
      ? t("bubble_todo_empty_count")
      : t("bubble_todo_count", { done: donecount, total: todos.length });
  todocleardonebtn.disabled = donecount === 0;

  todolistel.replaceChildren();
  if (todos.length === 0) {
    const emptyLi = document.createElement("li");
    emptyLi.className = "todo-empty-msg";
    emptyLi.textContent = t("todo_empty_list");
    todolistel.append(emptyLi);
    return;
  }

  for (const item of todos) {
    const li = document.createElement("li");
    li.className = "todo-item";
    li.dataset.done = String(item.done);

    const checkbox = document.createElement("input");
    checkbox.type = "checkbox";
    checkbox.checked = item.done;
    checkbox.setAttribute("aria-label", t("bubble_todo_done_aria", { text: item.text }));
    checkbox.addEventListener("change", () => {
      const next = todos.map((entry) =>
        entry.id === item.id ? { ...entry, done: checkbox.checked } : entry,
      );
      void committodos(next);
    });

    if (editingtodoid === item.id) {
      const editInput = document.createElement("input");
      editInput.type = "text";
      editInput.className = "todo-edit-input";
      editInput.maxLength = 120;
      editInput.value = item.text;
      editInput.setAttribute("aria-label", t("todo_edit_aria"));

      const saveEdit = () => {
        const trimmed = editInput.value.trim();
        editingtodoid = null;
        if (!trimmed) {
          editInput.setAttribute("aria-invalid", "true");
          showerror("E19:TODO_EMPTY");
          rendertodos();
          return;
        }
        if (trimmed === item.text) {
          rendertodos();
          return;
        }
        const next = todos.map((entry) =>
          entry.id === item.id ? { ...entry, text: trimmed } : entry,
        );
        void committodos(next);
      };

      editInput.addEventListener("keydown", (e) => {
        if (e.isComposing || e.keyCode === 229) return;
        if (e.key === "Enter") {
          e.preventDefault();
          saveEdit();
        } else if (e.key === "Escape") {
          // ①~③ 단계(스트리밍·E24·팝오버)가 우선이므로 전역 Esc 핸들러로 넘긴다 (V34)
          if (
            isstreaming ||
            !secretguardbar.hidden ||
            !slashpaletteel.hidden ||
            !sessionpopoverel.hidden ||
            !modelpopoverel.hidden
          ) {
            return;
          }
          e.preventDefault();
          e.stopPropagation();
          editingtodoid = null;
          rendertodos();
        }
      });
      editInput.addEventListener("blur", () => {
        if (editingtodoid === item.id) {
          editingtodoid = null;
          rendertodos();
        }
      });

      li.append(checkbox, editInput);
      todolistel.append(li);
      window.requestAnimationFrame(() => {
        editInput.focus();
        editInput.select();
      });
      continue;
    }

    const span = document.createElement("span");
    span.className = "todo-item-text";
    span.textContent = item.text;
    span.addEventListener("dblclick", () => {
      if (!ispro) {
        showprobanner();
        return;
      }
      editingtodoid = item.id;
      rendertodos();
    });

    const editbtn = document.createElement("button");
    editbtn.type = "button";
    editbtn.className = "todo-edit-btn";
    editbtn.textContent = "✎";
    editbtn.title = t("todo_edit_btn_title");
    editbtn.setAttribute("aria-label", t("todo_edit_aria"));
    editbtn.addEventListener("click", () => {
      if (!ispro) {
        showprobanner();
        return;
      }
      editingtodoid = item.id;
      rendertodos();
    });

    const delbtn = document.createElement("button");
    delbtn.type = "button";
    delbtn.className = "todo-del-btn";
    delbtn.textContent = "✕";
    delbtn.setAttribute("aria-label", t("bubble_todo_delete_aria", { text: item.text }));
    delbtn.addEventListener("click", () => {
      const next = todos.filter((entry) => entry.id !== item.id);
      void committodos(next);
    });

    li.append(checkbox, span, editbtn, delbtn);
    todolistel.append(li);
  }
}

/** Todo 변경 저장 (E10 / E19 처리, 실패 시 기존 목록 보존) */
async function committodos(next: TodoItem[]): Promise<void> {
  try {
    const saved = await savetodos(next);
    todos = saved;
    rendertodos();
  } catch (err) {
    rendertodos();
    const msg = err instanceof Error ? err.message : String(err);
    if (msg.startsWith("E10:")) {
      showprobanner();
    } else {
      showerror(err);
    }
  }
}

/** 대화 스레드 렌더링 */
function renderchatthread(): void {
  newchatbtn.disabled = messages.length === 0 || busy;
  sessionexportbtn.disabled = messages.length === 0 || busy;
  if (messages.length === 0) {
    chatthreadel.replaceChildren();
    chatthreadel.hidden = true;
    placeholderel.hidden = false;
    return;
  }

  placeholderel.hidden = true;
  chatthreadel.hidden = false;
  chatthreadel.replaceChildren();

  for (const msg of messages) {
    const card = document.createElement("article");
    card.className = `chat-msg chat-msg--${msg.role}`;

    if (msg.role === "user") {
      const head = document.createElement("div");
      head.className = "chat-msg-head";
      head.textContent = t("bubble_user_label");

      const body = document.createElement("div");
      body.textContent = msg.content;
      card.append(head, body);

      if (msg.attachmentNames && msg.attachmentNames.length > 0) {
        const attRow = document.createElement("div");
        attRow.className = "msg-sources-row";
        for (const name of msg.attachmentNames) {
          const b = document.createElement("span");
          b.className = "source-badge";
          b.textContent = `📎 ${name}`;
          attRow.append(b);
        }
        card.append(attRow);
      }
    } else {
      const head = document.createElement("div");
      head.className = "chat-msg-head";

      const namelabel = document.createElement("span");
      namelabel.textContent = `🐾 ${t("bubble_assistant_label")}`;
      head.append(namelabel);

      if (msg.aiRole && msg.aiRole in ROLE_LABEL_KEYS) {
        const rolebadge = document.createElement("span");
        rolebadge.className = "chat-role-badge";
        rolebadge.textContent = t(ROLE_LABEL_KEYS[msg.aiRole as AiRole]);
        head.append(rolebadge);
      }

      if (msg.targetTitle) {
        const targetbadge = document.createElement("span");
        targetbadge.className = "target-badge";
        targetbadge.textContent = msg.targetTitle;
        head.append(targetbadge);
      }

      if (msg.aborted) {
        const abortbadge = document.createElement("span");
        abortbadge.className = "msg-aborted-badge";
        abortbadge.textContent = t("badge_aborted");
        head.append(abortbadge);
      } else if (!msg.streaming) {
        const donebadge = document.createElement("span");
        donebadge.className = "chat-done-badge";
        donebadge.textContent = t("bubble_msg_done_badge");
        head.append(donebadge);
      }

      if (msg.fallbackFrom && msg.routedProvider) {
        const routeBadge = document.createElement("span");
        routeBadge.className = "msg-routing-badge";
        routeBadge.textContent = t("routing_fallback_badge", {
          from: msg.fallbackFrom,
          to: msg.routedProvider,
        });
        head.append(routeBadge);
      }

      // F43 접이식 MCP 툴 결과 배지
      if (msg.toolCalls && msg.toolCalls.length > 0) {
        for (const tc of msg.toolCalls) {
          const det = document.createElement("details");
          det.className = "mcp-result-badge";
          det.dataset.status = tc.status;

          const sum = document.createElement("summary");
          const icon = tc.status === "approved" ? "✓" : tc.status === "rejected" ? "✕" : "!";
          const titleSpan = document.createElement("span");
          titleSpan.textContent = `${icon} ${tc.server_name} · ${tc.tool_name}`;
          const statusSpan = document.createElement("span");
          statusSpan.className = "mcp-result-status";
          statusSpan.textContent =
            tc.status === "approved"
              ? t("mcp_result_approved")
              : tc.status === "rejected"
                ? t("mcp_result_rejected")
                : t("mcp_result_error");
          sum.append(titleSpan, statusSpan);
          det.append(sum);

          const body = document.createElement("div");
          body.className = "mcp-result-body";
          if (tc.arguments_preview) {
            const argLbl = document.createElement("span");
            argLbl.textContent = t("mcp_result_args_label");
            const argPre = document.createElement("pre");
            argPre.className = "mcp-result-pre mono";
            argPre.textContent = tc.arguments_preview;
            body.append(argLbl, argPre);
          }
          if (tc.output_preview) {
            const outLbl = document.createElement("span");
            outLbl.textContent = t("mcp_result_output_label");
            const outPre = document.createElement("pre");
            outPre.className = "mcp-result-pre mono";
            outPre.textContent = tc.output_preview;
            body.append(outLbl, outPre);
          }
          det.append(body);
          card.append(det);
        }
      }

      const mdbody = document.createElement("div");
      rendersafemarkdown(mdbody, msg.content);
      if (msg.streaming) {
        const cursor = document.createElement("span");
        cursor.className = "stream-cursor";
        cursor.setAttribute("aria-hidden", "true");
        mdbody.append(cursor);
      }

      card.append(head, mdbody);

      // 참고 출처 배지 (F39, F42 page_or_sheet)
      if (!msg.streaming && msg.sources && msg.sources.length > 0) {
        const srcRow = document.createElement("div");
        srcRow.className = "msg-sources-row";
        for (const src of msg.sources) {
          const btn = document.createElement("button");
          btn.type = "button";
          btn.className = "source-badge";
          const icon = src.kind === "note" ? "📝" : "📎";
          btn.append(document.createTextNode(`${icon} ${t("source_ref_prefix")} ${src.label}`));
          if (src.page_or_sheet) {
            const loc = document.createElement("span");
            loc.className = "source-loc mono";
            loc.textContent = src.page_or_sheet;
            btn.append(loc);
          }
          if (src.file_path) {
            btn.title = t("source_open_title", { path: src.file_path });
            btn.addEventListener("click", () => {
              void openlocalsource(src.file_path!).catch(showerror);
            });
          } else {
            btn.disabled = true;
          }
          srcRow.append(btn);
        }
        card.append(srcRow);
      }

      if (!msg.streaming) {
        const actions = document.createElement("div");
        actions.className = "chat-msg-actions";

        const copybtn = document.createElement("button");
        copybtn.type = "button";
        copybtn.className = "copy-btn";
        copybtn.textContent = t("bubble_btn_copy");
        copybtn.addEventListener("click", () => {
          void setclipboardtext(msg.content).then(() => {
            copybtn.textContent = t("bubble_copied");
            window.setTimeout(() => {
              copybtn.textContent = t("bubble_btn_copy");
            }, 1500);
          });
        });

        const notebtn = document.createElement("button");
        notebtn.type = "button";
        notebtn.className = "copy-btn";
        notebtn.textContent = t("bubble_btn_save_note");
        notebtn.addEventListener("click", () => {
          void opennotepreview({
            title: msg.targetTitle || extractdefaultnotetitle(msg.content),
            content: msg.content,
          });
        });

        const todobtn = document.createElement("button");
        todobtn.type = "button";
        todobtn.className = "copy-btn";
        todobtn.textContent = t("bubble_btn_extract_todo");
        todobtn.addEventListener("click", async () => {
          todobtn.disabled = true;
          try {
            const extracted = await extractactionitems(msg.content);
            const existing = new Set(todos.map((item) => item.text.trim().toLowerCase()));
            const added: TodoItem[] = [];
            for (const text of extracted) {
              if (todos.length + added.length >= 30) break;
              if (!existing.has(text.trim().toLowerCase())) {
                existing.add(text.trim().toLowerCase());
                added.push({
                  id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
                  text,
                  done: false,
                  created_at: Math.floor(Date.now() / 1000),
                });
              }
            }
            if (added.length === 0) {
              showminitoast(t("bubble_todo_none_extracted"));
              return;
            }
            todos = [...todos, ...added];
            await savetodos(todos);
            rendertodos();
            applychatfocusmode(false);
            todotogglebtn.setAttribute("aria-expanded", "true");
            todobodyel.hidden = false;
            showminitoast(t("bubble_todo_extracted_toast", { count: added.length }));
          } catch (err) {
            showerror(err);
          } finally {
            todobtn.disabled = false;
          }
        });

        if (currentaisettings?.voice?.tts_enabled !== false) {
          const ttsBtn = document.createElement("button");
          ttsBtn.type = "button";
          ttsBtn.className = "msg-tts-btn";
          const playingThis = activeTtsMsgId === msg.id;
          ttsBtn.setAttribute("aria-pressed", String(playingThis));
          ttsBtn.textContent = playingThis ? t("tts_stop_btn") : t("tts_read_btn");
          ttsBtn.title = t("tts_local_badge");
          ttsBtn.addEventListener("click", () => {
            if (activeTtsMsgId === msg.id) {
              stopLocalTts();
              activeTtsMsgId = null;
              renderchatthread();
              return;
            }
            activeTtsMsgId = msg.id;
            renderchatthread();
            const ok = speakLocalTts(msg.content, {
              voiceName: currentaisettings?.voice?.tts_voice || undefined,
              rate: currentaisettings?.voice?.tts_rate ?? 1.0,
              onEnd: () => {
                if (activeTtsMsgId === msg.id) {
                  activeTtsMsgId = null;
                  renderchatthread();
                }
              },
              onError: () => {
                if (activeTtsMsgId === msg.id) {
                  activeTtsMsgId = null;
                  renderchatthread();
                }
              },
            });
            if (!ok) {
              activeTtsMsgId = null;
              renderchatthread();
            }
          });
          actions.append(ttsBtn);
        }

        actions.append(copybtn, notebtn, todobtn);
        card.append(actions);
      }
    }

    chatthreadel.append(card);
  }

  responseel.scrollTop = responseel.scrollHeight;
}

/** 현재 언어에 맞춰 말풍선 UI 텍스트를 갱신한다. */
function applybubblei18n(): void {
  titleel.textContent = t("bubble_title");
  draggripel.title = t("bubble_drag_grip_title");
  quickresizetogglebtn.title = t("bubble_resize_toggle_title");
  menubarel.setAttribute("aria-label", t("bubble_menubar_aria"));
  modelswitcherbtn.setAttribute("aria-label", t("model_switcher_aria"));
  modelpopoverel.setAttribute("aria-label", t("model_switcher_aria"));
  sessionswitcherbtn.setAttribute("aria-label", t("session_switcher_aria"));
  sessionpopoverel.setAttribute("aria-label", t("session_switcher_aria"));
  sessionsearchinput.placeholder = t("session_search_placeholder");
  sessionlistel.setAttribute("aria-label", t("session_list_aria"));

  newchatbtn.textContent = t("bubble_btn_new_chat");
  quicknotelabel.textContent = t("bubble_note_panel_btn");
  quicknotepanelbtn.title = t("bubble_note_panel_title");
  focuschatlabel.textContent = t("bubble_focus_chat_btn");
  focuschatbtn.title = t("bubble_focus_chat_title");
  quickghostlabel.textContent = t("bubble_ghost_btn");
  quickghostbtn.title = t("bubble_ghost_title");
  quickpinbtn.title = t("bubble_quick_pin");
  quickpinlabel.textContent = ispinned ? t("bubble_pin_on") : t("bubble_pin_off");
  quickpausebtn.title = ispaused ? t("bubble_quick_pause_off") : t("bubble_quick_pause_on");
  quickspotlightbtn.title = t("bubble_quick_spotlight");
  pomotogglebtn.title = pomosnap.running ? t("bubble_quick_pomo_pause") : t("bubble_quick_pomo_start");
  pomoresetbtn.title = t("bubble_quick_pomo_reset");
  quicksettingsbtn.title = t("bubble_quick_settings");
  quickclosebtn.title = t("bubble_quick_close");

  wellnessmsgel.textContent = t("bubble_wellness_msg");
  wellnessokbtn.textContent = t("bubble_wellness_ok");
  wellnesssnoozebtn.textContent = t("bubble_wellness_snooze");

  briefingmsgel.textContent = t("bubble_briefing_msg");
  briefingnowbtn.textContent = t("bubble_briefing_now");
  briefingdismissbtn.textContent = t("bubble_briefing_dismiss");

  captureregionbtn.textContent = t("bubble_btn_select_region_window");
  capturecurrentbtn.textContent = t("bubble_btn_current_screen");
  captureclearbtn.title = t("bubble_preview_clear");

  roleselectorel.setAttribute("aria-label", t("bubble_role_aria"));
  renderroles();

  screenanalyzelabel.textContent = t("bubble_btn_screen");
  chiptranslate.textContent = t("bubble_chip_translate");
  chipsummarize.textContent = t("bubble_chip_summarize");
  chipexplain.textContent = t("bubble_chip_explain_error");
  chippolish.textContent = t("bubble_chip_polish");
  chiporganize.textContent = t("bubble_chip_organize");
  rendercustomskills();

  todotitlelabel.textContent = t("bubble_todo_title");
  dailybriefingbtn.textContent = t("btn_daily_briefing");
  todoinput.placeholder = t("bubble_todo_placeholder");
  todoaddbtn.textContent = t("bubble_todo_add");
  todocleardonebtn.textContent = t("btn_todo_clear_done");
  rendertodos();

  placeholderel.textContent = ispro ? t("bubble_empty_hint_pro") : t("bubble_empty_hint_free");
  thinkinglabelel.textContent = t("bubble_thinking");
  errorretrybtn.textContent = t("btn_retry");
  errorsettingsbtn.textContent = t("bubble_btn_open_settings");
  errordiagcodeel.title = t("diag_code_copy_title");

  secretguardtitle.textContent = `⚠ ${t("e24_title")}`;
  secretguarddesc.textContent = t("e24_desc");
  secretmasksendbtn.textContent = t("e24_mask_send");
  secretrawsendbtn.textContent = t("e24_raw_send");
  secretcancelbtn.textContent = t("e24_cancel");

  slashpaletteel.setAttribute("aria-label", t("slash_palette_aria"));
  attachchipbarel.setAttribute("aria-label", t("attach_bar_aria"));

  attachbtn.title = t("bubble_attach_screen");
  attachfilebtn.title = t("attach_file_title");
  attachknowledgebtn.title = t("attach_knowledge_title");
  updateMcpToggleUi();
  voicerecordbtn.title = t("bubble_btn_voice_title");
  voicestopbtn.textContent = t("voice_stop_btn");
  voicecancelbtn.textContent = t("voice_cancel_btn");

  sessionexportbtn.textContent = t("bubble_btn_export");
  exportmdlabel.textContent = t("export_md_label");
  exportjsonlabel.textContent = t("export_json_label");
  exportalllabel.textContent = t("export_all_label");
  wfstopbtn.textContent = t("wf_stop_btn");

  officewarntitle.textContent = t("office_warn_title");
  officewarndesc.textContent = t("ai_err_e25");
  btne25capture.textContent = t("office_warn_capture_btn");
  btne25close.textContent = t("office_warn_close");

  mcphilheading.textContent = t("mcp_hil_heading");
  mcpapprovebtn.textContent = t("mcp_hil_approve");
  mcprejectbtn.textContent = t("mcp_hil_reject");
  mcphileschint.textContent = t("mcp_hil_esc_hint");

  promptinput.placeholder = t("bubble_input_placeholder");
  promptinput.setAttribute("aria-label", t("bubble_input_aria"));
  sendbtn.textContent = t("bubble_btn_send");
  stopbtn.textContent = t("btn_stop_stream");

  dropoverlaytitle.textContent = t("drop_overlay_title");
  dropoverlaydesc.textContent = t("bubble_drop_desc_v06");

  notesidepane.setAttribute("aria-label", t("note_pane_aria"));
  notepanetitleel.textContent = t("note_pane_title");
  noteprofileselect.setAttribute("aria-label", t("note_profile_aria"));
  optnotedefault.textContent = t("note_profile_default");
  optnotework.textContent = t("note_profile_work");
  optnotedev.textContent = t("note_profile_dev");
  optnotemeeting.textContent = t("note_profile_meeting");
  noteopenfilebtn.title = t("note_open_file_title");
  noteopenfolderbtn.title = t("note_open_folder_title");
  notepaneclosebtn.title = t("note_pane_close_title");
  tabnotecompose.textContent = t("note_tab_compose");
  tabnotehistory.textContent = t("note_tab_history");
  labelnotedrafttitle.textContent = t("note_title_label");
  notedrafttitle.placeholder = t("note_title_placeholder");
  labelnotedraftcontent.textContent = t("note_content_label");
  notedraftcontent.placeholder = t("note_content_placeholder");
  labelnoteformatpreview.textContent = t("note_preview_label");
  notewebhookbtn.textContent = t("note_btn_webhook");
  notewebhookbtn.title = t("note_btn_webhook_title");
  notecancelbtn.textContent = t("btn_cancel");
  noteconfirmsavebtn.textContent = t("note_btn_save");
  notehistorysearch.placeholder = t("note_history_search_placeholder");

  if (resizehandlenw) resizehandlenw.title = t("resize_nw_title");
  if (resizehandlee) resizehandlee.title = t("resize_e_title");
  if (resizehandles) resizehandles.title = t("resize_s_title");
  if (resizehandlese) resizehandlese.title = t("resize_se_title");

  rendermodelswitcherpill();
  rendersessionswitcherpill();
  renderchatthread();
}

/** 포모도로 퀵 액션 버튼 상태를 동기화한다. */
function renderpomocontrol(snap: PomodoroSnapshot): void {
  pomosnap = snap;
  pomogroupel.dataset.running = String(snap.running);
  pomogroupel.dataset.phase = snap.phase;
  pomoiconel.textContent = snap.running ? "⏸" : "▶";
  pomotimeel.textContent = formatmmss(snap.remaining_secs);
  pomotogglebtn.title = snap.running ? t("bubble_quick_pomo_pause") : t("bubble_quick_pomo_start");
}

/** 요청 중 상태 알약 토글 */
function setstatuspill(state: "idle" | "busy" | "done"): void {
  window.clearTimeout(statuspilltimer);
  if (state === "idle") {
    bubblestatuspill.hidden = true;
    bubblestatuspill.removeAttribute("data-status");
    bubblestatuspill.textContent = "";
    return;
  }
  bubblestatuspill.dataset.status = state;
  bubblestatuspill.textContent = state === "busy" ? t("bubble_status_busy") : t("bubble_status_done");
  bubblestatuspill.hidden = false;
  if (state === "done") {
    statuspilltimer = window.setTimeout(() => {
      bubblestatuspill.hidden = true;
    }, 4500);
  }
}

function setbusy(next: boolean, streaming = false): void {
  busy = next;
  isstreaming = streaming;
  responseel.setAttribute("aria-busy", String(streaming));
  if (next) {
    setstatuspill("busy");
  }
  screenanalyzebtn.disabled = next;
  captureregionbtn.disabled = next;
  capturecurrentbtn.disabled = next;
  dailybriefingbtn.disabled = next;
  sendbtn.hidden = streaming;
  sendbtn.disabled = next;
  stopbtn.hidden = !streaming;
  newchatbtn.disabled = next || messages.length === 0;
  for (const chip of actionchips) {
    chip.disabled = next;
  }
  for (const btn of customskillsel.querySelectorAll<HTMLButtonElement>("button")) {
    btn.disabled = next;
  }
}

/** 응답 영역을 로딩 상태로 전환 */
function showloading(): void {
  placeholderel.hidden = true;
  errorel.hidden = true;
  loadingel.hidden = false;
  responseel.scrollTop = responseel.scrollHeight;
}

/** 단발 완료 답변 추가 (포모도로 코칭 등) */
function pushassistantmessage(
  text: string,
  targetTitle?: string | null,
  userLabel?: string,
  roleUsed?: AiRole | string | null,
): void {
  loadingel.hidden = true;
  errorel.hidden = true;
  setstatuspill("done");

  if (!ispro) {
    messages = [];
  }

  const nowSec = Math.floor(Date.now() / 1000);
  if (userLabel) {
    messages.push({
      id: `m_${Date.now()}_u`,
      role: "user",
      content: userLabel,
      created_at: nowSec,
    });
  }
  messages.push({
    id: `m_${Date.now()}_a`,
    role: "assistant",
    content: text,
    created_at: nowSec,
    targetTitle: targetTitle?.trim() || null,
    aiRole: roleUsed,
  });

  if (messages.length > MAX_SESSION_MESSAGES) {
    messages = messages.slice(messages.length - MAX_SESSION_MESSAGES);
  }
  renderchatthread();
  void persistactivesession();
}

/** E10 / E14~E23 에러 코드를 파싱해 안내 영역을 표시한다. */
function showerror(raw: unknown, diagKind?: DiagnosisKind | null, allowRetry = false): void {
  const msg = raw instanceof Error ? raw.message : String(raw);
  loadingel.hidden = true;

  if (msg.startsWith("E10:")) {
    showprobanner();
    return;
  }

  if (msg.startsWith("E30:")) {
    showLocalOnlyBlockBanner();
    return;
  }

  if (msg.startsWith("E25:")) {
    if (lastAttachedPdfPath) {
      const fileName = lastAttachedPdfPath.split(/[/\\]/).pop() ?? lastAttachedPdfPath;
      ocrHil.open(lastAttachedPdfPath, fileName, 0);
      return;
    }
    officewarnbanner.hidden = false;
    errorel.hidden = true;
    responseel.scrollTop = 0;
    return;
  }

  errorel.hidden = false;
  errorsettingsbtn.textContent = t("bubble_btn_open_settings");
  errorsettingsbtn.hidden = true;
  errorretrybtn.hidden = !allowRetry || !lastsubmission;
  errormcprestartbtn.hidden = true;

  if (diagKind && diagKind !== "ok") {
    errordiagcodeel.textContent = diagKind;
    errordiagcodeel.hidden = false;
  } else {
    errordiagcodeel.hidden = true;
    errordiagcodeel.textContent = "";
  }

  if (msg.startsWith("E14:")) {
    errortitleel.textContent = t("e14_title");
    errordescel.textContent = t("e14_desc");
    errorsettingsbtn.hidden = false;
  } else if (msg.startsWith("E15:")) {
    errortitleel.textContent = t("e15_title");
    errordescel.textContent = t("e15_desc");
  } else if (msg.startsWith("E17:")) {
    errortitleel.textContent = t("e17_title");
    errordescel.textContent = t("e17_desc", { detail: msg.slice(4).trim() });
  } else if (msg.startsWith("E18:")) {
    errortitleel.textContent = t("e18_title");
    errordescel.textContent = t("e18_desc");
  } else if (msg.startsWith("E19:")) {
    const code = msg.slice(4).trim();
    errortitleel.textContent = t("e19_title");
    if (code.includes("MAX_30")) errordescel.textContent = t("e19_todo_max");
    else if (code.includes("TODO")) errordescel.textContent = t("e19_todo_empty");
    else if (code.includes("MAX_4")) errordescel.textContent = t("e19_skill_max");
    else errordescel.textContent = t("e19_skill_empty");
  } else if (msg.startsWith("E20:")) {
    errortitleel.textContent = t("e20_title");
    errordescel.textContent = t("e20_desc");
  } else if (msg.startsWith("E21:")) {
    errortitleel.textContent = t("e21_title");
    errordescel.textContent = t("e21_desc");
    errorsettingsbtn.hidden = false;
  } else if (msg.startsWith("E22:")) {
    errortitleel.textContent = t("e22_title");
    errordescel.textContent = t("e22_desc", { detail: msg.slice(4).trim() });
    errorsettingsbtn.hidden = false;
  } else if (msg.startsWith("E23:")) {
    errortitleel.textContent = t("e23_title");
    errordescel.textContent = t("e23_desc");
  } else if (msg.startsWith("E26:")) {
    errortitleel.textContent = t("ai_err_e26");
    errordescel.textContent = msg.slice(4).trim() || t("ai_err_e26");
    errorsettingsbtn.hidden = false;
  } else if (msg.startsWith("E27:")) {
    errortitleel.textContent = t("ai_err_e27");
    errordescel.textContent = msg.slice(4).trim() || t("ai_err_e27");
  } else if (msg.startsWith("E28:")) {
    errortitleel.textContent = t("ai_err_e28");
    errordescel.textContent = `${t("ai_err_e28")} ${t("voice_mic_perm_hint")}`;
    errorsettingsbtn.textContent = t("voice_open_settings");
    errorsettingsbtn.hidden = false;
  } else if (msg.startsWith("E29:")) {
    errortitleel.textContent = t("ai_err_e29");
    errordescel.textContent = msg.slice(4).trim() || t("ai_err_e29");
  } else {
    const detail = msg.startsWith("E16:") ? msg.slice(4).trim() : msg;
    errortitleel.textContent = t("e16_title");
    errordescel.textContent = t("e16_desc", { detail });
    if (diagKind === "auth_failed" || diagKind === "ollama_unreachable" || diagKind === "ollama_model_missing") {
      errorsettingsbtn.hidden = false;
    }
  }
  responseel.scrollTop = responseel.scrollHeight;
}

/** 실패 시 직전 입력창 원문·첨부 칩·캡처를 자동 복원한다 (US18-3) */
function restoresubmissiontoinput(snap: SubmissionSnapshot): void {
  if (snap.rawInputText) {
    promptinput.value = snap.rawInputText;
    resizeinput();
  }
  if (snap.attachments.length > 0 && attachments.length === 0) {
    attachments = snap.attachments.map((a) => ({ ...a }));
    renderattachmentchips();
  }
  if (snap.pendingCapture && !pendingcapture) {
    setpendingcapture(snap.pendingCapture);
  }
  if (snap.attachScreenState) {
    attachscreen = true;
    attachbtn.setAttribute("aria-pressed", "true");
  }
}

/** 스트리밍 AI 요청 실행 (시크릿 가드 E24 포함) */
async function runai(
  mode: string,
  options: {
    prompt?: string;
    include_screen?: boolean;
    use_clipboard?: boolean;
    imageBase64?: string;
    targetTitle?: string;
    ai_role?: AiRole | string;
    custom_prompt?: string;
    userDisplay?: string;
    attachments?: ChatAttachment[];
    bypassSecretGuard?: boolean;
    rawInputText?: string;
    pendingCapture?: CaptureResult | null;
    attachScreenState?: boolean;
  } = {},
): Promise<void> {
  if (busy) return;

  const snap: SubmissionSnapshot = {
    mode,
    prompt: options.prompt,
    include_screen: options.include_screen,
    use_clipboard: options.use_clipboard,
    imageBase64: options.imageBase64,
    targetTitle: options.targetTitle,
    ai_role: options.ai_role,
    custom_prompt: options.custom_prompt,
    userDisplay: options.userDisplay,
    attachments: options.attachments ? options.attachments.map((a) => ({ ...a })) : [],
    rawInputText: options.rawInputText ?? "",
    pendingCapture: options.pendingCapture ?? null,
    attachScreenState: Boolean(options.attachScreenState),
  };

  // E24 클라우드 시크릿 감지 가드 (원격 프로바이더 전송 전 보류)
  if (!options.bypassSecretGuard && currentaisettings) {
    const activeCfg = currentaisettings.provider_configs?.[currentaisettings.provider];
    if (isremotecloudprovider(currentaisettings.provider, activeCfg?.base_url ?? "")) {
      // 액션 칩·슬래시 명령(use_clipboard)은 백엔드가 클립보드를 직접 읽어 가드를 우회하므로,
      // 원격 전송 시에는 프런트에서 미리 읽어 본문으로 전달해 검사·마스킹 대상에 포함한다 (V32)
      if (snap.use_clipboard && !snap.prompt?.trim() && snap.attachments.length === 0) {
        let clip = "";
        try {
          clip = (await getclipboardtext()).trim();
        } catch {
          clip = "";
        }
        if (!clip) {
          showerror("E15:CLIPBOARD_EMPTY");
          return;
        }
        snap.prompt = clip;
        snap.use_clipboard = false;
      }
      const scanTexts = [
        snap.prompt,
        snap.custom_prompt,
        ...snap.attachments.map((a) => a.text_content),
      ];
      const scan = scanforsecrets(scanTexts);
      if (scan.found) {
        pendingsecretsubmission = snap;
        secretguardsample.textContent = scan.sample;
        secretguardbar.hidden = false;
        return;
      }
    }
  }

  lastsubmission = snap;
  await executestreamingsubmission(snap);
}

/** 실제 ask_pet_ai_stream 호출 및 스트리밍 스레드 준비 */
async function executestreamingsubmission(snap: SubmissionSnapshot): Promise<void> {
  if (busy) return;
  const reqId = `req_${Date.now()}_${Math.random().toString(36).slice(2, 7)}`;
  activerequestid = reqId;
  hasfirstchunk = false;
  setbusy(true, true);
  showloading();

  const roleToUse = snap.ai_role ?? (ispro ? selectedrole : "general");
  const historyToSend: ChatTurn[] | undefined =
    ispro && messages.length > 0
      ? messages.slice(-MAX_CHAT_MESSAGES).map((m) => ({ role: m.role, content: m.content }))
      : undefined;

  try {
    let imageBase64 = snap.imageBase64;
    let targetTitle = snap.targetTitle;
    let includeScreen = snap.include_screen;

    if (!imageBase64 && (includeScreen || snap.mode === "screen_analyze")) {
      const cap = await capturescreen();
      imageBase64 = cap.base64_png;
      targetTitle = cap.target_title;
      includeScreen = false;
    }

    if (imageBase64) {
      imageBase64 = await compresspngtojpeg(imageBase64);
    }

    if (!ispro) {
      messages = [];
    }

    const nowSec = Math.floor(Date.now() / 1000);
    const userText = snap.userDisplay ?? snap.prompt;
    if (userText) {
      messages.push({
        id: `m_${Date.now()}_u`,
        role: "user",
        content: userText,
        created_at: nowSec,
        attachmentNames: snap.attachments.map((a) => a.name),
      });
    }
    messages.push({
      id: `m_${Date.now()}_a`,
      role: "assistant",
      content: "",
      created_at: nowSec,
      targetTitle: targetTitle || null,
      aiRole: roleToUse,
      streaming: true,
    });
    renderchatthread();

    const allImages = multiImages.map((m) => m.base64_png);
    await askpetaistream({
      requestId: reqId,
      mode: snap.mode,
      prompt: snap.prompt,
      includeScreen,
      includeNotes: attachknowledge,
      includeKnowledge: attachknowledge,
      noteProfile: activeNoteProfile || undefined,
      useClipboard: snap.use_clipboard,
      imageBase64,
      images: allImages.length > 0 ? allImages : undefined,
      targetTitle,
      history: historyToSend,
      aiRole: roleToUse,
      customPrompt: snap.custom_prompt,
      attachments: snap.attachments.length > 0 ? snap.attachments : undefined,
      includeMcp: attachmcp,
    });
  } catch (err) {
    // 사전 검증 실패(E10, E14, E15, E21, E23 등) 즉시 복구
    rollbackfailedstreamingturn();
    restoresubmissiontoinput(snap);
    setstatuspill("idle");
    setbusy(false, false);
    activerequestid = null;
    showerror(err, null, true);
  }
}

/** 스트리밍 시작 직후 실패 시 빈 어시스턴트/직전 사용자 메시지 롤백 */
function rollbackfailedstreamingturn(): void {
  const last = messages[messages.length - 1];
  if (last?.streaming && !last.content) {
    messages.pop();
    const prev = messages[messages.length - 1];
    if (prev?.role === "user") {
      messages.pop();
    }
    renderchatthread();
  }
}

/** 웰니스 휴식 알림 바(S-7) 표시 */
function showwellnessalert(): void {
  window.clearTimeout(wellnesstimer);
  wellnessmsgel.textContent = t("bubble_wellness_msg");
  wellnessbarel.hidden = false;
  wellnesstimer = window.setTimeout(() => {
    wellnessbarel.hidden = true;
  }, 10_000);
}

/** 엔타이틀먼트 상태 반영 */
function applyentitlementstate(info: EntitlementInfo): void {
  ispro = info.is_pro;
  cantrial = info.trial_started_at === 0;
  document.documentElement.dataset.pro = String(ispro);
  document.documentElement.dataset.licensing = info.licensing_enabled ? "on" : "off";
  if (!ispro && PRO_ROLES.has(selectedrole)) {
    selectedrole = "general";
    renderroles();
  }
  if (ispro) {
    probannerel.hidden = true;
  }
  placeholderel.textContent = ispro ? t("bubble_empty_hint_pro") : t("bubble_empty_hint_free");
  rendersessionswitcherpill();
}

function updateMcpToggleUi(): void {
  const servers = currentaisettings?.mcp_servers ?? [];
  const limit = ispro ? 3 : 1;
  const activeCount = servers.slice(0, limit).filter((s) => s.enabled && s.command.trim()).length;
  attachmcpbtn.setAttribute("aria-pressed", String(attachmcp));
  attachmcpbtn.title = activeCount > 0 ? t("bubble_btn_mcp_title") : t("bubble_btn_mcp_empty_title");
  if (activeCount > 0) {
    mcpactivecountel.textContent = String(activeCount);
    mcpactivecountel.hidden = false;
  } else {
    mcpactivecountel.hidden = true;
  }
}

/** AI 설정(프로바이더, 기본 역할, 커스텀 스킬 등) 반영 */
function applyaisettingsstate(ai: AiSettingsView): void {
  currentaisettings = ai;
  const role = (ai.ai_role as AiRole) || "general";
  selectedrole = ispro || role === "general" ? role : "general";
  customskills = Array.isArray(ai.custom_skills) ? ai.custom_skills.slice(0, 12) : [];
  const localOnlyPill = document.getElementById("local-only-pill");
  if (localOnlyPill) {
    const isLocalOnly = ai.routing?.privacy_mode === "local_only";
    localOnlyPill.textContent = t("local_only_pill");
    localOnlyPill.hidden = !isLocalOnly;
  }
  const ghostOp = Math.max(15, Math.min(80, ai.ghost_opacity ?? 36)) / 100;
  bubblerootel.style.setProperty("--ghost-opacity", String(ghostOp));
  renderroles();
  rendercustomskills();
  rendermodelswitcherpill();
  updateMcpToggleUi();
}

// ==================== 상단 드래그 · 팝오버 · 퀵 액션 ====================

topbarel?.addEventListener("mousedown", (event) => {
  if (event.button !== 0) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest("button, input, select, textarea, a")) return;
  void getCurrentWindow().startDragging();
});

modelswitcherbtn.addEventListener("click", (e) => {
  e.stopPropagation();
  if (!ispro) {
    showprobanner();
    return;
  }
  const willOpen = modelpopoverel.hidden;
  closeallpopovers();
  if (willOpen) {
    rendermodelpopover();
    modelpopoverel.hidden = false;
    modelswitcherbtn.setAttribute("aria-expanded", "true");
  }
});

sessionswitcherbtn.addEventListener("click", (e) => {
  e.stopPropagation();
  const willOpen = sessionpopoverel.hidden;
  closeallpopovers();
  if (willOpen) {
    void listchatsessions()
      .then((store) => {
        sessionsstore = store;
        rendersessionswitcherpill();
        rendersessionpopover();
        sessionpopoverel.hidden = false;
        sessionswitcherbtn.setAttribute("aria-expanded", "true");
        sessionsearchinput.focus();
      })
      .catch(showerror);
  }
});

sessionsearchinput.addEventListener("input", () => {
  rendersessionpopover();
});

sessionsearchinput.addEventListener("keydown", (e) => {
  if (e.isComposing || e.keyCode === 229) return;
  if (e.key === "Escape") {
    // ① 스트리밍 중지 · ② E24 경고가 우선이므로 전역 Esc 핸들러로 넘긴다 (V34)
    if (isstreaming || !secretguardbar.hidden) return;
    e.preventDefault();
    e.stopPropagation();
    closeallpopovers();
    sessionswitcherbtn.focus();
  }
});

document.addEventListener("click", (e) => {
  const target = e.target as Node | null;
  if (!target) return;
  if (
    !modelpopoverel.hidden &&
    !modelpopoverel.contains(target) &&
    !modelswitcherbtn.contains(target)
  ) {
    modelpopoverel.hidden = true;
    modelswitcherbtn.setAttribute("aria-expanded", "false");
  }
  if (
    !sessionpopoverel.hidden &&
    !sessionpopoverel.contains(target) &&
    !sessionswitcherbtn.contains(target)
  ) {
    sessionpopoverel.hidden = true;
    sessionswitcherbtn.setAttribute("aria-expanded", "false");
  }
  if (!slashpaletteel.hidden && !slashpaletteel.contains(target) && target !== promptinput) {
    slashpaletteel.hidden = true;
    promptinput.setAttribute("aria-activedescendant", "");
  }
});

newchatbtn.addEventListener("click", () => {
  if (busy) return;
  startnewemptysession();
});

quickpinbtn.addEventListener("click", () => {
  ispinned = !ispinned;
  quickpinbtn.setAttribute("aria-pressed", String(ispinned));
  quickpinlabel.textContent = ispinned ? t("bubble_pin_on") : t("bubble_pin_off");
  void setpetbubblepinned(ispinned);
});

quickpausebtn.addEventListener("click", () => {
  void togglepause().then((next) => {
    ispaused = next;
    quickpausebtn.setAttribute("aria-pressed", String(next));
    quickpausebtn.title = next ? t("bubble_quick_pause_off") : t("bubble_quick_pause_on");
  });
});

quickspotlightbtn.addEventListener("click", () => {
  void togglespotlight().then((next) => {
    quickspotlightbtn.setAttribute("aria-pressed", String(next));
  });
});

pomotogglebtn.addEventListener("click", () => {
  const action = pomosnap.running ? pausepomodoro() : startpomodoro();
  void action.then(renderpomocontrol);
});

pomoresetbtn.addEventListener("click", () => {
  void resetpomodoro().then(renderpomocontrol);
});

quicksettingsbtn.addEventListener("click", () => {
  void opensettingstab("ai");
});

quickclosebtn.addEventListener("click", () => {
  void hidepetbubble();
});

// S-7 웰니스 알림 버튼
wellnessokbtn.addEventListener("click", () => {
  window.clearTimeout(wellnesstimer);
  wellnessbarel.hidden = true;
});

wellnesssnoozebtn.addEventListener("click", () => {
  window.clearTimeout(wellnesstimer);
  window.clearTimeout(wellnesssnoozetimer);
  wellnessbarel.hidden = true;
  wellnesssnoozetimer = window.setTimeout(() => {
    showwellnessalert();
  }, 10 * 60 * 1000);
});

// ==================== 6단계 Esc 우선순위 계층 (V38 확장) ====================
// ① 스트리밍·/wf 워크플로우 중지 / 녹음 취소 → ② MCP 승인 거절 → ③ E24 경고 닫기 → ④ 팝오버 닫기 → ⑤ Todo 수정 취소 → ⑥ 창 닫기
window.addEventListener("keydown", (event) => {
  if (event.key !== "Escape") return;
  if (event.isComposing || event.keyCode === 229) return;
  event.preventDefault();
  event.stopPropagation();

  // ① 스트리밍·/wf 워크플로우 중지 / 녹음 취소 / 로컬 OCR 실행 중 취소
  if (ocrHil.isRunning()) {
    ocrHil.cancel();
    return;
  }
  if (voiceRecorder.getState() === "recording") {
    voiceRecorder.cancel();
    return;
  }
  // ② MCP 2.0 병렬 묶음 승인 카드 / 단일 승인 카드 / 로컬 OCR HIL 카드 대기 중 거절
  if (mcpBatch.isOpen()) {
    void mcpBatch.rejectAll();
    return;
  }
  if (ocrHil.isActive()) {
    ocrHil.cancel();
    return;
  }
  if (pendingMcpApproval && !mcpapprovalcard.hidden) {
    void rejectPendingMcpApproval();
    return;
  }
  // ③ (MCP) 툴 출력 E24 시크릿 확인 바 또는 E30 로컬 전용 차단 배너
  const localBlockBannerEl = document.getElementById("local-only-block-banner");
  if (localBlockBannerEl && !localBlockBannerEl.hidden) {
    localBlockBannerEl.hidden = true;
    promptinput.focus();
    return;
  }
  // ③ (MCP) 툴 출력 E24 시크릿 확인 바 — 스트림 대기 중이므로 동일하게 먼저 판정해 cancel 결정 전달
  if (pendingMcpSecret && !secretguardbar.hidden) {
    secretguardbar.hidden = true;
    const target = pendingMcpSecret;
    pendingMcpSecret = null;
    void respondmcptoolsecretdecision(target.request_id, target.call_id, "cancel");
    promptinput.focus();
    return;
  }
  if (isWorkflowRunning) {
    abortRunningWorkflow();
    return;
  }
  if (isstreaming && activerequestid) {
    void cancelpetai(activerequestid);
    return;
  }
  // ② MCP 인라인 승인 카드 거절
  if (pendingMcpApproval && !mcpapprovalcard.hidden) {
    void rejectPendingMcpApproval();
    return;
  }
  // ③ E24 시크릿 경고 닫기
  if (!secretguardbar.hidden) {
    secretguardbar.hidden = true;
    if (pendingMcpSecret) {
      const target = pendingMcpSecret;
      pendingMcpSecret = null;
      void respondmcptoolsecretdecision(target.request_id, target.call_id, "cancel");
    } else if (pendingRemoteGuardResolve) {
      const resolve = pendingRemoteGuardResolve;
      pendingRemoteGuardResolve = null;
      resolve(null);
    } else if (pendingsecretsubmission) {
      restoresubmissiontoinput(pendingsecretsubmission);
    }
    pendingsecretsubmission = null;
    promptinput.focus();
    return;
  }
  // ④ 열린 팝오버 닫기
  if (
    !slashpaletteel.hidden ||
    !sessionpopoverel.hidden ||
    !modelpopoverel.hidden ||
    !exportpopoverel.hidden
  ) {
    const returnFocusTo = !slashpaletteel.hidden
      ? promptinput
      : !sessionpopoverel.hidden
        ? sessionswitcherbtn
        : !exportpopoverel.hidden
          ? sessionexportbtn
          : modelswitcherbtn;
    closeallpopovers();
    returnFocusTo.focus();
    return;
  }
  // ⑤ Quick Todo 인라인 수정 취소
  if (editingtodoid !== null) {
    editingtodoid = null;
    rendertodos();
    return;
  }
  // ⑥ 창 닫기
  void hidepetbubble();
});

// 역할 선택기 클릭
for (const pill of rolepills) {
  pill.addEventListener("click", () => {
    const role = pill.dataset.role as AiRole;
    if (!role) return;
    if (PRO_ROLES.has(role) && !ispro) {
      showprobanner();
      return;
    }
    selectedrole = role;
    renderroles();
  });
}

// E10 Pro 배너 액션
protrialbtn.addEventListener("click", async () => {
  try {
    const info = await starttrial();
    applyentitlementstate(info);
  } catch {
    void opensettingstab("pro");
  }
});

prosettingsbtn.addEventListener("click", () => {
  void opensettingstab("pro");
});

proclosebtn.addEventListener("click", () => {
  probannerel.hidden = true;
});

// ==================== Quick Todo (추가 · 인라인 수정 · 완료 비우기) ====================

todotogglebtn.addEventListener("click", () => {
  const expanded = todotogglebtn.getAttribute("aria-expanded") === "true";
  todotogglebtn.setAttribute("aria-expanded", String(!expanded));
  todobodyel.hidden = expanded;
});

todoinput.addEventListener("keydown", (e) => {
  if (e.isComposing || e.keyCode === 229) return;
});

todoaddform.addEventListener("submit", (event) => {
  event.preventDefault();
  if (!ispro) {
    showprobanner();
    return;
  }
  const text = todoinput.value.trim();
  if (!text) {
    showerror("E19:TODO_EMPTY");
    return;
  }
  if (todos.length >= 30) {
    showerror("E19:TODO_MAX_30");
    return;
  }
  const newitem: TodoItem = {
    id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    text,
    done: false,
    created_at: Math.floor(Date.now() / 1000),
  };
  todoinput.value = "";
  void committodos([...todos, newitem]);
});

todocleardonebtn.addEventListener("click", () => {
  const remaining = todos.filter((item) => !item.done);
  if (remaining.length === todos.length) return;
  void committodos(remaining);
});

// ==================== 통합 데일리 AX 브리핑 (F40) ====================

async function rundailybriefing(): Promise<void> {
  if (dailybriefingbtn.disabled) return;
  dailybriefingbtn.disabled = true;
  const origText = dailybriefingbtn.textContent;
  dailybriefingbtn.textContent = t("briefing_generating");

  try {
    const now = new Date();
    const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
    const noteData = cachednotesdata ?? (await getnotepreviewdata(8, activeNoteProfile || undefined).catch(() => null));
    const todayNotes = (noteData?.recent_notes ?? []).filter((n) => n.timestamp.startsWith(today));
    const doneTodos = todos.filter((item) => item.done).map((item) => `- [x] ${item.text}`);
    const pendingTodos = todos.filter((item) => !item.done).map((item) => `- [ ] ${item.text}`);
    const noteSummaryLines = todayNotes.map((n) =>
      n.title ? `- **${n.title}**: ${n.content.slice(0, 180)}` : `- ${n.content.slice(0, 180)}`,
    );

    let briefingContent: string;
    if (ispro) {
      try {
        const rawContext = [
          `Date: ${today}`,
          `Completed (${doneTodos.length}):\n${doneTodos.join("\n") || "(none)"}`,
          `Pending (${pendingTodos.length}):\n${pendingTodos.join("\n") || "(none)"}`,
          `Notes (${noteSummaryLines.length}):\n${noteSummaryLines.join("\n") || "(none)"}`,
        ].join("\n\n");
        const res = await askpetai({
          mode: "daily_review",
          prompt: `Create a clean Daily AX Briefing in Markdown (1. Completed, 2. Upcoming, 3. Key Notes) ready to share in Slack/Teams:\n\n${rawContext}`,
        });
        briefingContent = res.text;
      } catch {
        briefingContent = buildfallbackbriefing(doneTodos, pendingTodos, noteSummaryLines);
      }
    } else {
      briefingContent = buildfallbackbriefing(doneTodos, pendingTodos, noteSummaryLines);
    }

    await opennotepreview({
      title: t("briefing_title_fmt", { date: today }),
      content: briefingContent,
    });
  } catch (err) {
    showerror(err);
  } finally {
    dailybriefingbtn.disabled = false;
    dailybriefingbtn.textContent = origText;
  }
}

function buildfallbackbriefing(
  doneTodos: string[],
  pendingTodos: string[],
  noteSummaryLines: string[],
): string {
  return [
    t("briefing_done_header", { count: doneTodos.length }),
    doneTodos.length ? doneTodos.join("\n") : t("briefing_none"),
    "",
    t("briefing_pending_header", { count: pendingTodos.length }),
    pendingTodos.length ? pendingTodos.join("\n") : t("briefing_none"),
    "",
    t("briefing_notes_header", { count: noteSummaryLines.length }),
    noteSummaryLines.length ? noteSummaryLines.join("\n") : t("briefing_none"),
  ].join("\n");
}

dailybriefingbtn.addEventListener("click", () => {
  void rundailybriefing();
});

// ==================== 캡처 · 칩 · 오류 복구 · 시크릿 가드 ====================

captureregionbtn.addEventListener("click", () => {
  void openregionselector().catch(showerror);
});

capturecurrentbtn.addEventListener("click", async () => {
  if (busy) return;
  capturecurrentbtn.disabled = true;
  capturecurrentbtn.textContent = t("bubble_capturing");
  try {
    const cap = await capturescreen();
    setpendingcapture(cap);
  } catch (err) {
    setstatuspill("idle");
    showerror(err);
  } finally {
    capturecurrentbtn.disabled = false;
    capturecurrentbtn.textContent = t("bubble_btn_current_screen");
  }
});

captureclearbtn.addEventListener("click", () => {
  setpendingcapture(null);
});

screenanalyzebtn.addEventListener("click", () => {
  if (pendingcapture) {
    const cap = pendingcapture;
    setpendingcapture(null);
    void runai("screen_analyze", {
      imageBase64: cap.base64_png,
      targetTitle: cap.target_title,
      userDisplay: t("bubble_btn_screen"),
      pendingCapture: cap,
    });
    return;
  }
  void runai("screen_analyze", {
    include_screen: true,
    userDisplay: t("bubble_btn_screen"),
  });
});

for (const chip of actionchips) {
  chip.addEventListener("click", () => {
    const mode = chip.dataset.aiMode;
    if (!mode) return;
    const label = chip.textContent ?? mode;
    if (mode === "organize") {
      if (pendingcapture) {
        const cap = pendingcapture;
        setpendingcapture(null);
        void runai("organize", {
          imageBase64: cap.base64_png,
          targetTitle: cap.target_title,
          userDisplay: label,
          pendingCapture: cap,
        });
      } else {
        void runai("organize", { include_screen: true, userDisplay: label });
      }
      return;
    }
    void runai(mode, { use_clipboard: true, userDisplay: label });
  });
}

errordiagcodeel.addEventListener("click", () => {
  const code = errordiagcodeel.textContent?.trim();
  if (!code) return;
  void setclipboardtext(code).then(() => showminitoast(t("bubble_code_copied"), 1500));
});

errorretrybtn.addEventListener("click", () => {
  if (!lastsubmission || busy) return;
  errorel.hidden = true;
  void runai(lastsubmission.mode, {
    prompt: lastsubmission.prompt,
    include_screen: lastsubmission.include_screen,
    use_clipboard: lastsubmission.use_clipboard,
    imageBase64: lastsubmission.imageBase64,
    targetTitle: lastsubmission.targetTitle,
    ai_role: lastsubmission.ai_role,
    custom_prompt: lastsubmission.custom_prompt,
    userDisplay: lastsubmission.userDisplay,
    attachments: lastsubmission.attachments,
    rawInputText: lastsubmission.rawInputText,
    pendingCapture: lastsubmission.pendingCapture,
    attachScreenState: lastsubmission.attachScreenState,
  });
});

errorsettingsbtn.addEventListener("click", () => {
  void opensettingstab("ai");
});

// E24 시크릿 가드 액션
secretmasksendbtn.addEventListener("click", () => {
  secretguardbar.hidden = true;
  if (pendingMcpSecret) {
    const target = pendingMcpSecret;
    pendingMcpSecret = null;
    showminitoast(t("e24_masked_notice"));
    void respondmcptoolsecretdecision(target.request_id, target.call_id, "mask");
    return;
  }
  if (pendingRemoteGuardResolve) {
    const resolve = pendingRemoteGuardResolve;
    pendingRemoteGuardResolve = null;
    const raw = pendingRemoteGuardText;
    pendingRemoteGuardText = "";
    showminitoast(t("e24_masked_notice"));
    resolve(masksecrets(raw));
    return;
  }
  const snap = pendingsecretsubmission;
  pendingsecretsubmission = null;
  if (!snap) return;

  const maskedAttachments = snap.attachments.map((a) =>
    a.text_content ? { ...a, text_content: masksecrets(a.text_content) } : a,
  );
  const maskedPrompt = snap.prompt ? masksecrets(snap.prompt) : undefined;
  const maskedCustom = snap.custom_prompt ? masksecrets(snap.custom_prompt) : undefined;
  showminitoast(t("e24_masked_notice"));

  // 화면 표시용 원문(userDisplay)도 마스킹: 다음 턴 history로 원격 전송되거나 세션 파일에 남지 않도록 한다
  void runai(snap.mode, {
    ...snap,
    prompt: maskedPrompt,
    custom_prompt: maskedCustom,
    attachments: maskedAttachments,
    userDisplay: snap.userDisplay ? masksecrets(snap.userDisplay) : undefined,
    rawInputText: masksecrets(snap.rawInputText),
    bypassSecretGuard: true,
  });
});

secretrawsendbtn.addEventListener("click", () => {
  secretguardbar.hidden = true;
  if (pendingMcpSecret) {
    const target = pendingMcpSecret;
    pendingMcpSecret = null;
    void respondmcptoolsecretdecision(target.request_id, target.call_id, "raw");
    return;
  }
  if (pendingRemoteGuardResolve) {
    const resolve = pendingRemoteGuardResolve;
    pendingRemoteGuardResolve = null;
    const raw = pendingRemoteGuardText;
    pendingRemoteGuardText = "";
    resolve(raw);
    return;
  }
  const snap = pendingsecretsubmission;
  pendingsecretsubmission = null;
  if (!snap) return;

  void runai(snap.mode, {
    ...snap,
    bypassSecretGuard: true,
  });
});

secretcancelbtn.addEventListener("click", () => {
  secretguardbar.hidden = true;
  if (pendingMcpSecret) {
    const target = pendingMcpSecret;
    pendingMcpSecret = null;
    void respondmcptoolsecretdecision(target.request_id, target.call_id, "cancel");
    promptinput.focus();
    return;
  }
  if (pendingRemoteGuardResolve) {
    const resolve = pendingRemoteGuardResolve;
    pendingRemoteGuardResolve = null;
    pendingRemoteGuardText = "";
    resolve(null);
    promptinput.focus();
    return;
  }
  if (pendingsecretsubmission) {
    restoresubmissiontoinput(pendingsecretsubmission);
  }
  pendingsecretsubmission = null;
  promptinput.focus();
});

// ==================== 슬래시(/) 명령 팔레트 (F41) ====================

function updateslashpalette(): void {
  const raw = promptinput.value;
  if (!raw.trimStart().startsWith("/") || raw.includes("\n")) {
    slashpaletteel.hidden = true;
    promptinput.setAttribute("aria-activedescendant", "");
    return;
  }

  const all = buildslashcommands(customskills, currentaisettings?.ax_workflows ?? []);
  slashitems = filterslashcommands(all, raw);
  slashactiveidx = 0;
  renderslashpalette();
  slashpaletteel.hidden = false;
}

function renderslashpalette(): void {
  slashpaletteel.replaceChildren();
  if (slashitems.length === 0) {
    const empty = document.createElement("div");
    empty.className = "slash-empty";
    empty.textContent = t("slash_empty");
    slashpaletteel.append(empty);
    promptinput.setAttribute("aria-activedescendant", "");
    return;
  }

  slashitems.forEach((item, idx) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.id = `slash-opt-${idx}`;
    btn.className = "slash-item";
    btn.setAttribute("role", "option");
    btn.setAttribute("aria-selected", String(idx === slashactiveidx));

    const left = document.createElement("span");
    left.className = "slash-item-left";

    const cmd = document.createElement("span");
    cmd.className = "slash-cmd mono";
    cmd.textContent = item.cmd;

    const alias = document.createElement("span");
    alias.className = "slash-alias mono";
    alias.textContent = item.alias;

    left.append(cmd, alias);

    if (item.isPro) {
      const badge = document.createElement("span");
      badge.className = "pro-mini-badge";
      badge.textContent = t("pro_badge");
      left.append(badge);
    }

    const desc = document.createElement("span");
    desc.className = "slash-desc";
    desc.textContent = item.description;

    btn.append(left, desc);
    btn.addEventListener("mousedown", (ev) => {
      ev.preventDefault();
      executeslashitem(item);
    });
    slashpaletteel.append(btn);
  });

  promptinput.setAttribute("aria-activedescendant", `slash-opt-${slashactiveidx}`);
}

function executeslashitem(item: SlashCommandItem): void {
  slashpaletteel.hidden = true;
  promptinput.setAttribute("aria-activedescendant", "");

  if (item.isPro && !ispro) {
    showprobanner();
    return;
  }

  const raw = promptinput.value.trim();
  const rest = raw.replace(/^\/\S*\s*/, "").trim();
  promptinput.value = "";
  resizeinput();

  if (item.isBriefing) {
    void rundailybriefing();
    return;
  }

  if (item.workflow) {
    void runWorkflowFromBubble(item.workflow, rest);
    return;
  }

  const currentAttachments = attachments.splice(0);
  renderattachmentchips();
  const cap = pendingcapture;
  if (cap) setpendingcapture(null);

  void runai(item.mode || "chat", {
    prompt: rest || undefined,
    use_clipboard: item.useClipboard && !rest && currentAttachments.length === 0,
    include_screen: item.includeScreen && !cap,
    imageBase64: cap?.base64_png,
    targetTitle: cap?.target_title,
    custom_prompt: item.customPrompt,
    userDisplay: rest ? `${item.cmd} ${rest}` : item.cmd,
    attachments: currentAttachments,
    rawInputText: raw,
    pendingCapture: cap,
  });
}

// ==================== 하단 입력 바 & 중지 버튼 ====================

attachbtn.addEventListener("click", () => {
  attachscreen = !attachscreen;
  attachbtn.setAttribute("aria-pressed", String(attachscreen));
});

attachfilebtn.addEventListener("click", async () => {
  try {
    const picked = await open({ multiple: ispro });
    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    for (const p of paths) {
      await attachfilepath(p);
    }
  } catch (err) {
    showerror(err);
  }
});

attachknowledgebtn.addEventListener("click", () => {
  attachknowledge = !attachknowledge;
  attachknowledgebtn.setAttribute("aria-pressed", String(attachknowledge));
  showminitoast(attachknowledge ? t("attach_knowledge_on_toast") : t("attach_knowledge_off_toast"));
});

stopbtn.addEventListener("click", () => {
  if (isstreaming && activerequestid) {
    void cancelpetai(activerequestid);
  }
});

promptinput.addEventListener("input", () => {
  resizeinput();
  updateslashpalette();
});

promptinput.addEventListener("keydown", (event) => {
  if (event.isComposing || event.keyCode === 229) return;

  if (!slashpaletteel.hidden && slashitems.length > 0) {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      slashactiveidx = (slashactiveidx + 1) % slashitems.length;
      renderslashpalette();
      return;
    }
    if (event.key === "ArrowUp") {
      event.preventDefault();
      slashactiveidx = (slashactiveidx - 1 + slashitems.length) % slashitems.length;
      renderslashpalette();
      return;
    }
    if (event.key === "Tab" || (event.key === "Enter" && !event.shiftKey)) {
      event.preventDefault();
      executeslashitem(slashitems[slashactiveidx]);
      return;
    }
  }

  if (event.key === "Enter" && !event.shiftKey) {
    event.preventDefault();
    slashpaletteel.hidden = true;
    formel.requestSubmit();
  }
});

formel.addEventListener("submit", (event) => {
  event.preventDefault();
  if (busy) return;
  const rawText = promptinput.value;
  const prompt = rawText.trim();
  const cap = pendingcapture;
  const currentAttachments = attachments.slice();
  if (!prompt && !attachscreen && !cap && currentAttachments.length === 0) return;

  const include = attachscreen;
  attachscreen = false;
  attachbtn.setAttribute("aria-pressed", "false");
  promptinput.value = "";
  resizeinput();
  slashpaletteel.hidden = true;
  if (cap) setpendingcapture(null);
  if (currentAttachments.length > 0) {
    attachments = [];
    renderattachmentchips();
  }

  const effectivePrompt = prompt || (currentAttachments.length > 0 && !cap && !include ? t("attach_default_prompt") : undefined);
  void runai("chat", {
    prompt: effectivePrompt,
    include_screen: cap ? false : include,
    imageBase64: cap?.base64_png,
    targetTitle: cap?.target_title,
    userDisplay: prompt || currentAttachments[0]?.name || t("bubble_btn_screen"),
    attachments: currentAttachments,
    rawInputText: rawText,
    pendingCapture: cap,
    attachScreenState: include,
  });
});

// ==================== 스트리밍 · 알림 · 클립보드 AX · 드래그&드롭 이벤트 ====================

void listen<AiStreamChunkPayload>("ai-stream-chunk", (event) => {
  const { request_id, delta } = event.payload;
  if (!activerequestid || request_id !== activerequestid) return;
  if (!hasfirstchunk && delta) {
    hasfirstchunk = true;
    loadingel.hidden = true;
  }
  const target = messages[messages.length - 1];
  if (target?.streaming) {
    target.content += delta;
    renderchatthread();
  }
});

void listen<AiStreamDonePayload>("ai-stream-done", (event) => {
  const p = event.payload;
  if (!activerequestid || p.request_id !== activerequestid) return;
  loadingel.hidden = true;
  // F43: 이번 요청에서 툴 오류 E26 배너를 띄웠다면 완료 시에도 유지 ([🔄 재시작] 접근 보장)
  if (mcpErrorRequestId !== p.request_id) {
    errorel.hidden = true;
  }
  clearPendingMcpUi(p.request_id);

  const target = messages[messages.length - 1];
  if (target?.streaming) {
    target.streaming = false;
    target.content = p.full_text || target.content;
    target.provider = p.provider;
    target.model = p.model;
    target.targetTitle = p.target_title || target.targetTitle || null;
    target.sources = p.sources ?? [];
    target.aborted = p.aborted;
    target.routedProvider = p.routed_provider ?? null;
    target.fallbackFrom = p.fallback_from ?? null;
    if (p.tool_calls && p.tool_calls.length > 0) {
      target.toolCalls = p.tool_calls;
    }
  }

  const compactPill = document.getElementById("history-compact-pill");
  if (compactPill) {
    if (p.history_compacted) {
      compactPill.textContent = t("history_compact_pill");
      compactPill.hidden = false;
    } else {
      compactPill.hidden = true;
    }
  }

  const streamResumeBar = document.getElementById("stream-resume-bar");
  if (streamResumeBar) streamResumeBar.hidden = true;

  if (p.fallback_from && p.routed_provider) {
    showminitoast(t("status_s21_fallback", { from: p.fallback_from, to: p.routed_provider }), 2600);
  }

  activerequestid = null;
  setbusy(false, false);
  setstatuspill(p.aborted ? "idle" : "done");
  if (p.aborted) {
    showminitoast(t("s8_stopped"), 2000);
  }
  renderchatthread();
  void persistactivesession();

  // F43: E27 안내 문구(`\n\n[E27] ...`)는 화면에만 남기고 /wf 다음 단계 입력·TTS 낭독에서는 제외
  const downstreamText = stripE27Notice(p.full_text || target?.content || "", p.notice_code);
  if (pendingWorkflowStepResolve) {
    const resolve = pendingWorkflowStepResolve;
    pendingWorkflowStepResolve = null;
    resolve({ text: downstreamText, aborted: p.aborted });
  } else if (
    !p.aborted &&
    ispro &&
    currentaisettings?.voice?.tts_enabled !== false &&
    currentaisettings?.voice?.tts_auto_read &&
    target?.content &&
    downstreamText.trim()
  ) {
    activeTtsMsgId = target.id;
    renderchatthread();
    speakLocalTts(downstreamText, {
      voiceName: currentaisettings.voice.tts_voice || undefined,
      rate: currentaisettings.voice.tts_rate ?? 1.0,
      onEnd: () => {
        if (activeTtsMsgId === target.id) {
          activeTtsMsgId = null;
          renderchatthread();
        }
      },
      onError: () => {
        if (activeTtsMsgId === target.id) {
          activeTtsMsgId = null;
          renderchatthread();
        }
      },
    });
  }
});

void listen<AiStreamErrorPayload>("ai-stream-error", (event) => {
  const p = event.payload;
  if (!activerequestid || p.request_id !== activerequestid) return;
  clearPendingMcpUi(p.request_id);

  // F48 첫 토큰 이후 중단 시 부분 응답 보존 + [다른 모델로 이어서]
  const streamResumeBar = document.getElementById("stream-resume-bar");
  const streamResumeHint = document.getElementById("stream-resume-hint");
  const continueBtn = document.getElementById("btn-continue-other-model") as HTMLButtonElement | null;
  if (p.partial_text && p.partial_text.trim().length > 0) {
    const target = messages[messages.length - 1];
    if (target?.streaming) {
      target.streaming = false;
      target.content = p.partial_text;
      target.aborted = true;
    }
    renderchatthread();
    if (p.can_continue_other_model && p.next_provider && streamResumeBar && continueBtn) {
      if (streamResumeHint) streamResumeHint.textContent = t("stream_resume_hint");
      continueBtn.textContent = `${t("btn_continue_other_model")} (${p.next_provider}${p.next_model ? ` · ${p.next_model}` : ""})`;
      continueBtn.dataset.nextProvider = p.next_provider;
      continueBtn.dataset.nextModel = p.next_model ?? "";
      continueBtn.dataset.partialText = p.partial_text;
      streamResumeBar.hidden = false;
    }
  } else {
    rollbackfailedstreamingturn();
    if (lastsubmission) {
      restoresubmissiontoinput(lastsubmission);
    }
    if (streamResumeBar) streamResumeBar.hidden = true;
  }

  activerequestid = null;
  setbusy(false, false);
  setstatuspill("idle");
  showerror(`${p.code}:${p.message}`, p.diagnosis_kind, true);
  if (pendingWorkflowStepReject) {
    const rej = pendingWorkflowStepReject;
    pendingWorkflowStepReject = null;
    pendingWorkflowStepResolve = null;
    rej(new Error(`${p.code}:${p.message}`));
  }
});

/** N3: 이미 처리한 클립보드 AX 이벤트 id (리스너·버퍼 중복 실행 방지) */
let lastquickclipboardaxid = 0;

/** 클립보드 AX 페이로드 처리 (이벤트 리스너와 부팅 직후 버퍼 소비 공용) */
function handlequickclipboardax(payload: QuickClipboardAxPayload): void {
  const { id, text, action, is_empty } = payload;
  if (typeof id === "number" && id > 0) {
    if (id <= lastquickclipboardaxid) return;
    lastquickclipboardaxid = id;
  }
  if (is_empty || !text.trim()) {
    showerror("E15:EMPTY_CLIPBOARD");
    return;
  }

  const clipAtt: ChatAttachment = {
    kind: "clipboard",
    name: t("attach_clipboard_name"),
    size_bytes: text.length,
    text_content: text,
  };

  if (!tryaddattachment(clipAtt)) return;
  showminitoast(t("s10_clipboard_loaded"), 2000);

  if (ispro && action !== "attach" && !busy) {
    const sentAttachments = attachments.splice(0);
    renderattachmentchips();
    void runai(action, {
      prompt: t("attach_default_prompt"),
      userDisplay: `${t("attach_clipboard_name")} · ${action}`,
      attachments: sentAttachments,
    });
  } else {
    promptinput.focus();
  }
}

// N3: 리스너 등록 직후 버퍼를 1회 소비해 최초 부팅 직후 유실된 첫 이벤트를 처리한다
void listen<QuickClipboardAxPayload>("quick-clipboard-ax", (event) => {
  handlequickclipboardax(event.payload);
  // 리스너로 처리한 이벤트는 버퍼에서도 비워 이후 창 재로드 시 재실행되지 않게 한다
  void takependingquickclipboardax().catch(() => undefined);
})
  .then(() => takependingquickclipboardax())
  .then((pending) => {
    if (pending) handlequickclipboardax(pending);
  })
  .catch(() => {
    // 버퍼 조회 실패는 무시 (이후 이벤트는 리스너로 정상 처리)
  });

// Tauri v2 dragDropEnabled=true 환경 파일 드래그&드롭 (V6)
void getCurrentWebviewWindow().onDragDropEvent((event) => {
  const payload = event.payload;
  if (payload.type === "enter" || payload.type === "over") {
    const maxAllowed = ispro ? 3 : 1;
    const left = Math.max(0, maxAllowed - attachments.length);
    dropoverlayslots.textContent = t("drop_slots_left", { left, max: maxAllowed });
    dropoverlayel.hidden = false;
  } else if (payload.type === "leave") {
    dropoverlayel.hidden = true;
  } else if (payload.type === "drop") {
    dropoverlayel.hidden = true;
    for (const path of payload.paths) {
      void attachfilepath(path);
    }
  }
});

// 초기 데이터 로드 및 이벤트 구독
void Promise.all([
  getentitlement().then(applyentitlementstate),
  getaisettings().then(applyaisettingsstate),
  gettodos().then((list) => {
    todos = list;
    rendertodos();
  }),
  listchatsessions()
    .then((store) => {
      sessionsstore = store;
      const active =
        store.sessions.find((s) => s.id === store.active_session_id) ?? store.sessions[0] ?? null;
      if (active) {
        loadsessionintoui(active);
      } else {
        rendersessionswitcherpill();
      }
    })
    .catch(() => {}),
  getpomodorostate().then(renderpomocontrol),
  getlanguage().then((info) => {
    setresolvedlang(info.resolved);
    applybubblei18n();
  }),
]);

void listen<LanguageInfo>("language-changed", (event) => {
  setresolvedlang(event.payload.resolved);
  applybubblei18n();
});

void listen<EntitlementInfo>("entitlement-changed", (event) => {
  applyentitlementstate(event.payload);
});

void listen<AiSettingsView>("ai-settings-changed", (event) => {
  applyaisettingsstate(event.payload);
});

void listen<TodoItem[]>("todos-changed", (event) => {
  todos = event.payload;
  rendertodos();
});

void listen<CaptureResult>("pet-region-captured", (event) => {
  setpendingcapture(event.payload);
});

void listen<PomodoroSnapshot>("pet-pomodoro", (event) => {
  renderpomocontrol(event.payload);
});

void listen<PomodoroCompletePayload>("pet-pomodoro-complete", async (event) => {
  const payload = event.payload;
  if (payload.completed_phase === "focus") {
    const pet = await getpetsettings().catch(() => null);
    const breakMin = pet?.pomodoro_break_min ?? 5;
    try {
      const res = await askpetai({
        mode: "pomodoro_coach",
        prompt: `Focus session #${payload.completed_sessions} finished. Break: ${breakMin}m.`,
      });
      pushassistantmessage(res.text, res.target_title, undefined, "coach");
    } catch {
      pushassistantmessage(
        t("bubble_pomo_focus_done", {
          sessions: payload.completed_sessions,
          break_min: breakMin,
        }),
      );
    }
  } else {
    pushassistantmessage(t("bubble_pomo_break_done"));
  }
});

void listen<{ interval_min: number }>("pet-wellness-reminder", () => {
  showwellnessalert();
});

void listen<{ time: string; date: string }>("pet-daily-briefing-reminder", () => {
  briefingalertbar.hidden = false;
});

// ==================== 창 자유 리사이즈 & 노트 미리보기 사이드 패널 ====================

const BUBBLE_SIZE_STORAGE_KEY = "wobble_bubble_base_size";
const SIDE_PANEL_WIDTH = 320;
let basebubblewidth = DEFAULT_BUBBLE_W;
let basebubbleheight = DEFAULT_BUBBLE_H;
let sidepanelopen = false;

const notesidepane = document.getElementById("note-side-pane") as HTMLElement;
const notepanetitleel = document.getElementById("note-pane-title") as HTMLElement;
const notepanefileel = document.getElementById("note-pane-file") as HTMLElement;
const notepaneclosebtn = document.getElementById("btn-note-pane-close") as HTMLButtonElement;
const noteopenfilebtn = document.getElementById("btn-note-open-file") as HTMLButtonElement;
const noteopenfolderbtn = document.getElementById("btn-note-open-folder") as HTMLButtonElement;
const noteprofileselect = document.getElementById("note-profile-select") as HTMLSelectElement;
const optnotedefault = document.getElementById("opt-note-default") as HTMLOptionElement;
const optnotework = document.getElementById("opt-note-work") as HTMLOptionElement;
const optnotedev = document.getElementById("opt-note-dev") as HTMLOptionElement;
const optnotemeeting = document.getElementById("opt-note-meeting") as HTMLOptionElement;
const notehistorysearch = document.getElementById("note-history-search") as HTMLInputElement;

const NOTE_PROFILE_STORAGE_KEY = "wobble_note_profile";
let activeNoteProfile = "";
try {
  activeNoteProfile = window.localStorage.getItem(NOTE_PROFILE_STORAGE_KEY) || "";
  noteprofileselect.value = activeNoteProfile;
} catch {
  // 무시
}
let cachednotesdata: NotePreviewData | null = null;
const tabnotecompose = document.getElementById("tab-note-compose") as HTMLButtonElement;
const tabnotehistory = document.getElementById("tab-note-history") as HTMLButtonElement;
const notecomposeview = document.getElementById("note-compose-view") as HTMLElement;
const notehistoryview = document.getElementById("note-history-view") as HTMLElement;
const labelnotedrafttitle = document.getElementById("label-note-draft-title") as HTMLElement;
const notedrafttitle = document.getElementById("note-draft-title") as HTMLInputElement;
const labelnotedraftcontent = document.getElementById("label-note-draft-content") as HTMLElement;
const notedraftcontent = document.getElementById("note-draft-content") as HTMLTextAreaElement;
const labelnoteformatpreview = document.getElementById("label-note-format-preview") as HTMLElement;
const noteformatpreview = document.getElementById("note-format-preview") as HTMLElement;
const notecancelbtn = document.getElementById("btn-note-cancel") as HTMLButtonElement;
const notewebhookbtn = document.getElementById("btn-note-send-webhook") as HTMLButtonElement;
const noteconfirmsavebtn = document.getElementById("btn-note-confirm-save") as HTMLButtonElement;
const notehistorylist = document.getElementById("note-history-list") as HTMLElement;

const resizehandlenw = document.getElementById("resize-handle-nw") as HTMLElement | null;
const resizehandlee = document.getElementById("resize-handle-e") as HTMLElement | null;
const resizehandles = document.getElementById("resize-handle-s") as HTMLElement | null;
const resizehandlese = document.getElementById("resize-handle-se") as HTMLElement | null;

function loadsavedbubblesize(): void {
  try {
    const raw = window.localStorage.getItem(BUBBLE_SIZE_STORAGE_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw) as { width?: number; height?: number };
    if (typeof parsed.width === "number" && typeof parsed.height === "number") {
      basebubblewidth = Math.max(320, Math.min(900, Math.round(parsed.width)));
      basebubbleheight = Math.max(360, Math.min(900, Math.round(parsed.height)));
      void setpetbubblesize(basebubblewidth, basebubbleheight);
    }
  } catch {
    // 무시
  }
}

function savebubblesize(width: number, height: number): void {
  basebubblewidth = Math.round(width);
  basebubbleheight = Math.round(height);
  const expanded = basebubblewidth >= 540 || basebubbleheight >= 580;
  quickresizetogglebtn.setAttribute("aria-pressed", String(expanded));
  try {
    window.localStorage.setItem(
      BUBBLE_SIZE_STORAGE_KEY,
      JSON.stringify({ width: basebubblewidth, height: basebubbleheight }),
    );
  } catch {
    // 무시
  }
}

quickresizetogglebtn.addEventListener("click", () => {
  const isExpanded = basebubblewidth >= 540 || basebubbleheight >= 580;
  const targetW = isExpanded ? DEFAULT_BUBBLE_W : 620;
  const targetH = isExpanded ? DEFAULT_BUBBLE_H : 660;
  void setpetbubblesize(targetW, targetH).then(([actualW, actualH]) => {
    savebubblesize(actualW, actualH);
  });
});

function bindresizehandle(el: HTMLElement | null, mode: "nw" | "e" | "s" | "se"): void {
  if (!el) return;
  const anchorRightBottom = mode === "nw";
  el.addEventListener("dblclick", (e) => {
    e.preventDefault();
    e.stopPropagation();
    void setpetbubblesize(DEFAULT_BUBBLE_W, DEFAULT_BUBBLE_H, anchorRightBottom).then(
      ([actualW, actualH]) => {
        savebubblesize(actualW, actualH);
        showminitoast(t("bubble_resize_restored"));
      },
    );
  });

  el.addEventListener("mousedown", (e) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();

    const startX = e.screenX;
    const startY = e.screenY;
    const startW = basebubblewidth;
    const startH = basebubbleheight;
    let rafId = 0;
    let latestW = startW;
    let latestH = startH;

    const flushResize = () => {
      rafId = 0;
      void setpetbubblesize(latestW, latestH, anchorRightBottom).then(([actualW, actualH]) => {
        basebubblewidth = actualW;
        basebubbleheight = actualH;
      });
    };

    const onMove = (ev: MouseEvent) => {
      const dx = mode === "nw" ? startX - ev.screenX : ev.screenX - startX;
      const dy = mode === "nw" ? startY - ev.screenY : ev.screenY - startY;
      latestW = mode === "s" ? startW : Math.max(320, Math.min(900, startW + dx));
      latestH = mode === "e" ? startH : Math.max(360, Math.min(900, startH + dy));
      if (!rafId) {
        rafId = window.requestAnimationFrame(flushResize);
      }
    };

    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      if (rafId) window.cancelAnimationFrame(rafId);
      void setpetbubblesize(latestW, latestH, anchorRightBottom).then(([actualW, actualH]) => {
        savebubblesize(actualW, actualH);
      });
    };

    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  });
}

function extractdefaultnotetitle(content: string): string {
  const firstLine = content
    .split(/\r?\n/)
    .map((line) => line.replace(/^#+\s*/, "").trim())
    .find((line) => line.length > 0);
  if (!firstLine) return "";
  return firstLine.length > 42 ? `${firstLine.slice(0, 42)}…` : firstLine;
}

function formatnowlocal(): string {
  const d = new Date();
  const pad = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

function updatenoteformatpreview(): void {
  const title = notedrafttitle.value.trim();
  const content = notedraftcontent.value.trim();
  const heading = title ? `## ${formatnowlocal()} — ${title}` : `## ${formatnowlocal()}`;
  noteformatpreview.textContent = content
    ? `${heading}\n\n${content}\n\n---`
    : `${heading}\n\n${t("note_preview_empty")}\n\n---`;
  noteconfirmsavebtn.disabled = content.length === 0;
  notewebhookbtn.disabled = content.length === 0;
}

function switchnotetab(tab: "compose" | "history"): void {
  const isCompose = tab === "compose";
  tabnotecompose.setAttribute("aria-selected", String(isCompose));
  tabnotehistory.setAttribute("aria-selected", String(!isCompose));
  notecomposeview.hidden = !isCompose;
  notehistoryview.hidden = isCompose;
}

function rendernotepreviewdata(data: NotePreviewData): void {
  cachednotesdata = data;
  notepanefileel.textContent = data.file_name;
  notepanefileel.title = data.file_path;
  notehistorylist.replaceChildren();

  const query = notehistorysearch.value.trim().toLowerCase();
  const filtered: RecentNoteItem[] = query
    ? data.recent_notes.filter(
        (item) =>
          item.title.toLowerCase().includes(query) ||
          item.content.toLowerCase().includes(query) ||
          item.timestamp.toLowerCase().includes(query),
      )
    : data.recent_notes;

  if (!data.exists || filtered.length === 0) {
    const empty = document.createElement("p");
    empty.className = "note-history-empty";
    empty.textContent = !data.exists
      ? t("note_history_no_file", { file: data.file_name })
      : query
        ? t("note_history_no_match")
        : t("note_history_empty");
    notehistorylist.append(empty);
    return;
  }

  for (const item of filtered) {
    const card = document.createElement("article");
    card.className = "note-history-card";

    const meta = document.createElement("div");
    meta.className = "note-history-meta";
    const ts = document.createElement("span");
    ts.className = "mono";
    ts.textContent = item.timestamp;
    meta.append(ts);
    card.append(meta);

    if (item.title) {
      const ttl = document.createElement("div");
      ttl.className = "note-history-title";
      ttl.textContent = item.title;
      card.append(ttl);
    }
    const snippet = document.createElement("div");
    snippet.className = "note-history-snippet";
    snippet.textContent = item.content;
    card.append(snippet);

    const cardactions = document.createElement("div");
    cardactions.className = "note-history-actions";

    const copyhistbtn = document.createElement("button");
    copyhistbtn.type = "button";
    copyhistbtn.className = "note-mini-btn";
    copyhistbtn.textContent = t("bubble_btn_copy");
    copyhistbtn.addEventListener("click", () => {
      void setclipboardtext(item.content).then(() => {
        showminitoast(t("note_copied_toast"));
      });
    });

    const quotehistbtn = document.createElement("button");
    quotehistbtn.type = "button";
    quotehistbtn.className = "note-mini-btn";
    quotehistbtn.textContent = t("note_quote_btn");
    quotehistbtn.addEventListener("click", () => {
      const prefix = promptinput.value.trim();
      const quote = item.title ? `[${item.title}]\n${item.content}` : item.content;
      promptinput.value = prefix ? `${prefix}\n\n${quote}` : quote;
      resizeinput();
      promptinput.focus();
    });

    cardactions.append(copyhistbtn, quotehistbtn);
    card.append(cardactions);
    notehistorylist.append(card);
  }
}

async function refreshnotehistory(): Promise<void> {
  try {
    const data = await getnotepreviewdata(8, activeNoteProfile || undefined);
    rendernotepreviewdata(data);
  } catch (err) {
    showerror(err);
  }
}

async function setsidepanelopen(open: boolean): Promise<void> {
  if (sidepanelopen === open) return;
  try {
    if (open) {
      const side = await setpetbubblesidepanel(true, SIDE_PANEL_WIDTH);
      sidepanelopen = true;
      quicknotepanelbtn.setAttribute("aria-pressed", "true");
      bubblecardel.classList.toggle("side-left", side === "left");
      bubblerootel.classList.toggle("has-side-left", side === "left");
      bubblerootel.classList.toggle("has-side-right", side !== "left");
      notesidepane.hidden = false;
      await refreshnotehistory();
    } else {
      notesidepane.hidden = true;
      bubblecardel.classList.remove("side-left");
      bubblerootel.classList.remove("has-side-left", "has-side-right");
      await setpetbubblesidepanel(false, SIDE_PANEL_WIDTH);
      sidepanelopen = false;
      quicknotepanelbtn.setAttribute("aria-pressed", "false");
    }
  } catch (err) {
    showerror(err);
  }
}

async function opennotepreview(draft?: { title?: string; content?: string }): Promise<void> {
  if (draft) {
    notedrafttitle.value = draft.title ?? "";
    notedraftcontent.value = draft.content ?? "";
  }
  updatenoteformatpreview();
  switchnotetab(draft ? "compose" : "history");
  await setsidepanelopen(true);
  if (draft) notedrafttitle.focus();
}

quicknotepanelbtn.addEventListener("click", () => {
  void setsidepanelopen(!sidepanelopen).then(() => {
    if (sidepanelopen && !notedraftcontent.value.trim()) {
      switchnotetab("history");
    }
  });
});

notepaneclosebtn.addEventListener("click", () => void setsidepanelopen(false));
noteopenfilebtn.addEventListener("click", () => {
  void opennotelocation(false, activeNoteProfile || undefined).catch(showerror);
});
noteopenfolderbtn.addEventListener("click", () => {
  void opennotelocation(true, activeNoteProfile || undefined).catch(showerror);
});

noteprofileselect.addEventListener("change", () => {
  if (!ispro && noteprofileselect.value !== "") {
    noteprofileselect.value = activeNoteProfile;
    showprobanner();
    return;
  }
  activeNoteProfile = noteprofileselect.value;
  try {
    window.localStorage.setItem(NOTE_PROFILE_STORAGE_KEY, activeNoteProfile);
  } catch {
    // 무시
  }
  void refreshnotehistory();
});

briefingnowbtn.addEventListener("click", async () => {
  briefingalertbar.hidden = true;
  await rundailybriefing();
});

briefingdismissbtn.addEventListener("click", () => {
  briefingalertbar.hidden = true;
});

notehistorysearch.addEventListener("input", () => {
  if (cachednotesdata) rendernotepreviewdata(cachednotesdata);
});
notehistorysearch.addEventListener("keydown", (e) => {
  if (e.isComposing || e.keyCode === 229) return;
});
notedrafttitle.addEventListener("keydown", (e) => {
  if (e.isComposing || e.keyCode === 229) return;
});
notedraftcontent.addEventListener("keydown", (e) => {
  if (e.isComposing || e.keyCode === 229) return;
});

notecancelbtn.addEventListener("click", () => void setsidepanelopen(false));
tabnotecompose.addEventListener("click", () => {
  switchnotetab("compose");
  updatenoteformatpreview();
});
tabnotehistory.addEventListener("click", () => {
  switchnotetab("history");
  void refreshnotehistory();
});

notedrafttitle.addEventListener("input", updatenoteformatpreview);
notedraftcontent.addEventListener("input", updatenoteformatpreview);

notewebhookbtn.addEventListener("click", async () => {
  const content = notedraftcontent.value.trim();
  if (!content) return;
  notewebhookbtn.disabled = true;
  try {
    await sendnotetowebhook({
      title: notedrafttitle.value.trim() || undefined,
      content,
    });
    showminitoast(t("s9_webhook_sent"));
  } catch (err) {
    showerror(err);
  } finally {
    notewebhookbtn.disabled = notedraftcontent.value.trim().length === 0;
  }
});

noteconfirmsavebtn.addEventListener("click", async () => {
  const content = notedraftcontent.value.trim();
  if (!content) return;
  noteconfirmsavebtn.disabled = true;
  try {
    await appendnotetofile({
      title: notedrafttitle.value.trim() || undefined,
      content,
      profile: activeNoteProfile || undefined,
    });
    showminitoast(t("s6_note_saved"));
    notedrafttitle.value = "";
    notedraftcontent.value = "";
    updatenoteformatpreview();
    await refreshnotehistory();
    switchnotetab("history");
  } catch (err) {
    setstatuspill("idle");
    showerror(err);
  } finally {
    noteconfirmsavebtn.disabled = notedraftcontent.value.trim().length === 0;
  }
});

bindresizehandle(resizehandlenw, "nw");
bindresizehandle(resizehandlee, "e");
bindresizehandle(resizehandles, "s");
bindresizehandle(resizehandlese, "se");
loadsavedbubblesize();
updatenoteformatpreview();

// 클립보드 이미지 붙여넣기(Ctrl+V)
promptinput.addEventListener("paste", (event) => {
  const items = event.clipboardData?.items;
  if (!items) return;
  const imgItem = Array.from(items).find((it) => it.type.startsWith("image/"));
  if (!imgItem) return;

  const file = imgItem.getAsFile();
  if (!file) return;
  event.preventDefault();

  const reader = new FileReader();
  reader.onload = () => {
    const dataUrl = reader.result;
    if (typeof dataUrl !== "string") return;
    const img = new Image();
    img.onload = () => {
      setpendingcapture({
        base64_png: dataUrl,
        width: img.naturalWidth || 0,
        height: img.naturalHeight || 0,
        target_title: t("clipboard_image_title"),
      });
      showminitoast(t("clipboard_image_toast"));
    };
    img.src = dataUrl;
  };
  reader.readAsDataURL(file);
});

// 펫 위로 드롭된 텍스트/이미지 파일 수신
void listen<DroppedPetPayload>("pet-dropped-payload", (event) => {
  const payload = event.payload;
  if (payload.kind === "image" && payload.base64_png) {
    const dataUrl = payload.base64_png;
    const img = new Image();
    img.onload = () => {
      setpendingcapture({
        base64_png: dataUrl,
        width: img.naturalWidth || 0,
        height: img.naturalHeight || 0,
        target_title: `🐾 ${payload.title}`,
      });
      showminitoast(t("dropped_image_toast", { name: payload.title }));
      promptinput.focus();
    };
    img.src = dataUrl;
  } else if (payload.kind === "text" && payload.text) {
    const prefix = promptinput.value.trim();
    promptinput.value = prefix ? `${prefix}\n\n${payload.text}` : payload.text;
    resizeinput();
    showminitoast(t("dropped_text_toast", { name: payload.title }));
    promptinput.focus();
  }
});

// 대화 집중 모드, 고스트 모드, 꼬리 위치 추적
const CHAT_FOCUS_STORAGE_KEY = "wobble_bubble_chat_focus";

function applychatfocusmode(collapsed: boolean): void {
  bubbletoolscollapsible.hidden = collapsed;
  focuschatbtn.setAttribute("aria-pressed", String(collapsed));
  try {
    window.localStorage.setItem(CHAT_FOCUS_STORAGE_KEY, String(collapsed));
  } catch {
    // 무시
  }
}

try {
  applychatfocusmode(window.localStorage.getItem(CHAT_FOCUS_STORAGE_KEY) === "true");
} catch {
  // 무시
}

focuschatbtn.addEventListener("click", () => {
  applychatfocusmode(!bubbletoolscollapsible.hidden);
});

function applyghostui(enabled: boolean): void {
  bubblerootel.classList.toggle("ghost-mode", enabled);
  quickghostbtn.setAttribute("aria-pressed", String(enabled));
}

quickghostbtn.addEventListener("click", () => {
  void toggleghostmode().then((enabled) => {
    applyghostui(enabled);
    if (enabled) {
      showminitoast(t("bubble_ghost_on_toast"));
    }
  });
});

void getghostmode()
  .then(applyghostui)
  .catch(() => {});

void listen<boolean>("ghost-mode-changed", (event) => {
  applyghostui(event.payload);
});

void listen<number>("pet-bubble-tail-offset", (event) => {
  bubbletailel.style.setProperty("--tail-offset", `${event.payload}px`);
});

// ==================== v0.6.0 F42~F45 핸들러 ====================

let pendingRemoteGuardText = "";
let pendingWorkflowStepResolve: ((res: { text: string; aborted: boolean }) => void) | null = null;
let pendingWorkflowStepReject: ((err: Error) => void) | null = null;

// F42: E25 오피스 추출 실패 배너 액션
btne25capture.addEventListener("click", () => {
  officewarnbanner.hidden = true;
  void openregionselector().catch(showerror);
});

btne25close.addEventListener("click", () => {
  officewarnbanner.hidden = true;
});

// F43: 🧰 MCP 도구 토글 & HIL 인라인 승인 카드
attachmcpbtn.addEventListener("click", () => {
  attachmcp = !attachmcp;
  updateMcpToggleUi();
});

async function rejectPendingMcpApproval(): Promise<void> {
  const payload = pendingMcpApproval;
  if (!payload) return;
  pendingMcpApproval = null;
  mcpapprovalcard.hidden = true;
  mcpapprovebtn.disabled = false;
  mcprejectbtn.disabled = false;
  mcpapprovebtn.textContent = t("mcp_hil_approve");
  try {
    await respondmcptoolapproval(payload.request_id, payload.call_id, false);
  } catch (err) {
    showerror(err);
  }
}

mcpapprovebtn.addEventListener("click", async () => {
  const payload = pendingMcpApproval;
  if (!payload) return;
  mcpapprovebtn.disabled = true;
  mcprejectbtn.disabled = true;
  mcpapprovebtn.textContent = t("mcp_hil_approving");
  try {
    await respondmcptoolapproval(payload.request_id, payload.call_id, true);
  } catch (err) {
    pendingMcpApproval = null;
    mcpapprovalcard.hidden = true;
    mcpapprovebtn.disabled = false;
    mcprejectbtn.disabled = false;
    mcpapprovebtn.textContent = t("mcp_hil_approve");
    showerror(err);
  }
});

mcprejectbtn.addEventListener("click", () => {
  void rejectPendingMcpApproval();
});

void listen<AiToolApprovalRequiredPayload>("ai-tool-approval-required", (event) => {
  const p = event.payload;
  // 지난 요청의 늦은 이벤트는 무시 (백엔드 게이트도 request_id/call_id 불일치 응답을 거부)
  if (!activerequestid || p.request_id !== activerequestid) return;
  mcpCallServerIds.set(p.call_id, p.server_id);
  pendingMcpApproval = p;
  mcphilround.textContent = t("mcp_hil_round", { round: p.round, max: p.max_rounds });
  mcphilserver.textContent = p.server_name;
  mcphiltool.textContent = p.tool_name;
  try {
    const parsed = JSON.parse(p.arguments_json);
    mcphilargs.textContent = JSON.stringify(parsed, null, 2);
  } catch {
    mcphilargs.textContent = p.arguments_json || "{}";
  }
  mcpapprovebtn.disabled = false;
  mcprejectbtn.disabled = false;
  mcpapprovebtn.textContent = t("mcp_hil_approve");
  mcpapprovalcard.hidden = false;
  // 안전 포커스: [✓ 이번만 허용] 자동 포커스 금지 (Enter 오입력 승인 차단)
  mcpapprovalcard.focus();
  responseel.scrollTop = responseel.scrollHeight;
});

/** R2: 서버 기동·tools/list 실패 시 백엔드가 추가로 보내는 필드 (phase="init") */
type AiToolResultEventPayload = AiToolResultPayload & {
  phase?: "init";
  server_id?: string;
  diagnosis_kind?: string;
};

void listen<AiToolResultEventPayload>("ai-tool-result", (event) => {
  const p = event.payload;
  if (!activerequestid || p.request_id !== activerequestid) return;
  if (p.phase === "init") {
    // R2: 🧰 ON인데 MCP 서버 기동·tools/list 실패 → 도구 없이 답하되 침묵하지 않고 E26 배너 + [🔄 재시작]
    if (p.server_id) mcpCallServerIds.set(p.call_id, p.server_id);
    showMcpToolErrorBanner(p);
    // 배너가 로딩 표시를 숨기므로, 아직 첫 토큰 전이면 로딩을 다시 보여 준다 (답변은 계속 스트리밍됨)
    if (!hasfirstchunk) loadingel.hidden = false;
    return;
  }
  if (pendingMcpApproval && pendingMcpApproval.call_id === p.call_id) {
    pendingMcpApproval = null;
    mcpapprovalcard.hidden = true;
    mcpapprovebtn.disabled = false;
    mcprejectbtn.disabled = false;
    mcpapprovebtn.textContent = t("mcp_hil_approve");
  }

  const target = messages[messages.length - 1];
  if (target && target.role === "assistant") {
    const nextCalls = [...(target.toolCalls ?? [])];
    const rec: ToolExecutionRecord = {
      call_id: p.call_id,
      server_name: p.server_name,
      tool_name: p.tool_name,
      arguments_preview: "",
      status: p.status,
      output_preview: p.output_preview,
    };
    const idx = nextCalls.findIndex((c) => c.call_id === p.call_id);
    if (idx >= 0) nextCalls[idx] = rec;
    else nextCalls.push(rec);
    target.toolCalls = nextCalls;
    renderchatthread();
  }

  if (p.status === "approved") {
    showminitoast(t("toast_s13_mcp", { tool: p.tool_name }), 2000);
  } else if (p.status === "error" && p.output_preview.startsWith("E26:")) {
    // F43: 서버 기동 실패·타임아웃·크래시(E26)는 스트림을 끊지 않으므로 여기서 배너 + [🔄 재시작] 노출
    showMcpToolErrorBanner(p);
  }

  // 백엔드는 원격 LLM일 때만 secret_detected=true를 보내고 결정이 올 때까지 대기한다.
  // 프론트에서 원격 여부를 다시 판정하면 판정이 어긋날 때 바가 안 떠 최대 10분 무응답이 되므로 그대로 따른다.
  if (p.secret_detected) {
    pendingMcpSecret = p;
    secretguarddesc.textContent = t("mcp_secret_guard_msg", { tool: p.tool_name });
    secretguardsample.textContent = p.secret_sample || "••••";
    secretguardbar.hidden = false;
  }
});

/** F43: 스트림 완료·오류 시 해당 요청의 승인 카드·툴 시크릿 확인 바를 정리한다 (취소 후 잔존 카드 클릭 시 무반응 방지) */
function clearPendingMcpUi(requestId: string): void {
  if (pendingMcpApproval && pendingMcpApproval.request_id === requestId) {
    pendingMcpApproval = null;
    mcpapprovalcard.hidden = true;
    mcpapprovebtn.disabled = false;
    mcprejectbtn.disabled = false;
    mcpapprovebtn.textContent = t("mcp_hil_approve");
  }
  if (pendingMcpSecret && pendingMcpSecret.request_id === requestId) {
    pendingMcpSecret = null;
    secretguardbar.hidden = true;
  }
  mcpCallServerIds.clear();
}

/** F43: 응답 끝의 E27 안내 문구를 제거한 본문 (화면 표시는 원문 유지) */
function stripE27Notice(text: string, noticeCode?: string | null): string {
  if (noticeCode !== "E27") return text;
  const idx = text.lastIndexOf("[E27]");
  return idx >= 0 ? text.slice(0, idx).trimEnd() : text;
}

/** F43: 툴 실행 E26 오류 배너 (diagnosis_kind 코드 태그 + [🔄 재시작] + [설정 열기]) */
function showMcpToolErrorBanner(p: AiToolResultPayload): void {
  // 형식: "E26:{diagnosis_kind}: {detail}"
  const rest = p.output_preview.slice(4);
  const sep = rest.indexOf(":");
  const kind = sep > 0 ? rest.slice(0, sep).trim() : "";
  const detail = sep > 0 ? rest.slice(sep + 1).trim() : rest.trim();
  showerror(`E26:${detail}`, (kind || null) as DiagnosisKind | null);
  const byName = currentaisettings?.mcp_servers?.find((s) => s.name === p.server_name)?.id ?? null;
  mcpRestartServerId = mcpCallServerIds.get(p.call_id) ?? byName;
  errormcprestartbtn.textContent = t("ai_mcp_restart");
  errormcprestartbtn.hidden = !mcpRestartServerId;
  mcpErrorRequestId = p.request_id;
}

errormcprestartbtn.addEventListener("click", async () => {
  const serverId = mcpRestartServerId;
  if (!serverId) return;
  errormcprestartbtn.disabled = true;
  try {
    const r = await restartmcpserver(serverId);
    if (r.ok) {
      errorel.hidden = true;
      mcpErrorRequestId = null;
      mcpRestartServerId = null;
      const name = currentaisettings?.mcp_servers?.find((s) => s.id === serverId)?.name ?? serverId;
      showminitoast(t("toast_s13_mcp", { tool: name }), 2000);
    } else {
      showerror(`E26:${r.detail}`, r.diagnosis_kind as DiagnosisKind);
      errormcprestartbtn.textContent = t("ai_mcp_restart");
      errormcprestartbtn.hidden = false;
    }
  } catch (err) {
    showerror(err);
  } finally {
    errormcprestartbtn.disabled = false;
  }
});

// F44: 비침습 음성(STT) 녹음 바 & quick-voice-input 1회 소비
function formatVoiceTimer(elapsedSecs: number, maxSecs: number): string {
  const cur = formatmmss(elapsedSecs);
  const lim = formatmmss(maxSecs);
  return `${cur} / ${lim}`;
}

function insertTextAtPromptCursor(text: string): void {
  const start = promptinput.selectionStart ?? promptinput.value.length;
  const end = promptinput.selectionEnd ?? promptinput.value.length;
  const before = promptinput.value.slice(0, start);
  const after = promptinput.value.slice(end);
  const spacer = before && !before.endsWith(" ") && !before.endsWith("\n") ? " " : "";
  const inserted = `${spacer}${text}`;
  promptinput.value = `${before}${inserted}${after}`;
  const cursor = before.length + inserted.length;
  promptinput.setSelectionRange(cursor, cursor);
  resizeinput();
  promptinput.focus();
}

const voiceRecorder = new VoiceRecorderController({
  onStateChange: (state) => {
    voicerecordbtn.setAttribute("aria-pressed", String(state === "recording"));
    if (state === "idle") {
      voicerecordbar.hidden = true;
      return;
    }
    voicerecordbar.dataset.state = state;
    voicerecordbar.hidden = false;
    voicereclabel.textContent =
      state === "recording" ? t("voice_recording_label") : t("voice_transcribing_label");
    voicestopbtn.hidden = state !== "recording";
    const sttProv = currentaisettings?.voice?.stt_provider ?? "active_openai";
    voicerecprovidertag.textContent =
      sttProv === "local_whisper" ? t("voice_tag_local_whisper") : t("voice_tag_byok");
  },
  onTick: (elapsed, maxSecs, level) => {
    voicerectimer.textContent = formatVoiceTimer(elapsed, maxSecs);
    voicerectimer.classList.toggle("is-near-limit", maxSecs - elapsed <= 10);
    const bars = voicewaveel.querySelectorAll<HTMLElement>("span");
    bars.forEach((bar, idx) => {
      const factor = 0.55 + ((idx % 3) * 0.22);
      const h = Math.max(3, Math.min(14, Math.round(level * 14 * factor)));
      bar.style.height = `${h}px`;
    });
  },
  onComplete: (res) => {
    insertTextAtPromptCursor(res.text);
    showminitoast(t("toast_s14_voice"), 2200);
    if (currentaisettings?.voice?.stt_auto_send) {
      formel.requestSubmit();
    }
  },
  onError: (errMsg) => {
    if (errMsg.includes("STT_EMPTY")) {
      showerror(`E28:${t("voice_empty_transcript")}`);
    } else {
      showerror(errMsg.startsWith("E") ? errMsg : `E28:${errMsg}`);
    }
  },
});

/**
 * R5: STT 사용 가능 판정 — 백엔드 `voice::effective_stt_base_url`과 동일 기준
 * - local_whisper: base URL이 비어 있어도 기본값(http://127.0.0.1:8000/v1)으로 동작하므로 설정됨
 * - custom_endpoint: base URL이 비어 있으면 E28
 */
function isSttConfigured(): boolean {
  const voice = currentaisettings?.voice;
  if (!voice || !voice.stt_enabled) return false;
  if (voice.stt_provider === "active_openai") {
    return Boolean(currentaisettings?.provider_configs?.openai?.has_api_key);
  }
  if (voice.stt_provider === "local_whisper") return true;
  return Boolean(voice.stt_base_url?.trim());
}

async function startVoiceRecordingFromUi(): Promise<void> {
  if (voiceRecorder.getState() === "recording") {
    voiceRecorder.stopAndTranscribe();
    return;
  }
  if (!isSttConfigured()) {
    showerror("E28:STT_NOT_CONFIGURED");
    return;
  }
  const maxSecs = ispro ? 120 : 60;
  voicerectimer.textContent = formatVoiceTimer(0, maxSecs);
  voicerectimer.classList.remove("is-near-limit");
  await voiceRecorder.start(maxSecs);
}

voicerecordbtn.addEventListener("click", () => {
  void startVoiceRecordingFromUi();
});

voicestopbtn.addEventListener("click", () => {
  voiceRecorder.stopAndTranscribe();
});

voicecancelbtn.addEventListener("click", () => {
  voiceRecorder.cancel();
});

let lastQuickVoiceId = 0;
function handleQuickVoiceInput(payload: QuickVoiceInputPayload): void {
  if (typeof payload.id === "number" && payload.id > 0) {
    if (payload.id <= lastQuickVoiceId) return;
    lastQuickVoiceId = payload.id;
  }
  if (!ispro) {
    showprobanner();
    return;
  }
  void startVoiceRecordingFromUi();
}

void listen<QuickVoiceInputPayload>("quick-voice-input", (event) => {
  handleQuickVoiceInput(event.payload);
  void takependingquickvoiceinput().catch(() => undefined);
})
  .then(() => takependingquickvoiceinput())
  .then((pending) => {
    if (pending) handleQuickVoiceInput(pending);
  })
  .catch(() => {});

// F45: 세션 내보내기 (.md / .json / 전체 백업)
sessionexportbtn.addEventListener("click", (e) => {
  e.stopPropagation();
  if (messages.length === 0) {
    showerror("E29:EXPORT_EMPTY_SESSION");
    return;
  }
  const willOpen = exportpopoverel.hidden;
  closeallpopovers();
  if (willOpen) {
    exportpopoverel.hidden = false;
    sessionexportbtn.setAttribute("aria-expanded", "true");
  }
});

async function runSessionExport(mode: "md" | "json" | "all_json"): Promise<void> {
  closeallpopovers();
  if ((mode === "json" || mode === "all_json") && !ispro) {
    showprobanner();
    return;
  }
  if (messages.length === 0 && mode !== "all_json") {
    showerror("E29:EXPORT_EMPTY_SESSION");
    return;
  }
  try {
    await persistactivesession();
    const ext = mode === "md" ? "md" : "json";
    const defaultName =
      mode === "all_json" ? "wobble-all-sessions.json" : `wobble-chat.${ext}`;
    const targetPath = await save({
      defaultPath: defaultName,
      filters: [{ name: ext.toUpperCase(), extensions: [ext] }],
    });
    if (!targetPath) return;

    if (mode === "all_json") {
      await exportallchatsessions(targetPath);
    } else {
      const sid = activesessionid ?? sessionsstore.active_session_id ?? "";
      if (!sid) {
        showerror("E29:EXPORT_EMPTY_SESSION");
        return;
      }
      await exportchatsession(sid, mode, targetPath);
    }
    showminitoast(t("toast_s15_export"), 2200);
  } catch (err) {
    showerror(err);
  }
}

exportmdbtn.addEventListener("click", () => void runSessionExport("md"));
exportjsonbtn.addEventListener("click", () => void runSessionExport("json"));
exportallbtn.addEventListener("click", () => void runSessionExport("all_json"));

// F45: /wf 다단계 AX 워크플로우 스테퍼 & 실행
function renderWorkflowStepper(
  wf: AxWorkflow,
  activeIdx: number,
  aborted: boolean,
): void {
  wfprogresstitle.textContent = `⚡ ${wf.name}`;
  const total = wf.steps.length;
  wfprogresscounter.textContent = aborted
    ? t("wf_aborted_badge")
    : t("wf_progress_counter", { step: Math.min(activeIdx + 1, total), total });
  wfstepperel.replaceChildren();
  wf.steps.forEach((step, idx) => {
    const li = document.createElement("li");
    li.className = "wf-step";
    if (idx < activeIdx) {
      li.dataset.state = "done";
      li.textContent = `✓ ${step.label}`;
    } else if (idx === activeIdx) {
      li.dataset.state = aborted ? "aborted" : "active";
      li.textContent = `${aborted ? "⏹" : "●"} ${step.label}`;
    } else {
      li.dataset.state = "pending";
      li.textContent = `${idx + 1}. ${step.label}`;
    }
    wfstepperel.append(li);
  });
  const pct = total > 0 ? Math.round(((aborted ? activeIdx : activeIdx + 1) / total) * 100) : 0;
  wfbarfillel.style.width = `${pct}%`;
}

/** F45: /wf 중지 (⏹ 버튼·Esc ① 공용) */
function abortRunningWorkflow(): void {
  workflowAbortFlag = true;
  // 원격 단계 직전 E24 확인 대기 중이면 대기 Promise를 취소로 풀어야 워크플로우가 멈춘다 (미해결 시 무한 대기)
  if (pendingRemoteGuardResolve) {
    const resolve = pendingRemoteGuardResolve;
    pendingRemoteGuardResolve = null;
    pendingRemoteGuardText = "";
    secretguardbar.hidden = true;
    resolve(null);
  }
  if (isstreaming && activerequestid) {
    void cancelpetai(activerequestid);
  }
}

wfstopbtn.addEventListener("click", () => {
  abortRunningWorkflow();
});

async function runWorkflowFromBubble(
  wf: AxWorkflow,
  inputArg: string,
  resumeState?: { startIndex: number; stepOutputs: string[]; stepSummaries: string[] },
): Promise<void> {
  if (busy || isWorkflowRunning) return;
  let initialInput = inputArg.trim();
  if (!initialInput && !resumeState) {
    try {
      initialInput = (await getclipboardtext()).trim();
    } catch {
      initialInput = "";
    }
  }
  if (!initialInput && !resumeState) {
    showerror("E15:EMPTY_CLIPBOARD");
    return;
  }

  isWorkflowRunning = true;
  workflowAbortFlag = false;
  wfprogressbar.hidden = false;
  const resumeBarEl = document.getElementById("wf-resume-bar");
  const varChipsEl = document.getElementById("wf-var-chips");
  if (resumeBarEl) resumeBarEl.hidden = true;
  if (varChipsEl) {
    varChipsEl.hidden = true;
    varChipsEl.replaceChildren();
  }
  renderWorkflowStepper(wf, resumeState?.startIndex ?? 0, false);

  try {
    const result = await executeAxWorkflow(
      wf,
      initialInput,
      {
        isPro: () => ispro,
        isAborted: () => workflowAbortFlag,
        onStepStart: (idx) => {
          renderWorkflowStepper(wf, idx, false);
        },
        onStepDone: (idx) => {
          renderWorkflowStepper(wf, idx + 1, false);
        },
        onVariablesResolved: (vars) => {
          if (!varChipsEl) return;
          varChipsEl.replaceChildren();
          for (const v of vars) {
            const chip = document.createElement("span");
            chip.className = "wf-var-chip mono";
            chip.textContent = v;
            varChipsEl.append(chip);
          }
          varChipsEl.hidden = vars.length === 0;
        },
        captureScreenContext: async () => {
          const cap = await capturescreen();
          setpendingcapture(cap);
          return cap.target_title || "screen";
        },
        getAttachedFileContext: () => {
          const first = attachments[0];
          if (!first) return null;
          return { path: first.file_path || first.name, text: first.text_content || "" };
        },
        runMcpTool: async (step, argsJson) => {
          const reqId = `wf_mcp_${Date.now()}`;
          activerequestid = reqId;
          try {
            const rec = await executeMcpToolDirect({
              requestId: reqId,
              serverId: step.mcp_server_id || "",
              toolName: step.mcp_tool_name || "",
              argumentsJson: argsJson,
            });
            // 거절·오류 결과를 빈 입력으로 다음 단계에 넘기지 않고 해당 단계에서 중단한다 ([이어서 실행]으로 재시도)
            if (rec.status === "rejected") throw new Error(`E27:${t("ai_err_e27")}`);
            if (rec.status === "error") throw new Error(rec.output_preview || "E26:unknown");
            return rec.output_preview || "";
          } finally {
            if (activerequestid === reqId) activerequestid = null;
          }
        },
        runOcrFile: async (filePath) => {
          const langStatus = await checkLocalOcrLanguages();
          if (!langStatus.available) throw new Error(t("err_e31_ocr_lang"));
          const res = await runLocalOcrOnFile(filePath, ispro ? undefined : 5);
          const scan = scanforsecrets([res.text]);
          if (scan.found) {
            pendingRemoteGuardText = res.text;
            secretguarddesc.textContent = t("e24_desc");
            secretguardsample.textContent = scan.sample;
            secretguardbar.hidden = false;
            const guarded = await new Promise<string | null>((resolve) => {
              pendingRemoteGuardResolve = resolve;
            });
            if (guarded === null) throw new Error("E24:CANCELLED");
            return guarded;
          }
          return res.text;
        },
        guardRemoteText: async (text) => {
          if (!currentaisettings) return text;
          const cfg = currentaisettings.provider_configs?.[currentaisettings.provider];
          if (!isremotecloudprovider(currentaisettings.provider, cfg?.base_url ?? "")) {
            return text;
          }
          const scan = scanforsecrets([text]);
          if (!scan.found) return text;
          pendingRemoteGuardText = text;
          secretguarddesc.textContent = t("e24_desc");
          secretguardsample.textContent = scan.sample;
          secretguardbar.hidden = false;
          return await new Promise<string | null>((resolve) => {
            pendingRemoteGuardResolve = resolve;
          });
        },
        runAiPrompt: async (prompt) => {
          return await new Promise<{ text: string; aborted: boolean }>((resolve, reject) => {
            pendingWorkflowStepResolve = resolve;
            pendingWorkflowStepReject = reject;
            void runai("chat", {
              prompt,
              bypassSecretGuard: true,
            }).catch((err) => {
              pendingWorkflowStepResolve = null;
              pendingWorkflowStepReject = null;
              reject(err instanceof Error ? err : new Error(String(err)));
            });
          });
        },
      },
      resumeState,
    );

    if (result.aborted) {
      renderWorkflowStepper(wf, result.completedSteps, true);
      if (result.failedStepIndex !== undefined && resumeBarEl) {
        const errSpan = document.getElementById("wf-resume-error");
        const resumeBtn = document.getElementById("btn-wf-resume") as HTMLButtonElement | null;
        if (errSpan) errSpan.textContent = result.errorMessage || t("s8_stopped");
        if (resumeBtn) {
          resumeBtn.textContent = t("wf_resume_btn", { step: result.failedStepIndex + 1 });
          resumeBtn.onclick = () => {
            void runWorkflowFromBubble(wf, initialInput, {
              startIndex: result.failedStepIndex!,
              stepOutputs: result.stepOutputs,
              stepSummaries: result.stepSummaries,
            });
          };
        }
        resumeBarEl.hidden = false;
      }
      showminitoast(t("s8_stopped"), 2200);
    } else {
      showminitoast(
        t("toast_s16_wf", { done: result.completedSteps, total: result.totalSteps }),
        2400,
      );
      if (result.stepSummaries.length > 0) {
        const lastMsg = messages[messages.length - 1];
        if (lastMsg && lastMsg.role === "assistant") {
          lastMsg.workflowName = wf.name;
          void persistactivesession();
        }
      }
      window.setTimeout(() => {
        if (!isWorkflowRunning) wfprogressbar.hidden = true;
      }, 1500);
    }
  } catch (err) {
    showerror(err);
    wfprogressbar.hidden = true;
  } finally {
    isWorkflowRunning = false;
    workflowAbortFlag = false;
  }
}

// ==================== v0.7.0 컨트롤러 & 이벤트 (V15~V18) ====================

const ocrHil = new OcrHilController({
  isPro: () => ispro,
  onSuccess: (res) => {
    const scan = scanforsecrets([res.text]);
    if (scan.found) {
      pendingRemoteGuardText = res.text;
      secretguarddesc.textContent = t("e24_desc");
      secretguardsample.textContent = scan.sample;
      secretguardbar.hidden = false;
      pendingRemoteGuardResolve = (guarded) => {
        if (guarded !== null) {
          tryaddattachment({
            kind: "office",
            name: `${res.file_name} (${res.pages_processed}p · OCR)`,
            size_bytes: guarded.length,
            text_content: guarded,
            file_path: res.file_path,
            doc_type: "pdf",
            page_or_sheet_count: res.pages_processed,
            ocr: true,
          });
          showminitoast(t("status_s18_ocr_done", { pages: res.pages_processed }), 2400);
        }
      };
      return;
    }
    tryaddattachment({
      kind: "office",
      name: `${res.file_name} (${res.pages_processed}p · OCR)`,
      size_bytes: res.text.length,
      text_content: res.text,
      file_path: res.file_path,
      doc_type: "pdf",
      page_or_sheet_count: res.pages_processed,
      ocr: true,
    });
    showminitoast(t("status_s18_ocr_done", { pages: res.pages_processed }), 2400);
  },
  onCaptureFallback: () => {
    void openregionselector();
  },
  onError: (code, msg) => {
    if (code !== "E31") showerror(msg);
  },
  onCancel: () => {
    promptinput.focus();
  },
});

const mcpBatch = new McpBatchApprovalController({
  onSubmitted: (approvedCount) => {
    if (approvedCount > 0) {
      void refreshMcpSessionChips();
    }
  },
  onRejectedAll: () => {
    showminitoast(t("s8_stopped"), 2000);
  },
  onError: (msg) => showerror(msg),
});

async function refreshMcpSessionChips(): Promise<void> {
  const container = document.getElementById("mcp-session-chips");
  if (!container) return;
  try {
    const entries = await listMcpSessionAllows();
    if (entries.length === 0) {
      container.hidden = true;
      container.replaceChildren();
      return;
    }
    container.replaceChildren();
    for (const e of entries) {
      const chip = document.createElement("span");
      chip.className = "mcp-session-chip";
      chip.textContent = t("mcp_session_chip", { tool: e.tool_name });
      const btn = document.createElement("button");
      btn.type = "button";
      btn.textContent = t("mcp_session_revoke");
      btn.addEventListener("click", () => {
        void revokeMcpSessionAllow(e.server_id, e.tool_name).then(() => refreshMcpSessionChips());
      });
      chip.append(btn);
      container.append(chip);
    }
    container.hidden = false;
  } catch {
    container.hidden = true;
  }
}

function showLocalOnlyBlockBanner(): void {
  const banner = document.getElementById("local-only-block-banner");
  const msgEl = document.getElementById("local-block-msg");
  const switchBtn = document.getElementById("btn-local-switch-ollama");
  const settingsBtn = document.getElementById("btn-local-open-settings");
  const closeBtn = document.getElementById("btn-local-block-close");
  if (!banner || !msgEl) return;
  msgEl.textContent = t("err_e30_local_only");
  if (switchBtn) {
    switchBtn.textContent = t("btn_switch_local_ollama");
    switchBtn.onclick = async () => {
      if (currentaisettings) {
        const updated = await saveaisettings({
          ...(currentaisettings as unknown as AiSettingsUpdateInput),
          provider: "ollama",
        });
        applyaisettingsstate(updated);
      }
      banner.hidden = true;
    };
  }
  if (settingsBtn) {
    settingsBtn.textContent = t("btn_open_privacy_settings");
    settingsBtn.onclick = () => {
      void opensettingswindow();
      banner.hidden = true;
    };
  }
  if (closeBtn) {
    closeBtn.onclick = () => {
      banner.hidden = true;
    };
  }
  banner.hidden = false;
}

let prevIndexState: string | null = null;
function applyKnowledgeIndexProgress(status: KnowledgeIndexProgressPayload): void {
  const bar = document.getElementById("bg-index-bar");
  const label = document.getElementById("bg-index-label");
  const fill = document.getElementById("bg-index-fill");
  const settingsBtn = document.getElementById("btn-bg-index-settings");
  if (!bar || !label || !fill) return;

  if (status.state === "indexing" && status.total_files > 0) {
    const pct = Math.min(100, Math.round((status.processed_files / status.total_files) * 100));
    label.textContent = `${t("bg_index_progress", { done: status.processed_files, total: status.total_files })} · ${t("bg_index_ready_hint", { done: status.processed_files })}`;
    fill.style.width = `${pct}%`;
    if (settingsBtn) {
      settingsBtn.textContent = t("bg_index_view_settings");
      settingsBtn.onclick = () => void opensettingswindow();
    }
    bar.hidden = false;
  } else {
    bar.hidden = true;
    if (prevIndexState === "indexing" && status.state === "idle") {
      showminitoast(t("status_s17_index_done", { count: status.total_files }), 2600);
      if (status.failures.length > 0) {
        showminitoast(t("err_e34_index_skipped"), 3000);
      }
    }
  }
  prevIndexState = status.state;
}

function applyAppContext(ctx: AppContextDetectedPayload): void {
  const bar = document.getElementById("app-context-bar");
  const chip = document.getElementById("app-context-chip");
  const roleEl = document.getElementById("app-context-role");
  const skillsEl = document.getElementById("app-context-skills");
  const closeBtn = document.getElementById("btn-app-context-close");
  if (!bar || !chip || !roleEl || !skillsEl) return;

  if (ctx.blocked || !ctx.profile) {
    bar.hidden = true;
    return;
  }
  chip.textContent = `💻 ${ctx.profile.display_name}`;
  chip.title = t("app_ctx_tooltip");
  const roleKey = ROLE_LABEL_KEYS[ctx.profile.recommended_role as AiRole];
  roleEl.textContent = `${t("app_ctx_role_prefix")} ${roleKey ? t(roleKey) : ctx.profile.recommended_role}`;
  skillsEl.replaceChildren();
  for (const sid of (ctx.profile.recommended_skill_ids ?? []).slice(0, 2)) {
    const skill = customskills.find((s) => s.id === sid);
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "app-skill-chip";
    btn.textContent = skill ? skill.label : sid;
    btn.addEventListener("click", () => {
      if (skill) {
        promptinput.value = skill.prompt;
        promptinput.focus();
      }
      bar.hidden = true;
    });
    skillsEl.append(btn);
  }
  if (closeBtn) {
    closeBtn.onclick = () => {
      bar.hidden = true;
    };
  }
  bar.hidden = false;
}

document.getElementById("btn-compare-run")?.addEventListener("click", () => {
  if (multiImages.length < 2) return;
  const prompt = promptinput.value.trim() || t("compare_prompt_default", { count: multiImages.length });
  void runai("screen_analyze", { prompt });
});

document.getElementById("btn-continue-other-model")?.addEventListener("click", async () => {
  const btn = document.getElementById("btn-continue-other-model") as HTMLButtonElement | null;
  const streamResumeBar = document.getElementById("stream-resume-bar");
  const nextProvider = btn?.dataset.nextProvider;
  const nextModel = btn?.dataset.nextModel;
  const partialText = btn?.dataset.partialText ?? "";
  if (!nextProvider) return;
  if (streamResumeBar) streamResumeBar.hidden = true;
  await runai("chat", {
    prompt: `Continue seamlessly from this partial answer:\n\n${partialText}`,
    bypassSecretGuard: false,
  });
  void nextModel;
});

void listen<KnowledgeIndexProgressPayload>("knowledge-index-progress", (event) => {
  applyKnowledgeIndexProgress(event.payload);
});

void listen<AppContextDetectedPayload>("app-context-detected", (event) => {
  applyAppContext(event.payload);
});

void listen<AiToolBatchApprovalRequiredPayload>("ai-tool-batch-approval-required", (event) => {
  const p = event.payload;
  if (!activerequestid || p.request_id !== activerequestid) return;
  mcpBatch.open(p);
  responseel.scrollTop = responseel.scrollHeight;
});

function handleWorkflowTrigger(payload: WorkflowTriggerPayload): void {
  const wf = (currentaisettings?.ax_workflows ?? []).find((w) => w.id === payload.workflow_id);
  if (!wf) return;
  if (payload.source === "schedule") {
    const holdBanner = document.getElementById("wf-trigger-hold-banner");
    const holdMsg = document.getElementById("wf-hold-msg");
    const contBtn = document.getElementById("btn-wf-hold-continue");
    const disBtn = document.getElementById("btn-wf-hold-dismiss");
    // 예약 트리거는 사용자 확인(HIL) 없이 실행하지 않는다 — 보류 배너 DOM이 없으면 실행하지 않고 종료 (fail-closed)
    if (!holdBanner || !holdMsg || !contBtn) return;
    {
      holdMsg.textContent = `${wf.name} — ${t("wf_hold_banner")}`;
      contBtn.textContent = t("wf_hold_continue");
      contBtn.onclick = () => {
        holdBanner.hidden = true;
        void runWorkflowFromBubble(wf, "");
      };
      if (disBtn) {
        disBtn.onclick = () => {
          holdBanner.hidden = true;
        };
      }
      holdBanner.hidden = false;
      return;
    }
  }
  void runWorkflowFromBubble(wf, "");
}

void listen<WorkflowTriggerPayload>("workflow-trigger", (event) => {
  handleWorkflowTrigger(event.payload);
});

void getKnowledgeIndexStatus().then(applyKnowledgeIndexProgress).catch(() => {});
void detectForegroundAppContext().then(applyAppContext).catch(() => {});
void refreshMcpSessionChips();
void takePendingWorkflowTrigger()
  .then((pending) => {
    if (pending) handleWorkflowTrigger(pending);
  })
  .catch(() => {});
