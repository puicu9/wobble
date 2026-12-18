import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import iconn2 from "../../src-tauri/icons/variants/n2-app128.png";
import iconn2a from "../../src-tauri/icons/variants/n2a-app128.png";
import iconn2b from "../../src-tauri/icons/variants/n2b-app128.png";
import iconn2c from "../../src-tauri/icons/variants/n2c-app128.png";
import { clearbanner, notify, notifypro, toast } from "../shared/feedback";
import { t, type I18nKey } from "../shared/i18n";
import {
  activatelicense,
  clearchatsessions,
  deactivatelicense,
  getaisettings,
  getappicon,
  getappversion,
  getentitlement,
  getknowledgeindexsummary,
  getKnowledgeIndexStatus,
  pauseKnowledgeIndexing,
  checkLocalOcrLanguages,
  getlanguage,
  getpetsettings,
  getthirdpartynotices,
  getusagestats,
  listaimodels,
  listchatsessions,
  reindexknowledgefolders,
  restartmcpserver,
  saveaisettings,
  savepetsettings,
  setappicon,
  setlanguage,
  starttrial,
  testaiconnection,
  testmcpserver,
  testwebhook,
  type AiConnectionDiagnosis,
  type AiModelOption,
  type AiProvider,
  type AiRole,
  type AiRoutingSettings,
  type AiSettingsUpdateInput,
  type AiSettingsView,
  type AppContextSettings,
  type AppIcon,
  type AxWorkflow,
  type AxWorkflowStep,
  type AxWorkflowStepKind,
  type CustomSkill,
  type EntitlementInfo,
  type KnowledgeIndexProgressPayload,
  type KnowledgeIndexSummary,
  type LanguageInfo,
  type LanguageSetting,
  type McpEnvVarInput,
  type McpServerConfigInput,
  type McpServerConfigView,
  type McpServerTestResult,
  type McpTransport,
  type OcrSettings,
  type PrivacyMode,
  type ProviderConfigUpdateInput,
  type ProviderConfigView,
  type QuickClipboardAction,
  type RoutingChainEntry,
  type SttProvider,
  type UsageStats,
  type VoiceSettingsUpdateInput,
  type VoiceSettingsView,
} from "../shared/settings";
import { PackAndClaudePanelController } from "./pack-panel";

/** Polar.sh 상용 결제 체크아웃 URL (출시 전 실제 상품 URL로 교체, 저장소 밖 상용 배포 문서 참고) */
const BUY_PRO_URL = "https://polar.sh";

const APP_ICONS: { id: AppIcon; key: I18nKey; url: string }[] = [
  { id: "n2", key: "icon_n2", url: iconn2 },
  { id: "n2a", key: "icon_n2a", url: iconn2a },
  { id: "n2b", key: "icon_n2b", url: iconn2b },
  { id: "n2c", key: "icon_n2c", url: iconn2c },
];

const AI_PROVIDERS: AiProvider[] = ["gemini", "openai", "claude", "ollama", "openai_compat"];

const AI_DEFAULT_MODELS: Record<AiProvider, string> = {
  gemini: "gemini-2.5-flash",
  openai: "gpt-4o-mini",
  claude: "claude-3-5-haiku-latest",
  ollama: "llama3.2-vision",
  openai_compat: "gpt-4o-mini",
};

/** R5: local_whisper 기본 STT 엔드포인트 (백엔드 voice::DEFAULT_LOCAL_WHISPER_URL과 동일) */
const DEFAULT_LOCAL_WHISPER_URL = "http://127.0.0.1:8000/v1";

const RISKY_SHORTCUTS = new Set(["alt+space", "ctrl+space", "alt+tab", "alt+f4"]);

function defaultproviderconfigs(): Record<AiProvider, ProviderConfigView> {
  return {
    gemini: { has_api_key: false, api_key_masked: "", model: "", base_url: "" },
    openai: { has_api_key: false, api_key_masked: "", model: "", base_url: "" },
    claude: { has_api_key: false, api_key_masked: "", model: "", base_url: "" },
    ollama: { has_api_key: false, api_key_masked: "", model: "", base_url: "http://localhost:11434" },
    openai_compat: { has_api_key: false, api_key_masked: "", model: "", base_url: "" },
  };
}

export interface ProPanelOptions {
  onlanguagechanged: (info: LanguageInfo) => void;
  onentitlementchanged: (info: EntitlementInfo) => void;
  onopenpro: () => void;
}

export interface ProPanelController {
  getentitlementinfo: () => EntitlementInfo;
  runstarttrial: () => Promise<void>;
  rerender: () => void;
}

/** S10 Pro / 정보 탭(언어·체험·라이선스 키·앱 아이콘 4종·오픈소스 고지)을 초기화한다. */
export function initpropanel(options: ProPanelOptions): ProPanelController {
  const planpillel = document.getElementById("plan-pill") as HTMLButtonElement;
  const plancardel = document.getElementById("plan-card") as HTMLElement;
  const plancardbadgeel = document.getElementById("plan-card-badge") as HTMLElement;
  const plancardtitleel = document.getElementById("plan-card-title") as HTMLElement;
  const plancarddescel = document.getElementById("plan-card-desc") as HTMLElement;
  const trialprogressel = document.getElementById("trial-progress") as HTMLElement;
  const trialbarfillel = document.getElementById("trial-bar-fill") as HTMLElement;
  const trialbarlabelel = document.getElementById("trial-bar-label") as HTMLElement;
  const starttrialbtn = document.getElementById("start-trial-btn") as HTMLButtonElement;
  const buyprobtn = document.getElementById("buy-pro-btn") as HTMLButtonElement;
  const licenseentryel = document.getElementById("license-entry") as HTMLElement;
  const licenseinput = document.getElementById("license-key-input") as HTMLInputElement;
  const activatebtn = document.getElementById("activate-license-btn") as HTMLButtonElement;
  const licenseactiveel = document.getElementById("license-active") as HTMLElement;
  const licensemaskedel = document.getElementById("license-key-masked") as HTMLInputElement;
  const deactivatebtn = document.getElementById("deactivate-license-btn") as HTMLButtonElement;
  const icongridel = document.getElementById("app-icon-cards") as HTMLElement;
  const langinputs = document.querySelectorAll<HTMLInputElement>('input[name="app_language"]');
  const aiproviderinputs = document.querySelectorAll<HTMLInputElement>('input[name="ai_provider"]');
  const providerdots = document.querySelectorAll<HTMLElement>("[data-provider-dot]");
  const aiapikeyrow = document.getElementById("ai-api-key-row") as HTMLElement;
  const aidpapibadge = document.getElementById("ai-dpapi-badge") as HTMLElement;
  const aiapikeyinput = document.getElementById("ai-api-key") as HTMLInputElement;
  const aiapikeytoggle = document.getElementById("ai-api-key-toggle") as HTMLButtonElement;
  const aikeyclearbtn = document.getElementById("ai-key-clear-btn") as HTMLButtonElement;
  const aiollamakeynote = document.getElementById("ai-ollama-key-note") as HTMLElement;
  const aimodelselect = document.getElementById("ai-model-select") as HTMLSelectElement;
  const aimodelinput = document.getElementById("ai-model") as HTMLInputElement;
  const aibaseurlrow = document.getElementById("ai-base-url-row") as HTMLElement;
  const aibaseurlinput = document.getElementById("ai-base-url") as HTMLInputElement;
  const urlpresetchips = document.querySelectorAll<HTMLButtonElement>("[data-url-preset]");
  const aidiagcard = document.getElementById("ai-diag-card") as HTMLElement;
  const aidiagtitle = document.getElementById("ai-diag-title") as HTMLElement;
  const aidiagcode = document.getElementById("ai-diag-code") as HTMLElement;
  const aidiaghint = document.getElementById("ai-diag-hint") as HTMLElement;
  const aidiagdetail = document.getElementById("ai-diag-detail") as HTMLElement;

  const aiknowledgecount = document.getElementById("ai-knowledge-count") as HTMLElement;
  const aiknowledgelist = document.getElementById("ai-knowledge-list") as HTMLElement;
  const aiknowledgeaddbtn = document.getElementById("ai-knowledge-add-btn") as HTMLButtonElement;
  const indexpilltotal = document.getElementById("index-pill-total") as HTMLElement;
  const indexpilloffice = document.getElementById("index-pill-office") as HTMLElement;
  const indexpillskipped = document.getElementById("index-pill-skipped") as HTMLElement;
  const indexupdatedel = document.getElementById("ai-knowledge-index-updated") as HTMLElement;
  const indexreindexbtn = document.getElementById("ai-knowledge-reindex-btn") as HTMLButtonElement;

  const aimcpcountel = document.getElementById("ai-mcp-count") as HTMLElement;
  const aimcplistel = document.getElementById("ai-mcp-list") as HTMLElement;
  const aimcpaddbtn = document.getElementById("ai-mcp-add-btn") as HTMLButtonElement;
  const aimcpsavebtn = document.getElementById("ai-mcp-save-btn") as HTMLButtonElement;

  const voicesttenabled = document.getElementById("voice-stt-enabled") as HTMLInputElement;
  const voicesttproviderinputs = document.querySelectorAll<HTMLInputElement>('input[name="voice_stt_provider"]');
  const voicestturlrow = document.getElementById("voice-stt-url-row") as HTMLElement;
  const voicestturlinput = document.getElementById("voice-stt-url") as HTMLInputElement;
  const voicesttmodelinput = document.getElementById("voice-stt-model") as HTMLInputElement;
  const voicesttlanginputs = document.querySelectorAll<HTMLInputElement>('input[name="voice_stt_lang"]');
  const voicesttkeyrow = document.getElementById("voice-stt-key-row") as HTMLElement;
  const voicesttdpapibadge = document.getElementById("voice-stt-dpapi-badge") as HTMLElement;
  const voicesttapikeyinput = document.getElementById("voice-stt-api-key") as HTMLInputElement;
  const voicesttkeytoggle = document.getElementById("voice-stt-key-toggle") as HTMLButtonElement;
  const voicesttkeyclear = document.getElementById("voice-stt-key-clear") as HTMLButtonElement;
  const voicesttautosend = document.getElementById("voice-stt-auto-send") as HTMLInputElement;
  const voiceshortcutinput = document.getElementById("voice-shortcut") as HTMLInputElement;
  const voicettsenabled = document.getElementById("voice-tts-enabled") as HTMLInputElement;
  const voicettsvoiceselect = document.getElementById("voice-tts-voice") as HTMLSelectElement;
  const voicettspreviewbtn = document.getElementById("voice-tts-preview-btn") as HTMLButtonElement;
  const voicettsrateinput = document.getElementById("voice-tts-rate") as HTMLInputElement;
  const voicettsrateout = document.getElementById("voice-tts-rate-out") as HTMLOutputElement;
  const voicettsautoread = document.getElementById("voice-tts-auto-read") as HTMLInputElement;
  const aivoicesavebtn = document.getElementById("ai-voice-save-btn") as HTMLButtonElement;

  const aiwfbuiltinel = document.getElementById("ai-workflows-builtin") as HTMLElement;
  const aiwfcountel = document.getElementById("ai-workflows-count") as HTMLElement;
  const aiwflistel = document.getElementById("ai-workflows-list") as HTMLElement;
  const aiwfaddbtn = document.getElementById("ai-workflow-add-btn") as HTMLButtonElement;
  const aiwfsavebtn = document.getElementById("ai-workflows-save-btn") as HTMLButtonElement;

  const aisavechathistory = document.getElementById("ai-save-chat-history") as HTMLInputElement;
  const aisessionssummary = document.getElementById("ai-sessions-summary") as HTMLElement;
  const aisessionsclearbtn = document.getElementById("ai-sessions-clear-btn") as HTMLButtonElement;
  const aisessionsclearconfirm = document.getElementById("ai-sessions-clear-confirm") as HTMLElement;
  const aisessionsclearconfirmbtn = document.getElementById("ai-sessions-clear-confirm-btn") as HTMLButtonElement;
  const aisessionsclearcancelbtn = document.getElementById("ai-sessions-clear-cancel-btn") as HTMLButtonElement;

  const aibubbleshortcutinput = document.getElementById("ai-bubble-shortcut") as HTMLInputElement;
  const aighostshortcutinput = document.getElementById("ai-ghost-shortcut") as HTMLInputElement;
  const aighostopacityinput = document.getElementById("ai-ghost-opacity") as HTMLInputElement;
  const aighostopacityvalue = document.getElementById("ai-ghost-opacity-value") as HTMLElement;
  aighostopacityinput.addEventListener("input", () => {
    aighostopacityvalue.textContent = `${aighostopacityinput.value}%`;
  });
  const aiquickclipshortcutinput = document.getElementById("ai-quick-clipboard-shortcut") as HTMLInputElement;
  const aiquickclipactionselect = document.getElementById("ai-quick-clipboard-action") as HTMLSelectElement;
  const shortcutconflictbanner = document.getElementById("shortcut-conflict-banner") as HTMLElement;
  const btnshortcutapplysafe = document.getElementById("btn-shortcut-apply-safe") as HTMLButtonElement;

  const ainotefilepathinput = document.getElementById("ai-note-file-path") as HTMLInputElement;
  const aiwebhookurlinput = document.getElementById("ai-webhook-url") as HTMLInputElement;
  const aiwebhooktestbtn = document.getElementById("ai-webhook-test-btn") as HTMLButtonElement;
  const aibriefingtimeinput = document.getElementById("ai-briefing-time") as HTMLInputElement;
  const ainotebrowsebtn = document.getElementById("ai-note-browse-btn") as HTMLButtonElement;
  const aitestbtn = document.getElementById("ai-test-btn") as HTMLButtonElement;
  const aisavebtn = document.getElementById("ai-save-btn") as HTMLButtonElement;
  const aistatusel = document.getElementById("ai-status") as HTMLElement;
  const airoleinputs = document.querySelectorAll<HTMLInputElement>('input[name="ai_role"]');
  const aiskillscountel = document.getElementById("ai-skills-count") as HTMLElement;
  const aiskillslotsel = document.getElementById("ai-skill-slots") as HTMLElement;
  const aiskilladdbtn = document.getElementById("ai-skill-add-btn") as HTMLButtonElement;
  const aiskillssavebtn = document.getElementById("ai-skills-save-btn") as HTMLButtonElement;
  const wellnessinputs = document.querySelectorAll<HTMLInputElement>('input[name="wellness_interval_min"]');
  const statsheadlineel = document.getElementById("stats-headline") as HTMLElement;
  const stataielem = document.getElementById("stat-ai-helps") as HTMLElement;
  const statpomoelem = document.getElementById("stat-pomodoros") as HTMLElement;
  const stattodoelem = document.getElementById("stat-todos-done") as HTMLElement;
  const appversionel = document.getElementById("app-version") as HTMLElement;
  const noticesbtn = document.getElementById("open-notices-btn") as HTMLButtonElement;
  const noticesdialog = document.getElementById("notices-dialog") as HTMLDialogElement;
  const noticespre = document.getElementById("notices-content") as HTMLElement;
  const noticesclosebtn = document.getElementById("notices-close-btn") as HTMLButtonElement;

  let entitlement: EntitlementInfo = {
    plan: "free",
    is_pro: false,
    trial_days_left: 0,
    trial_started_at: 0,
    license_id_masked: "",
    license_key_masked: "",
    seats: 0,
    store_edition: false,
    licensing_enabled: false,
  };
  let storedicon: AppIcon = "n2a";
  let langsetting: LanguageSetting = "auto";
  let aiprovider: AiProvider = "gemini";
  let providerConfigsView: Record<AiProvider, ProviderConfigView> = defaultproviderconfigs();
  let apiKeyUpdates: Record<AiProvider, string> = {
    gemini: "",
    openai: "",
    claude: "",
    ollama: "",
    openai_compat: "",
  };
  let clearApiKeys: Record<AiProvider, boolean> = {
    gemini: false,
    openai: false,
    claude: false,
    ollama: false,
    openai_compat: false,
  };
  let knowledgeFolders: string[] = [];
  let missingKnowledgeFolders: string[] = [];
  let savedSessionCount = 0;
  let savedBubbleShortcut = "Ctrl+Alt+A";
  let savedGhostShortcut = "Ctrl+Shift+G";
  let savedQuickClipShortcut = "Ctrl+Alt+Q";
  let savedQuickClipAction: QuickClipboardAction = "attach";
  let airole: AiRole = "general";
  let customskills: CustomSkill[] = [];
  let knowledgeSummary: KnowledgeIndexSummary = {
    total_files: 0,
    office_files: 0,
    skipped_no_text_files: 0,
    skipped_other_files: 0,
    updated_at: 0,
  };
  interface McpEnvDraft {
    key: string;
    is_secret: boolean;
    value_display: string;
    has_value: boolean;
    value_update: string;
    clear_value: boolean;
  }
  interface McpServerDraft {
    id: string;
    name: string;
    enabled: boolean;
    transport: McpTransport;
    command: string;
    argsText: string;
    cwd: string;
    env: McpEnvDraft[];
    endpoint_url: string;
    has_auth_token: boolean;
    auth_token_masked: string;
    auth_token_update: string;
    clear_auth_token: boolean;
    diag?: McpServerTestResult | null;
  }
  let mcpServers: McpServerDraft[] = [];
  let latestAiSettingsView: AiSettingsView | null = null;
  let routingState: AiRoutingSettings = {
    privacy_mode: "standard",
    allow_cloud_fallback: false,
    chain: [
      { provider: "gemini", model: "", enabled: true },
      { provider: "openai", model: "", enabled: false },
      { provider: "ollama", model: "", enabled: false },
    ],
    rules: {
      vision_provider: null,
      vision_model: null,
      long_context_provider: null,
      long_context_model: null,
      long_context_threshold_chars: 12000,
      secret_force_local_ollama: true,
    },
    compact_history_enabled: false,
  };
  let appContextState: AppContextSettings = {
    enabled: false,
    custom_profiles: [],
    user_blocklist: [],
  };
  let ocrState: OcrSettings = {
    bg_folder_ocr_enabled: false,
    preferred_lang: "auto",
  };
  let knowledgeOllamaEmbed = false;
  let voiceView: VoiceSettingsView = {
    stt_enabled: false,
    stt_provider: "active_openai",
    stt_base_url: "",
    stt_model: "whisper-1",
    stt_lang: "auto",
    stt_auto_send: false,
    has_stt_api_key: false,
    stt_api_key_masked: "",
    voice_shortcut: "",
    tts_enabled: true,
    tts_auto_read: false,
    tts_voice: "",
    tts_rate: 1.0,
  };
  let sttApiKeyUpdate = "";
  let clearSttApiKey = false;
  let savedVoiceShortcut = "";
  let axWorkflows: AxWorkflow[] = [];
  let savedwellnessmin = 0;
  let usagestats: UsageStats = { ai_help_count: 0, pomodoro_sessions: 0, completed_todos: 0 };

  function renderusagestats() {
    const total = usagestats.ai_help_count + usagestats.pomodoro_sessions + usagestats.completed_todos;
    statsheadlineel.textContent = t("stats_headline", { count: total });
    stataielem.textContent = `${usagestats.ai_help_count}${t("stats_unit_times")}`;
    statpomoelem.textContent = `${usagestats.pomodoro_sessions}${t("stats_unit_sessions")}`;
    stattodoelem.textContent = `${usagestats.completed_todos}${t("stats_unit_items")}`;
  }

  function syncwellnessradios(val: number) {
    savedwellnessmin = val;
    wellnessinputs.forEach((el) => {
      el.checked = Number(el.value) === val;
    });
  }

  function renderskillslots() {
    const maxSkills = entitlement.is_pro ? 12 : 4;
    aiskillscountel.textContent = `${customskills.length}/${maxSkills}`;
    aiskilladdbtn.disabled = customskills.length >= maxSkills;
    aiskillslotsel.replaceChildren();

    customskills.forEach((skill, idx) => {
      const row = document.createElement("div");
      row.className = "skill-slot-row";

      const labelinput = document.createElement("input");
      labelinput.type = "text";
      labelinput.maxLength = 20;
      labelinput.value = skill.label;
      labelinput.placeholder = t("skill_label_placeholder");
      labelinput.addEventListener("input", () => {
        labelinput.removeAttribute("aria-invalid");
        customskills[idx] = { ...customskills[idx], label: labelinput.value };
      });

      const promptinput = document.createElement("input");
      promptinput.type = "text";
      promptinput.maxLength = 2000;
      promptinput.value = skill.prompt;
      promptinput.placeholder = t("skill_prompt_placeholder");
      promptinput.addEventListener("input", () => {
        promptinput.removeAttribute("aria-invalid");
        customskills[idx] = { ...customskills[idx], prompt: promptinput.value };
      });

      const delbtn = document.createElement("button");
      delbtn.type = "button";
      delbtn.textContent = t("btn_delete");
      delbtn.addEventListener("click", () => {
        customskills.splice(idx, 1);
        clearbanner("ai-skills");
        renderskillslots();
      });

      row.append(labelinput, promptinput, delbtn);
      aiskillslotsel.append(row);
    });
  }

  function validatecustomskills(): boolean {
    const rows = Array.from(aiskillslotsel.querySelectorAll<HTMLElement>(".skill-slot-row"));
    let valid = true;
    rows.forEach((row, idx) => {
      const inputs = row.querySelectorAll<HTMLInputElement>("input");
      const labelEl = inputs[0];
      const promptEl = inputs[1];
      const label = customskills[idx]?.label.trim() ?? "";
      const prompt = customskills[idx]?.prompt.trim() ?? "";
      if (!label || label.length > 20) {
        labelEl?.setAttribute("aria-invalid", "true");
        valid = false;
      }
      if (!prompt || prompt.length > 500) {
        promptEl?.setAttribute("aria-invalid", "true");
        valid = false;
      }
    });
    if (!valid) {
      notify("ai-skills", "warning", t("e19_title"), t("e19_skill_empty"));
    }
    return valid;
  }

  function renderknowledgefolders() {
    aiknowledgecount.textContent = `${knowledgeFolders.length}/3`;
    aiknowledgeaddbtn.disabled = knowledgeFolders.length >= 3;
    aiknowledgelist.replaceChildren();

    if (knowledgeFolders.length === 0) {
      const empty = document.createElement("p");
      empty.className = "form-note";
      empty.textContent = t("knowledge_empty_note");
      aiknowledgelist.append(empty);
      return;
    }

    const missingSet = new Set(missingKnowledgeFolders);
    knowledgeFolders.forEach((folder, idx) => {
      const row = document.createElement("div");
      row.className = "knowledge-row";

      const pathEl = document.createElement("span");
      pathEl.className = "knowledge-path mono";
      pathEl.textContent = folder;
      pathEl.title = folder;
      row.append(pathEl);

      if (missingSet.has(folder)) {
        const missBadge = document.createElement("span");
        missBadge.className = "knowledge-missing-badge";
        missBadge.textContent = t("badge_path_missing");
        row.append(missBadge);
      }

      const actions = document.createElement("div");
      actions.className = "knowledge-row-actions";

      const openBtn = document.createElement("button");
      openBtn.type = "button";
      openBtn.textContent = t("btn_open_folder");
      openBtn.addEventListener("click", () => {
        void openPath(folder).catch(() => {
          notify("ai-knowledge", "warning", t("e23_title"), t("e23_desc"));
        });
      });

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.textContent = t("btn_delete");
      delBtn.addEventListener("click", () => {
        knowledgeFolders.splice(idx, 1);
        clearbanner("ai-knowledge");
        renderknowledgefolders();
      });

      actions.append(openBtn, delBtn);
      row.append(actions);
      aiknowledgelist.append(row);
    });
  }

  function rendersessionssummary() {
    aisessionssummary.textContent = t("sessions_summary", { count: savedSessionCount });
  }

  function checkriskyshortcuts() {
    const vals = [
      aibubbleshortcutinput.value.trim().toLowerCase(),
      aighostshortcutinput.value.trim().toLowerCase(),
      aiquickclipshortcutinput.value.trim().toLowerCase(),
    ];
    const risky = vals.some((v) => RISKY_SHORTCUTS.has(v));
    shortcutconflictbanner.hidden = !risky;
  }

  function syncproviderdots() {
    providerdots.forEach((dot) => {
      const p = dot.dataset.providerDot as AiProvider | undefined;
      if (!p) return;
      const cfg = providerConfigsView[p];
      const configured =
        p === "ollama" || p === "openai_compat"
          ? Boolean(cfg?.base_url?.trim())
          : Boolean(cfg?.has_api_key && !clearApiKeys[p]) || Boolean(apiKeyUpdates[p]?.trim());
      dot.hidden = !configured;
    });
  }

  function syncaifields() {
    aiproviderinputs.forEach((el) => {
      el.checked = el.value === aiprovider;
    });
    const isollama = aiprovider === "ollama";
    const needsurl = aiprovider === "ollama" || aiprovider === "openai_compat";
    aiapikeyrow.hidden = isollama;
    aiollamakeynote.hidden = !isollama;
    aibaseurlrow.hidden = !needsurl;

    const cfg = providerConfigsView[aiprovider];
    const willClear = clearApiKeys[aiprovider];
    const hasSavedKey = Boolean(cfg?.has_api_key) && !willClear;

    aidpapibadge.dataset.saved = String(hasSavedKey);
    aidpapibadge.textContent = hasSavedKey
      ? `${t("dpapi_saved_badge")} · ${cfg.api_key_masked}`
      : t("dpapi_empty_badge");
    aikeyclearbtn.hidden = !hasSavedKey;

    aiapikeyinput.value = apiKeyUpdates[aiprovider] ?? "";
    aiapikeyinput.placeholder = hasSavedKey
      ? t("ai_api_key_keep_placeholder")
      : t("ai_api_key_placeholder");
    aimodelinput.value = cfg?.model ?? "";
    aimodelinput.placeholder = t("ai_model_placeholder", { model: AI_DEFAULT_MODELS[aiprovider] });
    aibaseurlinput.value = cfg?.base_url || (isollama ? "http://localhost:11434" : "");
    aibaseurlinput.placeholder = isollama ? t("ai_base_url_placeholder") : t("ai_compat_url_placeholder");
    ainotefilepathinput.placeholder = t("ai_note_file_placeholder");
    aiwebhookurlinput.placeholder = t("ai_webhook_placeholder");
    syncproviderdots();
  }

  function stashcurrentprovideredits() {
    const prevCfg = providerConfigsView[aiprovider];
    providerConfigsView[aiprovider] = {
      ...prevCfg,
      model: aimodelinput.value.trim(),
      base_url: aibaseurlinput.value.trim(),
    };
    apiKeyUpdates[aiprovider] = aiapikeyinput.value.trim();
  }

  function clearmodelselect() {
    aimodelselect.replaceChildren();
    aimodelselect.hidden = true;
  }

  function fillmodelselect(models: AiModelOption[]) {
    if (models.length === 0) {
      clearmodelselect();
      return;
    }
    aimodelselect.replaceChildren();
    const placeholder = document.createElement("option");
    placeholder.value = "";
    placeholder.textContent = t("ai_model_select_placeholder", { count: models.length });
    aimodelselect.appendChild(placeholder);

    for (const m of models) {
      const opt = document.createElement("option");
      opt.value = m.id;
      opt.textContent = m.label;
      aimodelselect.appendChild(opt);
    }

    const current = aimodelinput.value.trim();
    aimodelselect.value = models.some((m) => m.id === current) ? current : "";
    aimodelselect.hidden = false;
  }

  function renderdiagcard(diag: AiConnectionDiagnosis) {
    aidiagcard.hidden = false;
    aidiagcard.dataset.ok = String(diag.ok);
    aidiagcard.dataset.kind = diag.kind;
    aidiagcard.setAttribute("role", diag.ok ? "status" : "alert");

    const titleKeyMap: Record<string, I18nKey> = {
      ok: "diag_title_ok",
      ollama_unreachable: "diag_title_ollama_unreachable",
      ollama_model_missing: "diag_title_ollama_model_missing",
      auth_failed: "diag_title_auth_failed",
      proxy_or_tls: "diag_title_proxy_or_tls",
      rate_limit: "diag_title_rate_limit",
      unknown: "diag_title_unknown",
    };
    const hintKeyMap: Record<string, I18nKey> = {
      ok: "diag_hint_ok",
      ollama_unreachable: "diag_hint_ollama_unreachable",
      ollama_model_missing: "diag_hint_ollama_model_missing",
      auth_failed: "diag_hint_auth_failed",
      proxy_or_tls: "diag_hint_proxy_or_tls",
      rate_limit: "diag_hint_rate_limit",
      unknown: "diag_hint_unknown",
    };

    const tKey = titleKeyMap[diag.kind] ?? "diag_title_unknown";
    const hKey = hintKeyMap[diag.kind] ?? "diag_hint_unknown";
    aidiagtitle.textContent = `${t(tKey)} (${t("diag_latency", { ms: diag.latency_ms })})`;
    aidiagcode.textContent = diag.kind;
    aidiaghint.textContent = t(hKey, { model: diag.model || AI_DEFAULT_MODELS[aiprovider] });
    if (diag.detail?.trim()) {
      aidiagdetail.textContent = diag.detail;
      aidiagdetail.hidden = false;
    } else {
      aidiagdetail.hidden = true;
    }
  }

  function readaisettings(): AiSettingsUpdateInput {
    stashcurrentprovideredits();
    const configs = {} as Record<AiProvider, ProviderConfigUpdateInput>;
    for (const p of AI_PROVIDERS) {
      const slot = providerConfigsView[p];
      const keyUpdate = apiKeyUpdates[p]?.trim() || "";
      configs[p] = {
        api_key_update: keyUpdate ? keyUpdate : null,
        clear_api_key: Boolean(clearApiKeys[p]),
        model: slot?.model ?? "",
        base_url: slot?.base_url || (p === "ollama" ? "http://localhost:11434" : ""),
      };
    }

    return {
      provider: aiprovider,
      provider_configs: configs,
      bubble_shortcut: aibubbleshortcutinput.value.trim(),
      ghost_shortcut: aighostshortcutinput.value.trim(),
      ghost_opacity: Number(aighostopacityinput.value) || 36,
      quick_clipboard_shortcut: aiquickclipshortcutinput.value.trim(),
      quick_clipboard_action: (aiquickclipactionselect.value as QuickClipboardAction) || "attach",
      note_file_path: ainotefilepathinput.value.trim(),
      webhook_url: aiwebhookurlinput.value.trim(),
      daily_briefing_time: aibriefingtimeinput.value.trim(),
      knowledge_folders: [...knowledgeFolders],
      save_chat_history: aisavechathistory.checked,
      ai_role: airole,
      custom_skills: customskills.map((s, idx) => ({
        id: s.id || `skill_${idx + 1}`,
        label: s.label.trim(),
        prompt: s.prompt.trim(),
        category: s.category?.trim() || "",
      })),
      mcp_servers: mcpServers.map(buildMcpServerInput),
      voice: readVoiceSettings(),
      ax_workflows: axWorkflows.map((wf, idx) => ({
        id: wf.id || `wf_${idx + 1}`,
        name: wf.name.trim(),
        description: wf.description.trim(),
        shortcut: wf.shortcut?.trim() || null,
        schedule_enabled: Boolean(wf.schedule_enabled),
        schedule_time: wf.schedule_time?.trim() || null,
        steps: wf.steps.slice(0, entitlement.is_pro ? 5 : 3).map((st) => ({
          kind: st.kind,
          label: st.label.trim(),
          prompt_template: st.kind === "ai_prompt" ? (st.prompt_template ?? "") : null,
          note_profile: st.kind === "save_note" ? (st.note_profile || null) : null,
          knowledge_query: st.kind === "knowledge_search" ? (st.knowledge_query ?? null) : null,
          mcp_server_id: st.kind === "mcp_tool" ? (st.mcp_server_id ?? null) : null,
          mcp_tool_name: st.kind === "mcp_tool" ? (st.mcp_tool_name ?? null) : null,
          mcp_args_template: st.kind === "mcp_tool" ? (st.mcp_args_template ?? null) : null,
          ocr_file_path: st.kind === "ocr_file" ? (st.ocr_file_path ?? null) : null,
          disabled_by_import: Boolean(st.disabled_by_import),
        })),
      })),
      routing: routingState,
      app_context: appContextState,
      ocr: ocrState,
      knowledge_ollama_embed: knowledgeOllamaEmbed,
    };
  }

  function fillaisettings(ai: AiSettingsView) {
    latestAiSettingsView = ai;
    aiprovider = (AI_PROVIDERS.includes(ai.provider) ? ai.provider : "gemini") as AiProvider;
    const baseConfigs = defaultproviderconfigs();
    for (const p of AI_PROVIDERS) {
      if (ai.provider_configs?.[p]) {
        baseConfigs[p] = { ...ai.provider_configs[p] };
      }
      apiKeyUpdates[p] = "";
      clearApiKeys[p] = false;
    }
    providerConfigsView = baseConfigs;

    savedBubbleShortcut = ai.bubble_shortcut ?? "Ctrl+Alt+A";
    savedGhostShortcut = ai.ghost_shortcut ?? "Ctrl+Shift+G";
    savedQuickClipShortcut = ai.quick_clipboard_shortcut ?? "Ctrl+Alt+Q";
    savedQuickClipAction = ai.quick_clipboard_action ?? "attach";

    aibubbleshortcutinput.value = savedBubbleShortcut;
    aighostshortcutinput.value = savedGhostShortcut;
    const ghostOp = String(ai.ghost_opacity ?? 36);
    aighostopacityinput.value = ghostOp;
    aighostopacityvalue.textContent = `${ghostOp}%`;
    aiquickclipshortcutinput.value = savedQuickClipShortcut;
    aiquickclipactionselect.value = savedQuickClipAction;
    checkriskyshortcuts();

    ainotefilepathinput.value = ai.note_file_path ?? "";
    aiwebhookurlinput.value = ai.webhook_url ?? "";
    aibriefingtimeinput.value = ai.daily_briefing_time ?? "";

    knowledgeFolders = Array.isArray(ai.knowledge_folders) ? [...ai.knowledge_folders] : [];
    missingKnowledgeFolders = Array.isArray(ai.missing_knowledge_folders)
      ? [...ai.missing_knowledge_folders]
      : [];
    renderknowledgefolders();

    aisavechathistory.checked = ai.save_chat_history ?? true;
    airole = (ai.ai_role as AiRole) || "general";
    airoleinputs.forEach((el) => {
      el.checked = el.value === airole;
    });
    customskills = Array.isArray(ai.custom_skills) ? ai.custom_skills.map((s) => ({ ...s })) : [];
    renderskillslots();

    if (Array.isArray(ai.mcp_servers)) {
      mcpServers = ai.mcp_servers.map((srv: McpServerConfigView) => ({
        id: srv.id,
        name: srv.name,
        enabled: srv.enabled,
        transport: srv.transport ?? "stdio",
        command: srv.command,
        argsText: srv.args.join("\n"),
        cwd: srv.cwd ?? "",
        env: srv.env.map((e) => ({
          key: e.key,
          is_secret: e.is_secret,
          value_display: e.value_display,
          has_value: e.has_value,
          value_update: "",
          clear_value: false,
        })),
        endpoint_url: srv.endpoint_url ?? "",
        has_auth_token: Boolean(srv.has_auth_token),
        auth_token_masked: srv.auth_token_masked ?? "",
        auth_token_update: "",
        clear_auth_token: false,
        diag: null,
      }));
    }
    renderMcpServers();

    if (ai.routing) {
      routingState = {
        ...ai.routing,
        chain: ai.routing.chain.map((c) => ({ ...c })),
        rules: { ...ai.routing.rules },
      };
    }
    renderRoutingUi();

    if (ai.app_context) {
      appContextState = {
        ...ai.app_context,
        custom_profiles: [...(ai.app_context.custom_profiles ?? [])],
        user_blocklist: [...(ai.app_context.user_blocklist ?? [])],
      };
    }
    if (ai.ocr) {
      ocrState = { ...ai.ocr };
    }
    knowledgeOllamaEmbed = Boolean(ai.knowledge_ollama_embed);
    const ollamaEmbedEl = document.getElementById("ai-knowledge-ollama-embed") as HTMLInputElement | null;
    if (ollamaEmbedEl) ollamaEmbedEl.checked = knowledgeOllamaEmbed;
    renderAppContextUi();

    if (ai.voice) {
      fillVoiceSettings(ai.voice);
    }

    if (Array.isArray(ai.ax_workflows)) {
      axWorkflows = ai.ax_workflows.map((wf) => ({
        ...wf,
        steps: wf.steps.map((st) => ({ ...st })),
      }));
    }
    renderWorkflows();

    syncaifields();
  }

  function rendericons() {
    icongridel.replaceChildren();
    for (const { id, key, url } of APP_ICONS) {
      const name = t(key);
      const label = document.createElement("label");
      label.className = "option-card";
      label.title = name;

      const radio = document.createElement("input");
      radio.type = "radio";
      radio.name = "app_icon";
      radio.value = id;
      radio.checked = storedicon === id;

      const thumb = document.createElement("span");
      thumb.className = "thumb";
      const img = document.createElement("img");
      img.src = url;
      img.alt = "";
      img.draggable = false;
      thumb.append(img);

      const text = document.createElement("span");
      text.textContent = name;

      label.append(radio, thumb, text);
      icongridel.append(label);
    }
  }

  function renderentitlement() {
    document.documentElement.dataset.pro = String(entitlement.is_pro);
    document.documentElement.dataset.licensing = entitlement.licensing_enabled ? "on" : "off";
    planpillel.dataset.plan = entitlement.plan;
    plancardel.dataset.plan = entitlement.plan;

    if (entitlement.plan === "trial") {
      const days = entitlement.trial_days_left || 1;
      const used = Math.max(1, 8 - days);
      const pill = t("plan_pill_trial", { days });
      planpillel.textContent = pill;
      plancardbadgeel.textContent = pill;
      plancardbadgeel.dataset.plan = "trial";
      plancardtitleel.textContent = t("plan_trial_title", { days });
      plancarddescel.textContent = t("plan_trial_desc");
      trialprogressel.hidden = false;
      trialbarfillel.style.width = `${Math.round((used / 7) * 100)}%`;
      trialbarlabelel.textContent = t("plan_trial_bar", { used, days });
      starttrialbtn.hidden = true;
      buyprobtn.hidden = entitlement.store_edition;
      licenseentryel.hidden = false;
      licenseactiveel.hidden = true;
      clearbanner("license");
    } else if (entitlement.plan === "expired") {
      planpillel.textContent = t("plan_pill_expired");
      plancardbadgeel.textContent = t("plan_pill_expired");
      plancardbadgeel.dataset.plan = "expired";
      plancardtitleel.textContent = t("plan_expired_title");
      plancarddescel.textContent = t("plan_expired_desc");
      trialprogressel.hidden = true;
      starttrialbtn.hidden = true;
      buyprobtn.hidden = entitlement.store_edition;
      licenseentryel.hidden = false;
      licenseactiveel.hidden = true;
      notify("license", "warning", t("e13_title"), t("e13_desc"));
    } else if (entitlement.plan === "pro") {
      planpillel.textContent = t("plan_pill_pro");
      plancardbadgeel.textContent = t("plan_pill_pro");
      plancardbadgeel.dataset.plan = "pro";
      plancardtitleel.textContent = t("plan_pro_title");
      plancarddescel.textContent = t("plan_pro_desc", {
        id: entitlement.license_id_masked || "WOB1",
        seats: entitlement.seats || 3,
      });
      trialprogressel.hidden = true;
      starttrialbtn.hidden = true;
      buyprobtn.hidden = true;
      licenseentryel.hidden = true;
      licenseactiveel.hidden = false;
      licensemaskedel.value = entitlement.license_key_masked || "WOB1.••••••••••••••••";
      clearbanner("license");
    } else {
      planpillel.textContent = t("plan_pill_free");
      plancardbadgeel.textContent = t("plan_pill_free");
      plancardbadgeel.dataset.plan = "free";
      plancardtitleel.textContent = t("plan_free_title");
      plancarddescel.textContent = t("plan_free_desc");
      trialprogressel.hidden = true;
      starttrialbtn.hidden = entitlement.trial_started_at > 0;
      buyprobtn.hidden = entitlement.store_edition;
      licenseentryel.hidden = false;
      licenseactiveel.hidden = true;
      clearbanner("license");
    }
    if (entitlement.is_pro) {
      clearbanner("app-icon");
      clearbanner("ai-skills");
      clearbanner("wellness");
    }
  }

  function applyentitlement(next: EntitlementInfo) {
    entitlement = next;
    renderentitlement();
    options.onentitlementchanged(next);
  }

  async function runstarttrial() {
    try {
      const next = await starttrial();
      applyentitlement(next);
      toast("success", t("s2_trial_started"));
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      if (msg === "TRIAL_ALREADY_USED") {
        notify("license", "warning", t("e13_title"), t("e13_desc"));
        options.onopenpro();
      } else {
        console.error("체험 시작 실패:", error);
      }
    }
  }

  starttrialbtn.addEventListener("click", () => void runstarttrial());

  buyprobtn.addEventListener("click", () => {
    void openUrl(BUY_PRO_URL).catch((error) => console.error("외부 구매 링크 열기 실패:", error));
  });

  licenseinput.addEventListener("input", () => {
    licenseinput.removeAttribute("aria-invalid");
  });

  activatebtn.addEventListener("click", async () => {
    const key = licenseinput.value.trim();
    if (!key) {
      licenseinput.setAttribute("aria-invalid", "true");
      notify("license", "danger", t("e11_title"), t("e11_desc"));
      return;
    }
    try {
      const next = await activatelicense(key);
      licenseinput.value = "";
      licenseinput.removeAttribute("aria-invalid");
      applyentitlement(next);
      toast("success", t("s2_pro_activated"));
    } catch (error) {
      console.error("라이선스 활성화 실패:", error);
      licenseinput.setAttribute("aria-invalid", "true");
      notify("license", "danger", t("e11_title"), t("e11_desc"));
    }
  });

  deactivatebtn.addEventListener("click", () => {
    notify("license", "warning", t("deactivate_confirm_title"), t("deactivate_confirm_desc"), [
      {
        label: t("btn_confirm_deactivate"),
        primary: true,
        onClick: () => {
          void deactivatelicense()
            .then((next) => {
              clearbanner("license");
              applyentitlement(next);
              toast("success", t("s2_deactivated"));
            })
            .catch((error) => console.error("라이선스 해제 실패:", error));
        },
      },
      {
        label: t("btn_cancel"),
        onClick: () => clearbanner("license"),
      },
    ]);
  });

  icongridel.addEventListener("change", async (event) => {
    const input = event.target as HTMLInputElement;
    if (input.name !== "app_icon") return;
    const chosen = input.value as AppIcon;
    if (!entitlement.is_pro) {
      // 비Pro: 카드 선택 미리 확인은 허용하되 저장은 차단하고 E10 안내 (V19)
      notifypro("app-icon", {
        canTrial: entitlement.trial_started_at === 0,
        onStartTrial: () => void runstarttrial(),
        onOpenPro: options.onopenpro,
      });
      return;
    }
    try {
      storedicon = await setappicon(chosen);
      clearbanner("app-icon");
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      if (msg.startsWith("PRO_REQUIRED:")) {
        notifypro("app-icon", {
          canTrial: entitlement.trial_started_at === 0,
          onStartTrial: () => void runstarttrial(),
          onOpenPro: options.onopenpro,
        });
      } else {
        console.error("앱 아이콘 변경 실패:", error);
      }
    }
  });

  langinputs.forEach((input) => {
    input.addEventListener("change", async () => {
      if (!input.checked) return;
      try {
        const info = await setlanguage(input.value as LanguageSetting);
        langsetting = info.setting;
        options.onlanguagechanged(info);
      } catch (error) {
        console.error("언어 설정 저장 실패:", error);
      }
    });
  });

  aiproviderinputs.forEach((input) => {
    input.addEventListener("change", () => {
      if (!input.checked) return;
      stashcurrentprovideredits();
      aiprovider = input.value as AiProvider;
      aistatusel.textContent = "";
      delete aistatusel.dataset.tone;
      aidiagcard.hidden = true;
      aibaseurlinput.removeAttribute("aria-invalid");
      clearbanner("ai-provider");
      clearmodelselect();
      syncaifields();
    });
  });

  aikeyclearbtn.addEventListener("click", () => {
    clearApiKeys[aiprovider] = true;
    apiKeyUpdates[aiprovider] = "";
    aiapikeyinput.value = "";
    syncaifields();
  });

  aiapikeyinput.addEventListener("input", () => {
    apiKeyUpdates[aiprovider] = aiapikeyinput.value.trim();
    if (apiKeyUpdates[aiprovider]) {
      clearApiKeys[aiprovider] = false;
    }
    syncproviderdots();
  });

  aibaseurlinput.addEventListener("input", () => {
    aibaseurlinput.removeAttribute("aria-invalid");
    clearbanner("ai-provider");
  });

  urlpresetchips.forEach((btn) => {
    btn.addEventListener("click", () => {
      const preset = btn.dataset.urlPreset ?? "";
      if (!preset) return;
      aibaseurlinput.value = preset;
      aibaseurlinput.removeAttribute("aria-invalid");
      clearbanner("ai-provider");
    });
  });

  aimodelselect.addEventListener("change", () => {
    if (aimodelselect.value) {
      aimodelinput.value = aimodelselect.value;
    }
  });

  aimodelinput.addEventListener("input", () => {
    if (aimodelselect.hidden) return;
    const typed = aimodelinput.value.trim();
    const matched = Array.from(aimodelselect.options).some((opt) => opt.value === typed);
    aimodelselect.value = matched ? typed : "";
  });

  aiapikeytoggle.addEventListener("click", () => {
    aiapikeyinput.type = aiapikeyinput.type === "password" ? "text" : "password";
  });

  aiknowledgeaddbtn.addEventListener("click", async () => {
    if (knowledgeFolders.length >= 3) {
      notify("ai-knowledge", "warning", t("e19_title"), t("e19_knowledge_max"));
      return;
    }
    if (!entitlement.is_pro) {
      notifypro("ai-knowledge", {
        canTrial: entitlement.trial_started_at === 0,
        onStartTrial: () => void runstarttrial(),
        onOpenPro: options.onopenpro,
      });
      return;
    }
    try {
      const picked = await open({ directory: true, multiple: false });
      if (!picked || typeof picked !== "string") return;
      if (!knowledgeFolders.includes(picked)) {
        knowledgeFolders.push(picked);
        clearbanner("ai-knowledge");
        renderknowledgefolders();
      }
    } catch (error) {
      console.error("지식 폴더 선택 실패:", error);
    }
  });

  aisessionsclearbtn.addEventListener("click", () => {
    aisessionsclearconfirm.hidden = false;
  });

  aisessionsclearcancelbtn.addEventListener("click", () => {
    aisessionsclearconfirm.hidden = true;
  });

  aisessionsclearconfirmbtn.addEventListener("click", async () => {
    aisessionsclearconfirmbtn.disabled = true;
    try {
      const store = await clearchatsessions();
      savedSessionCount = store.sessions.length;
      rendersessionssummary();
      aisessionsclearconfirm.hidden = true;
      toast("success", t("sessions_cleared_toast"));
    } catch (error) {
      console.error("세션 전체 삭제 실패:", error);
    } finally {
      aisessionsclearconfirmbtn.disabled = false;
    }
  });

  [aibubbleshortcutinput, aighostshortcutinput, aiquickclipshortcutinput].forEach((inputEl) => {
    inputEl.addEventListener("input", () => {
      inputEl.removeAttribute("aria-invalid");
      clearbanner("ai-shortcuts");
      checkriskyshortcuts();
    });
  });

  btnshortcutapplysafe.addEventListener("click", () => {
    aiquickclipshortcutinput.value = "Ctrl+Alt+Q";
    aiquickclipshortcutinput.removeAttribute("aria-invalid");
    checkriskyshortcuts();
  });

  aiquickclipactionselect.addEventListener("change", () => {
    const val = aiquickclipactionselect.value as QuickClipboardAction;
    if (val !== "attach" && !entitlement.is_pro) {
      aiquickclipactionselect.value = savedQuickClipAction;
      notifypro("ai-shortcuts", {
        canTrial: entitlement.trial_started_at === 0,
        onStartTrial: () => void runstarttrial(),
        onOpenPro: options.onopenpro,
      });
    }
  });

  aiwebhookurlinput.addEventListener("input", () => {
    aiwebhookurlinput.removeAttribute("aria-invalid");
    clearbanner("ai-webhook");
  });

  aiwebhooktestbtn.addEventListener("click", async () => {
    const url = aiwebhookurlinput.value.trim();
    aiwebhooktestbtn.disabled = true;
    clearbanner("ai-webhook");
    aiwebhookurlinput.removeAttribute("aria-invalid");
    try {
      await testwebhook(url);
      toast("success", t("s9_webhook_sent"));
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      // 비Pro 웹훅 전송은 E10 (V33) — URL 오류(E22)와 구분해 Pro 안내를 표시
      if (msg.startsWith("E10:") || msg.startsWith("PRO_REQUIRED:")) {
        notifypro("ai-webhook", {
          canTrial: entitlement.trial_started_at === 0,
          onStartTrial: () => void runstarttrial(),
          onOpenPro: options.onopenpro,
        });
        return;
      }
      const detail = msg.startsWith("E22:") ? msg.slice(4).trim() : msg;
      aiwebhookurlinput.setAttribute("aria-invalid", "true");
      notify("ai-webhook", "warning", t("e22_title"), t("e22_desc", { detail }));
    } finally {
      aiwebhooktestbtn.disabled = false;
    }
  });

  ainotebrowsebtn.addEventListener("click", async () => {
    try {
      const picked = await save({
        defaultPath: ainotefilepathinput.value.trim() || "Wobble_Notes.md",
        filters: [{ name: t("ai_note_filter_md"), extensions: ["md", "txt"] }],
      });
      if (picked) {
        ainotefilepathinput.value = picked;
      }
    } catch (error) {
      console.error("노트 파일 경로 선택 실패:", error);
    }
  });

  aitestbtn.addEventListener("click", async () => {
    const current = readaisettings();
    aitestbtn.disabled = true;
    aistatusel.textContent = t("ai_test_testing");
    delete aistatusel.dataset.tone;
    aidiagcard.hidden = true;
    clearbanner("ai-provider");
    aibaseurlinput.removeAttribute("aria-invalid");
    let loadedcount = 0;
    try {
      const models = await listaimodels(current);
      loadedcount = models.length;
      fillmodelselect(models);
    } catch {
      // 모델 목록 조회 실패는 아래 연결 진단에서 상세 원인 표시
    }

    try {
      const diag = await testaiconnection(readaisettings());
      renderdiagcard(diag);
      if (diag.ok) {
        aistatusel.dataset.tone = "success";
        aistatusel.textContent =
          loadedcount > 0
            ? t("ai_models_loaded_ok", { count: loadedcount, result: diag.detail || diag.model })
            : t("ai_test_ok", { result: diag.detail || diag.model });
      } else {
        aistatusel.dataset.tone = "danger";
        aistatusel.textContent = diag.detail || t("e16_title");
      }
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      aistatusel.dataset.tone = "danger";
      if (msg.startsWith("E14:")) {
        aistatusel.textContent = t("e14_title");
      } else if (msg.startsWith("E21:")) {
        aibaseurlinput.setAttribute("aria-invalid", "true");
        notify("ai-provider", "warning", t("e21_title"), t("e21_desc"));
        aistatusel.textContent = t("e21_title");
      } else {
        const detail = msg.startsWith("E16:") ? msg.slice(4).trim() : msg;
        aistatusel.textContent = t("e16_desc", { detail });
      }
    } finally {
      aitestbtn.disabled = false;
    }
  });

  async function commitaisettings() {
    if (!validatecustomskills()) return;
    if (!validateWorkflows()) return;
    aisavebtn.disabled = true;
    aiskillssavebtn.disabled = true;
    aimcpsavebtn.disabled = true;
    aivoicesavebtn.disabled = true;
    aiwfsavebtn.disabled = true;
    clearbanner("ai-provider");
    clearbanner("ai-knowledge");
    clearbanner("ai-shortcuts");
    clearbanner("ai-webhook");
    clearbanner("ai-skills");
    clearbanner("ai-mcp");
    clearbanner("ai-voice");
    clearbanner("ai-workflows");
    aibaseurlinput.removeAttribute("aria-invalid");
    aiwebhookurlinput.removeAttribute("aria-invalid");
    voicestturlinput.removeAttribute("aria-invalid");
    voiceshortcutinput.removeAttribute("aria-invalid");
    try {
      const saved = await saveaisettings(readaisettings());
      fillaisettings(saved);
      toast("success", t("ai_saved"));
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      if (msg.startsWith("E10:") || msg.startsWith("PRO_REQUIRED:")) {
        notifypro("ai-skills", {
          canTrial: entitlement.trial_started_at === 0,
          onStartTrial: () => void runstarttrial(),
          onOpenPro: options.onopenpro,
        });
      } else if (msg.startsWith("E21:")) {
        aibaseurlinput.setAttribute("aria-invalid", "true");
        voicestturlinput.setAttribute("aria-invalid", "true");
        notify("ai-provider", "warning", t("e21_title"), t("e21_desc"));
        notify("ai-voice", "warning", t("e21_title"), t("e21_desc"));
      } else if (msg.startsWith("E22:")) {
        aiwebhookurlinput.setAttribute("aria-invalid", "true");
        notify("ai-webhook", "warning", t("e22_title"), t("e22_desc", { detail: msg.slice(4).trim() }));
      } else if (msg.startsWith("E23:")) {
        notify("ai-knowledge", "warning", t("e23_title"), t("e23_desc"));
      } else if (msg.startsWith("E26:")) {
        notify("ai-mcp", "warning", t("ai_err_e26"), msg.slice(4).trim() || t("ai_err_e26"));
      } else if (msg.startsWith("E29:")) {
        notify("ai-workflows", "warning", t("ai_err_e29"), msg.slice(4).trim() || t("ai_err_e29"));
      } else if (msg.startsWith("E19:SHORTCUT_CONFLICT")) {
        aibubbleshortcutinput.value = savedBubbleShortcut;
        aighostshortcutinput.value = savedGhostShortcut;
        aiquickclipshortcutinput.value = savedQuickClipShortcut;
        voiceshortcutinput.value = savedVoiceShortcut;
        aiquickclipshortcutinput.setAttribute("aria-invalid", "true");
        voiceshortcutinput.setAttribute("aria-invalid", "true");
        notify("ai-shortcuts", "warning", t("e19_title"), t("e19_shortcut_conflict"));
        notify("ai-voice", "warning", t("e19_title"), t("e19_shortcut_conflict"));
      } else if (msg.startsWith("E19:SHORTCUT_RESERVED")) {
        aibubbleshortcutinput.value = savedBubbleShortcut;
        aighostshortcutinput.value = savedGhostShortcut;
        aiquickclipshortcutinput.value = savedQuickClipShortcut;
        voiceshortcutinput.value = savedVoiceShortcut;
        aiquickclipshortcutinput.setAttribute("aria-invalid", "true");
        voiceshortcutinput.setAttribute("aria-invalid", "true");
        notify("ai-shortcuts", "warning", t("e19_title"), t("e19_shortcut_reserved"));
        notify("ai-voice", "warning", t("e19_title"), t("e19_shortcut_reserved"));
      } else if (msg.startsWith("E19:KNOWLEDGE_MAX_3")) {
        notify("ai-knowledge", "warning", t("e19_title"), t("e19_knowledge_max"));
      } else if (msg.startsWith("E19:")) {
        notify("ai-skills", "warning", t("e19_title"), t("e19_skill_empty"));
      } else {
        console.error("AI 설정 저장 실패:", error);
        aistatusel.dataset.tone = "danger";
        aistatusel.textContent = t("save_error");
      }
    } finally {
      aisavebtn.disabled = false;
      aiskillssavebtn.disabled = false;
      aimcpsavebtn.disabled = false;
      aivoicesavebtn.disabled = false;
      aiwfsavebtn.disabled = false;
    }
  }

  aisavebtn.addEventListener("click", () => void commitaisettings());
  aiskillssavebtn.addEventListener("click", () => void commitaisettings());

  airoleinputs.forEach((input) => {
    input.addEventListener("change", () => {
      if (!input.checked) return;
      const next = input.value as AiRole;
      if (next !== "general" && !entitlement.is_pro) {
        notifypro("ai-skills", {
          canTrial: entitlement.trial_started_at === 0,
          onStartTrial: () => void runstarttrial(),
          onOpenPro: options.onopenpro,
        });
        airoleinputs.forEach((el) => {
          el.checked = el.value === airole;
        });
        return;
      }
      clearbanner("ai-skills");
      airole = next;
    });
  });

  aiskilladdbtn.addEventListener("click", () => {
    if (customskills.length >= (entitlement.is_pro ? 12 : 4)) {
      notify("ai-skills", "warning", t("e19_title"), t("e19_skill_max"));
      return;
    }
    if (!entitlement.is_pro) {
      notifypro("ai-skills", {
        canTrial: entitlement.trial_started_at === 0,
        onStartTrial: () => void runstarttrial(),
        onOpenPro: options.onopenpro,
      });
      return;
    }
    clearbanner("ai-skills");
    customskills.push({
      id: `skill_${customskills.length + 1}`,
      label: "",
      prompt: "",
    });
    renderskillslots();
  });

  wellnessinputs.forEach((input) => {
    input.addEventListener("change", async () => {
      if (!input.checked) return;
      const nextmin = Number(input.value);
      if (nextmin !== 0 && !entitlement.is_pro) {
        notifypro("wellness", {
          canTrial: entitlement.trial_started_at === 0,
          onStartTrial: () => void runstarttrial(),
          onOpenPro: options.onopenpro,
        });
        syncwellnessradios(savedwellnessmin);
        return;
      }
      clearbanner("wellness");
      try {
        const currentpet = await getpetsettings();
        const saved = await savepetsettings({ ...currentpet, wellness_interval_min: nextmin });
        syncwellnessradios(saved.wellness_interval_min);
      } catch (error) {
        const msg = error instanceof Error ? error.message : String(error);
        if (msg.startsWith("E10:") || msg.startsWith("PRO_REQUIRED:")) {
          notifypro("wellness", {
            canTrial: entitlement.trial_started_at === 0,
            onStartTrial: () => void runstarttrial(),
            onOpenPro: options.onopenpro,
          });
        }
        syncwellnessradios(savedwellnessmin);
      }
    });
  });

  noticesbtn.addEventListener("click", async () => {
    try {
      noticespre.textContent = await getthirdpartynotices();
    } catch {
      noticespre.textContent = "THIRD_PARTY_NOTICES.txt";
    }
    noticesdialog.showModal();
  });
  noticesclosebtn.addEventListener("click", () => noticesdialog.close());

  // ==================== v0.6.0 V13~V14 (지식 색인 · MCP · 음성 · AX 워크플로우) ====================

  function renderKnowledgeIndexSummary() {
    if (knowledgeFolders.length === 0) {
      indexpilltotal.textContent = t("ai_knowledge_index_empty");
      indexpilloffice.hidden = true;
      indexpillskipped.hidden = true;
      indexupdatedel.textContent = "";
      indexreindexbtn.disabled = true;
      return;
    }
    indexreindexbtn.disabled = false;
    indexpilltotal.textContent = t("ai_knowledge_index_total", { count: knowledgeSummary.total_files });
    indexpilloffice.hidden = false;
    indexpilloffice.textContent = t("ai_knowledge_index_office", { count: knowledgeSummary.office_files });
    if (knowledgeSummary.skipped_no_text_files > 0) {
      indexpillskipped.hidden = false;
      indexpillskipped.textContent = t("ai_knowledge_index_skipped", {
        count: knowledgeSummary.skipped_no_text_files,
      });
      indexpillskipped.title = t("ai_knowledge_index_skipped_title");
    } else {
      indexpillskipped.hidden = true;
    }
    if (knowledgeSummary.updated_at > 0) {
      const dt = new Date(knowledgeSummary.updated_at * 1000).toLocaleTimeString();
      indexupdatedel.textContent = t("ai_knowledge_index_updated", { time: dt });
    } else {
      indexupdatedel.textContent = "";
    }
  }

  async function refreshKnowledgeIndexSummary() {
    try {
      knowledgeSummary = await getknowledgeindexsummary();
    } catch {
      // 초기 요약 없음
    }
    renderKnowledgeIndexSummary();
  }

  indexreindexbtn.addEventListener("click", async () => {
    indexreindexbtn.disabled = true;
    indexreindexbtn.setAttribute("aria-busy", "true");
    indexreindexbtn.textContent = t("ai_knowledge_reindexing");
    clearbanner("ai-knowledge");
    try {
      knowledgeSummary = await reindexknowledgefolders();
      renderKnowledgeIndexSummary();
      toast("success", t("toast_s12_reindex", { count: knowledgeSummary.total_files }));
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      if (msg.startsWith("E10:") || msg.startsWith("PRO_REQUIRED:")) {
        notifypro("ai-knowledge", {
          canTrial: entitlement.trial_started_at === 0,
          onStartTrial: () => void runstarttrial(),
          onOpenPro: options.onopenpro,
        });
      } else {
        notify("ai-knowledge", "warning", t("e23_title"), msg);
      }
    } finally {
      indexreindexbtn.removeAttribute("aria-busy");
      indexreindexbtn.textContent = t("ai_knowledge_reindex_btn");
      indexreindexbtn.disabled = knowledgeFolders.length === 0;
    }
  });

  function buildMcpServerInput(srv: McpServerDraft): McpServerConfigInput {
    const args = srv.argsText
      .split(/\r?\n|\s+/)
      .map((a) => a.trim())
      .filter(Boolean)
      .slice(0, 16);
    const env: McpEnvVarInput[] = srv.env
      .filter((e) => e.key.trim().length > 0)
      .slice(0, 16)
      .map((e) => ({
        key: e.key.trim(),
        is_secret: e.is_secret,
        value_update: e.value_update.trim() ? e.value_update.trim() : null,
        clear_value: e.clear_value,
      }));
    return {
      id: srv.id,
      name: srv.name.trim(),
      enabled: srv.enabled,
      transport: srv.transport,
      command: srv.command.trim(),
      args,
      cwd: srv.cwd.trim() ? srv.cwd.trim() : null,
      env,
      endpoint_url: srv.endpoint_url.trim(),
      auth_token_update: srv.auth_token_update.trim() ? srv.auth_token_update.trim() : null,
      clear_auth_token: srv.clear_auth_token,
    };
  }

  function renderMcpServers() {
    const maxSlots = entitlement.is_pro ? 5 : 1;
    aimcpcountel.textContent = t("ai_mcp_slot_count", { count: mcpServers.length, max: maxSlots });
    aimcpaddbtn.disabled = mcpServers.filter((s) => s.transport === "stdio").length >= (entitlement.is_pro ? 3 : 1);
    const httpAddBtn = document.getElementById("btn-mcp-add-http") as HTMLButtonElement | null;
    if (httpAddBtn) {
      httpAddBtn.disabled = mcpServers.filter((s) => s.transport === "http").length >= 2;
    }
    aimcplistel.replaceChildren();

    if (mcpServers.length === 0) {
      const empty = document.createElement("p");
      empty.className = "form-note";
      empty.textContent = t("ai_mcp_empty");
      aimcplistel.append(empty);
      return;
    }

    mcpServers.forEach((srv, idx) => {
      const card = document.createElement("div");
      card.className = "mcp-server-card";
      card.dataset.serverId = srv.id;
      card.dataset.transport = srv.transport;

      const head = document.createElement("div");
      head.className = "mcp-card-head";

      const enLabel = document.createElement("label");
      enLabel.className = "checkbox-field";
      const enCheck = document.createElement("input");
      enCheck.type = "checkbox";
      enCheck.checked = srv.enabled;
      enCheck.addEventListener("change", () => {
        srv.enabled = enCheck.checked;
      });
      const enSpan = document.createElement("span");
      enSpan.textContent = t("ai_mcp_enabled");
      enLabel.append(enCheck, enSpan);

      const nameInput = document.createElement("input");
      nameInput.type = "text";
      nameInput.maxLength = 32;
      nameInput.value = srv.name;
      nameInput.placeholder = t("ai_mcp_name_ph");
      nameInput.addEventListener("input", () => {
        nameInput.removeAttribute("aria-invalid");
        srv.name = nameInput.value;
      });

      const statusPill = document.createElement("span");
      statusPill.className = "mcp-status-pill";
      if (srv.diag) {
        statusPill.dataset.status = srv.diag.ok ? "ok" : "error";
        statusPill.textContent = srv.diag.ok
          ? t("ai_mcp_status_ok", { count: srv.diag.tools.length })
          : t("ai_mcp_status_err");
      } else {
        statusPill.textContent = t("ai_mcp_status_untested");
      }

      const restartBtn = document.createElement("button");
      restartBtn.type = "button";
      restartBtn.className = "mcp-restart-btn";
      restartBtn.dataset.mcpRestart = srv.id;
      restartBtn.textContent = t("ai_mcp_restart");

      const delBtn = document.createElement("button");
      delBtn.type = "button";
      delBtn.textContent = t("ai_mcp_delete");
      delBtn.addEventListener("click", () => {
        mcpServers.splice(idx, 1);
        renderMcpServers();
      });

      head.append(enLabel, nameInput, statusPill, restartBtn, delBtn);

      // Command + Browse
      const cmdRow = document.createElement("div");
      cmdRow.className = "license-row";
      const cmdInput = document.createElement("input");
      cmdInput.type = "text";
      cmdInput.className = "mono";
      cmdInput.maxLength = 260;
      cmdInput.value = srv.command;
      cmdInput.placeholder = t("ai_mcp_command_ph");
      cmdInput.addEventListener("input", () => {
        cmdInput.removeAttribute("aria-invalid");
        srv.command = cmdInput.value;
      });

      const pickCmd = async () => {
        const picked = await open({ multiple: false });
        if (typeof picked === "string" && picked.trim()) {
          srv.command = picked;
          cmdInput.value = picked;
          cmdInput.removeAttribute("aria-invalid");
        }
      };

      const cmdBrowseBtn = document.createElement("button");
      cmdBrowseBtn.type = "button";
      cmdBrowseBtn.dataset.mcpBrowseCmd = srv.id;
      cmdBrowseBtn.textContent = t("ai_mcp_browse");
      cmdBrowseBtn.addEventListener("click", () => void pickCmd());
      cmdRow.append(cmdInput, cmdBrowseBtn);

      // Args
      const argsInput = document.createElement("textarea");
      argsInput.className = "mono";
      argsInput.rows = 2;
      argsInput.value = srv.argsText;
      argsInput.placeholder = t("ai_mcp_args_ph");
      argsInput.addEventListener("input", () => {
        srv.argsText = argsInput.value;
      });

      // Cwd
      const cwdRow = document.createElement("div");
      cwdRow.className = "license-row";
      const cwdInput = document.createElement("input");
      cwdInput.type = "text";
      cwdInput.className = "mono";
      cwdInput.value = srv.cwd;
      cwdInput.placeholder = t("ai_mcp_cwd_ph");
      cwdInput.addEventListener("input", () => {
        srv.cwd = cwdInput.value;
      });
      const cwdBrowseBtn = document.createElement("button");
      cwdBrowseBtn.type = "button";
      cwdBrowseBtn.textContent = "📂";
      cwdBrowseBtn.addEventListener("click", async () => {
        const picked = await open({ directory: true, multiple: false });
        if (typeof picked === "string" && picked.trim()) {
          srv.cwd = picked;
          cwdInput.value = picked;
        }
      });
      cwdRow.append(cwdInput, cwdBrowseBtn);

      // Env table
      const envTable = document.createElement("div");
      envTable.className = "mcp-env-table";
      srv.env.forEach((envItem, eIdx) => {
        const row = document.createElement("div");
        row.className = "mcp-env-row";
        const kInput = document.createElement("input");
        kInput.type = "text";
        kInput.className = "mono";
        kInput.value = envItem.key;
        kInput.placeholder = t("ai_mcp_env_key_ph");
        kInput.addEventListener("input", () => {
          envItem.key = kInput.value;
        });

        const vInput = document.createElement("input");
        vInput.type = envItem.is_secret ? "password" : "text";
        vInput.className = "mono";
        vInput.value = envItem.value_update;
        vInput.placeholder =
          envItem.is_secret && envItem.has_value && !envItem.clear_value
            ? t("ai_mcp_env_val_saved_ph")
            : t("ai_mcp_env_val_ph");
        vInput.addEventListener("input", () => {
          envItem.value_update = vInput.value;
          envItem.clear_value = false;
        });

        const secLabel = document.createElement("label");
        secLabel.className = "checkbox-field";
        const secCheck = document.createElement("input");
        secCheck.type = "checkbox";
        secCheck.checked = envItem.is_secret;
        secCheck.addEventListener("change", () => {
          envItem.is_secret = secCheck.checked;
          vInput.type = envItem.is_secret ? "password" : "text";
        });
        const secSpan = document.createElement("span");
        secSpan.textContent = t("ai_mcp_env_secret");
        secLabel.append(secCheck, secSpan);

        const rmEnvBtn = document.createElement("button");
        rmEnvBtn.type = "button";
        rmEnvBtn.textContent = t("ai_mcp_env_delete");
        rmEnvBtn.addEventListener("click", () => {
          srv.env.splice(eIdx, 1);
          renderMcpServers();
        });

        row.append(kInput, vInput, secLabel, rmEnvBtn);
        envTable.append(row);
      });

      const envAddBtn = document.createElement("button");
      envAddBtn.type = "button";
      envAddBtn.textContent = t("ai_mcp_env_add");
      envAddBtn.disabled = srv.env.length >= 16;
      envAddBtn.addEventListener("click", () => {
        srv.env.push({
          key: "",
          is_secret: false,
          value_display: "",
          has_value: false,
          value_update: "",
          clear_value: false,
        });
        renderMcpServers();
      });

      const actionsRow = document.createElement("div");
      actionsRow.className = "upload-actions";
      const testBtn = document.createElement("button");
      testBtn.type = "button";
      testBtn.dataset.mcpTest = srv.id;
      testBtn.textContent = t("ai_mcp_test");

      const runTest = async () => {
        clearbanner("ai-mcp");
        if (srv.transport === "http") {
          const u = srv.endpoint_url.trim();
          const validUrl =
            u.startsWith("https://") ||
            u.startsWith("http://localhost") ||
            u.startsWith("http://127.0.0.1");
          if (!srv.name.trim() || !validUrl) {
            if (!srv.name.trim()) nameInput.setAttribute("aria-invalid", "true");
            notify("ai-mcp", "warning", t("err_e32_remote_mcp"), t("ai_mcp2_http_url_ph"));
            return;
          }
        } else if (!srv.name.trim() || !srv.command.trim()) {
          if (!srv.name.trim()) nameInput.setAttribute("aria-invalid", "true");
          if (!srv.command.trim()) cmdInput.setAttribute("aria-invalid", "true");
          notify("ai-mcp", "warning", t("ai_err_e26"), t("ai_err_e26"));
          return;
        }
        testBtn.disabled = true;
        testBtn.textContent = t("ai_mcp_testing");
        try {
          srv.diag = await testmcpserver(buildMcpServerInput(srv));
          renderMcpServers();
        } catch (err) {
          notify("ai-mcp", "warning", t("ai_err_e26"), err instanceof Error ? err.message : String(err));
          testBtn.disabled = false;
          testBtn.textContent = t("ai_mcp_test");
        }
      };
      testBtn.addEventListener("click", () => void runTest());

      const runRestart = async () => {
        clearbanner("ai-mcp");
        restartBtn.disabled = true;
        try {
          srv.diag = await restartmcpserver(srv.id);
          renderMcpServers();
          if (srv.diag.ok) {
            toast("success", t("toast_s13_mcp", { tool: srv.name || srv.id }));
          }
        } catch (err) {
          notify("ai-mcp", "warning", t("ai_err_e26"), err instanceof Error ? err.message : String(err));
        } finally {
          restartBtn.disabled = false;
        }
      };
      restartBtn.addEventListener("click", () => void runRestart());

      if (srv.transport === "http") {
        const httpBadge = document.createElement("span");
        httpBadge.className = "index-pill";
        httpBadge.textContent = t("ai_mcp2_http_badge");

        const urlInput = document.createElement("input");
        urlInput.type = "url";
        urlInput.className = "mcp-http-url mono";
        urlInput.value = srv.endpoint_url;
        urlInput.placeholder = t("ai_mcp2_http_url_ph");
        urlInput.addEventListener("input", () => {
          srv.endpoint_url = urlInput.value;
          const v = urlInput.value.trim();
          const ok =
            !v ||
            v.startsWith("https://") ||
            v.startsWith("http://localhost") ||
            v.startsWith("http://127.0.0.1");
          urlInput.setAttribute("aria-invalid", ok ? "false" : "true");
        });

        const tokenRow = document.createElement("div");
        tokenRow.className = "license-row";
        const tokenInput = document.createElement("input");
        tokenInput.type = "password";
        tokenInput.className = "mcp-http-token-dpapi mono";
        tokenInput.value = srv.auth_token_update;
        tokenInput.placeholder = srv.has_auth_token
          ? `🔒 ${srv.auth_token_masked || "DPAPI"}`
          : "Bearer Token (DPAPI)";
        tokenInput.addEventListener("input", () => {
          srv.auth_token_update = tokenInput.value;
          if (tokenInput.value.trim()) srv.clear_auth_token = false;
        });

        const clearTokBtn = document.createElement("button");
        clearTokBtn.type = "button";
        clearTokBtn.textContent = t("btn_delete");
        clearTokBtn.addEventListener("click", () => {
          srv.auth_token_update = "";
          srv.clear_auth_token = true;
          srv.has_auth_token = false;
          renderMcpServers();
        });
        tokenRow.append(tokenInput, clearTokBtn);
        actionsRow.append(testBtn);
        card.append(head, httpBadge, urlInput, tokenRow, actionsRow);
      } else {
        const jobBadge = document.createElement("p");
        jobBadge.className = "form-note";
        jobBadge.textContent = t("ai_mcp2_job_badge");
        actionsRow.append(testBtn, envAddBtn);
        card.append(head, cmdRow, argsInput, cwdRow, envTable, actionsRow, jobBadge);
      }

      // 4종 구조화 진단 카드
      if (srv.diag) {
        const diagCard = document.createElement("div");
        diagCard.className = "mcp-diag-card";
        diagCard.dataset.kind = srv.diag.diagnosis_kind;

        const diagHead = document.createElement("div");
        diagHead.className = "mcp-diag-head";

        const codeEl = document.createElement("code");
        codeEl.className = "mono";
        codeEl.textContent = srv.diag.diagnosis_kind;
        diagHead.append(codeEl);

        if (!srv.diag.ok) {
          if (srv.diag.diagnosis_kind === "command_not_found" || srv.diag.diagnosis_kind === "spawn_failed") {
            const inlineBrowse = document.createElement("button");
            inlineBrowse.type = "button";
            inlineBrowse.textContent = t("ai_mcp_browse");
            inlineBrowse.addEventListener("click", () => void pickCmd());
            diagHead.append(inlineBrowse);
          }
          const inlineRestart = document.createElement("button");
          inlineRestart.type = "button";
          inlineRestart.textContent = t("ai_mcp_restart");
          inlineRestart.addEventListener("click", () => void runRestart());
          diagHead.append(inlineRestart);
        }

        const msgEl = document.createElement("span");
        const hintKey = srv.diag.hint_key as I18nKey;
        msgEl.textContent = srv.diag.ok
          ? t("ai_mcp_diag_ok", { ms: srv.diag.latency_ms })
          : hintKey && t(hintKey) !== hintKey
            ? t(hintKey)
            : srv.diag.detail || t("ai_err_e26");

        diagCard.append(diagHead, msgEl);

        if (srv.diag.tools.length > 0) {
          const toolsWrap = document.createElement("div");
          toolsWrap.className = "mcp-diag-tools";
          for (const tool of srv.diag.tools) {
            const pill = document.createElement("span");
            pill.className = "mcp-tool-pill mono";
            pill.textContent = tool.name;
            pill.title = tool.description;
            toolsWrap.append(pill);
          }
          diagCard.append(toolsWrap);
        }

        card.append(diagCard);
      }

      aimcplistel.append(card);
    });
  }

  aimcpaddbtn.addEventListener("click", () => {
    clearbanner("ai-mcp");
    const stdioCount = mcpServers.filter((s) => s.transport === "stdio").length;
    if (!entitlement.is_pro && stdioCount >= 1) {
      notifypro("ai-mcp", {
        canTrial: entitlement.trial_started_at === 0,
        onStartTrial: () => void runstarttrial(),
        onOpenPro: options.onopenpro,
      });
      return;
    }
    if (stdioCount >= 3) return;
    mcpServers.push({
      id: `mcp_${Date.now()}_${mcpServers.length + 1}`,
      name: "",
      enabled: true,
      transport: "stdio",
      command: "",
      argsText: "",
      cwd: "",
      env: [],
      endpoint_url: "",
      has_auth_token: false,
      auth_token_masked: "",
      auth_token_update: "",
      clear_auth_token: false,
      diag: null,
    });
    renderMcpServers();
  });

  document.getElementById("btn-mcp-add-http")?.addEventListener("click", () => {
    clearbanner("ai-mcp");
    if (!entitlement.is_pro) {
      notifypro("ai-mcp", {
        canTrial: entitlement.trial_started_at === 0,
        onStartTrial: () => void runstarttrial(),
        onOpenPro: options.onopenpro,
      });
      return;
    }
    const httpCount = mcpServers.filter((s) => s.transport === "http").length;
    if (httpCount >= 2) return;
    mcpServers.push({
      id: `mcp_http_${Date.now()}_${mcpServers.length + 1}`,
      name: "",
      enabled: true,
      transport: "http",
      command: "",
      argsText: "",
      cwd: "",
      env: [],
      endpoint_url: "https://",
      has_auth_token: false,
      auth_token_masked: "",
      auth_token_update: "",
      clear_auth_token: false,
      diag: null,
    });
    renderMcpServers();
  });

  aimcpsavebtn.addEventListener("click", () => void commitaisettings());

  // V14: 비침습 음성(STT/TTS) 설정
  function populateTtsVoices() {
    const prev = voiceView.tts_voice || voicettsvoiceselect.value;
    voicettsvoiceselect.replaceChildren();
    const defOpt = document.createElement("option");
    defOpt.value = "";
    defOpt.textContent = t("ai_voice_tts_voice_default");
    voicettsvoiceselect.append(defOpt);
    if (typeof window !== "undefined" && "speechSynthesis" in window) {
      for (const v of window.speechSynthesis.getVoices()) {
        const opt = document.createElement("option");
        opt.value = v.name;
        opt.textContent = `${v.name} (${v.lang})`;
        voicettsvoiceselect.append(opt);
      }
    }
    voicettsvoiceselect.value = prev || "";
  }

  if (typeof window !== "undefined" && "speechSynthesis" in window) {
    window.speechSynthesis.onvoiceschanged = populateTtsVoices;
  }

  function syncVoiceUi() {
    const prov =
      (Array.from(voicesttproviderinputs).find((el) => el.checked)?.value as SttProvider) ||
      "active_openai";
    voicestturlrow.hidden = prov === "active_openai";
    voicesttkeyrow.hidden = prov !== "custom_endpoint";
    // R5: 빈 URL은 백엔드(voice::effective_stt_base_url)·말풍선(isSttConfigured)과 같은 기본값으로 간주 — 화면에도 채워 보여 준다
    if (prov === "local_whisper" && !voicestturlinput.value.trim()) {
      voicestturlinput.value = DEFAULT_LOCAL_WHISPER_URL;
    }
    voicesttdpapibadge.textContent = voiceView.has_stt_api_key
      ? t("dpapi_saved_badge")
      : t("dpapi_empty_badge");
    voicesttdpapibadge.dataset.saved = String(voiceView.has_stt_api_key);
    voicettsrateout.textContent = `${Number(voicettsrateinput.value || 1).toFixed(1)}x`;
  }

  function fillVoiceSettings(v: VoiceSettingsView) {
    voiceView = { ...v };
    sttApiKeyUpdate = "";
    clearSttApiKey = false;
    savedVoiceShortcut = v.voice_shortcut ?? "";

    voicesttenabled.checked = Boolean(v.stt_enabled);
    voicesttproviderinputs.forEach((el) => {
      el.checked = el.value === (v.stt_provider || "active_openai");
    });
    voicestturlinput.value = v.stt_base_url ?? "";
    voicesttmodelinput.value = v.stt_model || "whisper-1";
    voicesttlanginputs.forEach((el) => {
      el.checked = el.value === (v.stt_lang || "auto");
    });
    voicesttapikeyinput.value = "";
    voicesttapikeyinput.placeholder = v.has_stt_api_key ? v.stt_api_key_masked : "sk-...";
    voicesttautosend.checked = Boolean(v.stt_auto_send);
    voiceshortcutinput.value = savedVoiceShortcut;

    voicettsenabled.checked = v.tts_enabled ?? true;
    populateTtsVoices();
    voicettsvoiceselect.value = v.tts_voice ?? "";
    const rate = Math.min(1.5, Math.max(0.7, v.tts_rate ?? 1.0));
    voicettsrateinput.value = String(rate);
    voicettsautoread.checked = Boolean(v.tts_auto_read);
    syncVoiceUi();
  }

  function readVoiceSettings(): VoiceSettingsUpdateInput {
    const prov =
      (Array.from(voicesttproviderinputs).find((el) => el.checked)?.value as SttProvider) ||
      "active_openai";
    const lang = Array.from(voicesttlanginputs).find((el) => el.checked)?.value || "auto";
    return {
      stt_enabled: voicesttenabled.checked,
      stt_provider: prov,
      stt_base_url: voicestturlinput.value.trim(),
      stt_model: voicesttmodelinput.value.trim() || "whisper-1",
      stt_lang: lang,
      stt_auto_send: voicesttautosend.checked,
      stt_api_key_update: sttApiKeyUpdate.trim() ? sttApiKeyUpdate.trim() : null,
      clear_stt_api_key: clearSttApiKey,
      voice_shortcut: voiceshortcutinput.value.trim(),
      tts_enabled: voicettsenabled.checked,
      tts_auto_read: voicettsautoread.checked,
      tts_voice: voicettsvoiceselect.value,
      tts_rate: Number(voicettsrateinput.value) || 1.0,
    };
  }

  voicesttproviderinputs.forEach((el) => el.addEventListener("change", syncVoiceUi));
  voicesttapikeyinput.addEventListener("input", () => {
    sttApiKeyUpdate = voicesttapikeyinput.value;
    clearSttApiKey = false;
  });
  voicesttkeytoggle.addEventListener("click", () => {
    const next = voicesttapikeyinput.type === "password" ? "text" : "password";
    voicesttapikeyinput.type = next;
    voicesttkeytoggle.setAttribute("aria-pressed", String(next === "text"));
  });
  voicesttkeyclear.addEventListener("click", () => {
    sttApiKeyUpdate = "";
    clearSttApiKey = true;
    voicesttapikeyinput.value = "";
    voiceView.has_stt_api_key = false;
    syncVoiceUi();
  });
  voicettsrateinput.addEventListener("input", () => {
    voicettsrateout.textContent = `${Number(voicettsrateinput.value || 1).toFixed(1)}x`;
  });
  voicettspreviewbtn.addEventListener("click", () => {
    if (typeof window === "undefined" || !("speechSynthesis" in window)) return;
    window.speechSynthesis.cancel();
    const utter = new SpeechSynthesisUtterance(t("ai_voice_tts_preview_sample"));
    utter.rate = Math.min(1.5, Math.max(0.7, Number(voicettsrateinput.value) || 1.0));
    const sel = voicettsvoiceselect.value;
    if (sel) {
      const match = window.speechSynthesis.getVoices().find((v) => v.name === sel);
      if (match) utter.voice = match;
    }
    window.speechSynthesis.speak(utter);
  });
  voicettsautoread.addEventListener("change", () => {
    if (voicettsautoread.checked && !entitlement.is_pro) {
      voicettsautoread.checked = false;
      notifypro("ai-voice", {
        canTrial: entitlement.trial_started_at === 0,
        onStartTrial: () => void runstarttrial(),
        onOpenPro: options.onopenpro,
      });
    }
  });
  aivoicesavebtn.addEventListener("click", () => void commitaisettings());

  // V14 / V20: 커스텀 AX 워크플로우 (Pro 최대 12슬롯 · 2~5단계)
  const STEP_KINDS: { id: AxWorkflowStepKind; key: I18nKey }[] = [
    { id: "ai_prompt", key: "wf_step_ai_prompt" },
    { id: "extract_todos", key: "wf_step_extract_todos" },
    { id: "save_note", key: "wf_step_save_note" },
    { id: "send_webhook", key: "wf_step_send_webhook" },
    { id: "copy_clipboard", key: "wf_step_copy_clipboard" },
    { id: "knowledge_search", key: "wf_step_knowledge_search" },
    { id: "mcp_tool", key: "wf_step_mcp_tool" },
    { id: "ocr_file", key: "wf_step_ocr_file" },
  ];

  function renderWorkflows() {
    aiwfbuiltinel.replaceChildren();
    const builtins = [
      { name: t("wf_builtin_1_name"), pro: false },
      { name: t("wf_builtin_2_name"), pro: true },
      { name: t("wf_builtin_3_name"), pro: true },
    ];
    for (const b of builtins) {
      const row = document.createElement("div");
      row.className = "wf-builtin-row";
      const lbl = document.createElement("span");
      lbl.textContent = b.name;
      row.append(lbl);
      if (b.pro) {
        const badge = document.createElement("span");
        badge.className = "pro-badge";
        badge.textContent = t("pro_badge");
        row.append(badge);
      }
      aiwfbuiltinel.append(row);
    }

    const maxWf = entitlement.is_pro ? 12 : 4;
    const maxSteps = entitlement.is_pro ? 5 : 3;
    aiwfcountel.textContent = `${axWorkflows.length}/${maxWf}`;
    aiwfaddbtn.disabled = axWorkflows.length >= maxWf;
    aiwflistel.replaceChildren();

    if (axWorkflows.length === 0) {
      const empty = document.createElement("p");
      empty.className = "form-note";
      empty.textContent = t("ai_wf_empty");
      aiwflistel.append(empty);
      return;
    }

    axWorkflows.forEach((wf, wIdx) => {
      const card = document.createElement("div");
      card.className = "wf-card";
      card.dataset.wfId = wf.id;

      const head = document.createElement("div");
      head.className = "wf-card-head";

      const nameInput = document.createElement("input");
      nameInput.type = "text";
      nameInput.maxLength = 24;
      nameInput.value = wf.name;
      nameInput.placeholder = t("ai_wf_name_ph");
      nameInput.addEventListener("input", () => {
        nameInput.removeAttribute("aria-invalid");
        wf.name = nameInput.value;
      });

      const descInput = document.createElement("input");
      descInput.type = "text";
      descInput.maxLength = 80;
      descInput.value = wf.description;
      descInput.placeholder = t("ai_wf_desc_ph");
      descInput.addEventListener("input", () => {
        wf.description = descInput.value;
      });

      const delWfBtn = document.createElement("button");
      delWfBtn.type = "button";
      delWfBtn.textContent = t("ai_wf_delete");
      delWfBtn.addEventListener("click", () => {
        axWorkflows.splice(wIdx, 1);
        renderWorkflows();
      });

      head.append(nameInput, descInput, delWfBtn);
      card.append(head);

      wf.steps.forEach((step, sIdx) => {
        const sRow = document.createElement("div");
        sRow.className = "wf-step-row";
        sRow.dataset.stepIndex = String(sIdx);

        const sHead = document.createElement("div");
        sHead.className = "wf-step-row-head";

        const num = document.createElement("span");
        num.className = "wf-step-num";
        num.textContent = String(sIdx + 1);

        const kindSel = document.createElement("select");
        kindSel.className = "wf-step-kind";
        for (const k of STEP_KINDS) {
          const opt = document.createElement("option");
          opt.value = k.id;
          opt.textContent = t(k.key);
          kindSel.append(opt);
        }
        kindSel.value = step.kind;
        kindSel.addEventListener("change", () => {
          step.kind = kindSel.value;
          renderWorkflows();
        });

        const sLabel = document.createElement("input");
        sLabel.type = "text";
        sLabel.maxLength = 24;
        sLabel.value = step.label;
        sLabel.placeholder = t("ai_wf_step_label_ph");
        sLabel.addEventListener("input", () => {
          sLabel.removeAttribute("aria-invalid");
          step.label = sLabel.value;
        });

        const delStepBtn = document.createElement("button");
        delStepBtn.type = "button";
        delStepBtn.textContent = t("ai_wf_step_delete");
        delStepBtn.disabled = wf.steps.length <= 2;
        delStepBtn.addEventListener("click", () => {
          if (wf.steps.length <= 2) return;
          wf.steps.splice(sIdx, 1);
          renderWorkflows();
        });

        sHead.append(num, kindSel, sLabel, delStepBtn);
        sRow.append(sHead);

        if (step.kind === "ai_prompt") {
          const tplInput = document.createElement("textarea");
          tplInput.className = "wf-step-template";
          tplInput.rows = 2;
          tplInput.maxLength = 1500;
          tplInput.value = step.prompt_template ?? "";
          tplInput.placeholder = t("ai_wf_step_prompt_ph");
          tplInput.addEventListener("input", () => {
            tplInput.removeAttribute("aria-invalid");
            step.prompt_template = tplInput.value;
          });
          sRow.append(tplInput);
        } else if (step.kind === "save_note") {
          const profSel = document.createElement("select");
          for (const [val, lblKey] of [
            ["", "note_profile_default"],
            ["work", "note_profile_work"],
            ["dev", "note_profile_dev"],
            ["meeting", "note_profile_meeting"],
          ] as [string, I18nKey][]) {
            const opt = document.createElement("option");
            opt.value = val;
            opt.textContent = t(lblKey);
            profSel.append(opt);
          }
          profSel.value = step.note_profile ?? "";
          profSel.addEventListener("change", () => {
            step.note_profile = profSel.value || null;
          });
          sRow.append(profSel);
        }

        card.append(sRow);
      });

      const addStepBtn = document.createElement("button");
      addStepBtn.type = "button";
      addStepBtn.textContent = t("ai_wf_step_add");
      addStepBtn.disabled = wf.steps.length >= maxSteps;
      addStepBtn.addEventListener("click", () => {
        if (wf.steps.length >= maxSteps) return;
        const nextStep: AxWorkflowStep = {
          kind: "copy_clipboard",
          label: t("wf_step_copy_clipboard"),
        };
        wf.steps.push(nextStep);
        renderWorkflows();
      });

      const triggerRow = document.createElement("div");
      triggerRow.className = "wf-step-row-head";
      const scInput = document.createElement("input");
      scInput.type = "text";
      scInput.id = "wf-trigger-shortcut";
      scInput.maxLength = 32;
      scInput.value = wf.shortcut ?? "";
      scInput.placeholder = t("ai_wf_shortcut_label");
      scInput.addEventListener("input", () => {
        wf.shortcut = scInput.value.trim() || null;
      });
      const schLabel = document.createElement("label");
      schLabel.className = "checkbox-field";
      const schCheck = document.createElement("input");
      schCheck.type = "checkbox";
      schCheck.id = "wf-trigger-schedule";
      schCheck.checked = Boolean(wf.schedule_enabled);
      schCheck.addEventListener("change", () => {
        wf.schedule_enabled = schCheck.checked;
      });
      const schSpan = document.createElement("span");
      schSpan.textContent = t("ai_wf_schedule_label");
      schLabel.append(schCheck, schSpan);
      triggerRow.append(scInput, schLabel);

      card.append(addStepBtn, triggerRow);

      aiwflistel.append(card);
    });
  }

  function validateWorkflows(): boolean {
    clearbanner("ai-workflows");
    const cards = aiwflistel.querySelectorAll<HTMLElement>(".wf-card");
    for (let i = 0; i < axWorkflows.length; i++) {
      const wf = axWorkflows[i];
      const card = cards[i];
      if (!wf.name.trim() || wf.steps.length < 2 || wf.steps.length > (entitlement.is_pro ? 5 : 3)) {
        const nameEl = card?.querySelector<HTMLInputElement>("input");
        nameEl?.setAttribute("aria-invalid", "true");
        nameEl?.focus();
        notify("ai-workflows", "warning", t("ai_err_e29"), t("ai_err_e29"));
        return false;
      }
      for (let s = 0; s < wf.steps.length; s++) {
        const st = wf.steps[s];
        if (!st.label.trim() || (st.kind === "ai_prompt" && !(st.prompt_template ?? "").trim())) {
          const row = card?.querySelectorAll<HTMLElement>(".wf-step-row")[s];
          const target =
            row?.querySelector<HTMLElement>(".wf-step-template") ??
            row?.querySelector<HTMLElement>("input");
          target?.setAttribute("aria-invalid", "true");
          target?.focus();
          notify("ai-workflows", "warning", t("ai_err_e29"), t("ai_err_e29"));
          return false;
        }
      }
    }
    return true;
  }

  aiwfaddbtn.addEventListener("click", () => {
    clearbanner("ai-workflows");
    if (!entitlement.is_pro) {
      notifypro("ai-workflows", {
        canTrial: entitlement.trial_started_at === 0,
        onStartTrial: () => void runstarttrial(),
        onOpenPro: options.onopenpro,
      });
      return;
    }
    if (axWorkflows.length >= 12) return;
    axWorkflows.push({
      id: `wf_${Date.now()}_${axWorkflows.length + 1}`,
      name: "",
      description: "",
      steps: [
        { kind: "ai_prompt", label: t("wf_step_ai_prompt"), prompt_template: "{{input}}" },
        { kind: "copy_clipboard", label: t("wf_step_copy_clipboard") },
      ],
    });
    renderWorkflows();
  });

  aiwfsavebtn.addEventListener("click", () => void commitaisettings());

  // ==================== v0.7.0 V19~V20 UI 컨트롤러 ====================

  function applyKnowledgeProgressUi(status: KnowledgeIndexProgressPayload) {
    const box = document.getElementById("ai-knowledge-progress-box");
    const label = document.getElementById("ai-knowledge-progress-label");
    const fill = document.getElementById("ai-knowledge-progress-fill");
    const pauseBtn = document.getElementById("ai-knowledge-pause-btn") as HTMLButtonElement | null;
    const failDetails = document.getElementById("ai-knowledge-failures") as HTMLDetailsElement | null;
    const failSummary = document.getElementById("ai-knowledge-failures-summary");
    const failList = document.getElementById("ai-knowledge-failures-list");

    if (pauseBtn) {
      const paused = status.state === "paused";
      pauseBtn.setAttribute("aria-pressed", String(paused));
      pauseBtn.textContent = paused ? t("ai_knowledge_resume") : t("ai_knowledge_pause");
      pauseBtn.disabled = knowledgeFolders.length === 0;
    }

    if (box && label && fill) {
      if (knowledgeFolders.length === 0) {
        box.hidden = true;
      } else {
        box.hidden = false;
        const pct = status.total_files > 0 ? Math.min(100, Math.round((status.processed_files / status.total_files) * 100)) : 100;
        fill.style.width = `${pct}%`;
        if (status.state === "indexing") {
          label.textContent = t("ai_knowledge_state_indexing", {
            done: status.processed_files,
            total: status.total_files,
            pct,
          });
        } else if (status.state === "paused") {
          label.textContent = t("ai_knowledge_state_paused");
        } else if (status.state === "error") {
          label.textContent = t("ai_knowledge_state_error");
        } else {
          label.textContent = t("ai_knowledge_state_idle");
        }
      }
    }

    if (failDetails && failSummary && failList) {
      if (status.failures.length === 0) {
        failDetails.hidden = true;
        failList.replaceChildren();
      } else {
        failDetails.hidden = false;
        failSummary.textContent = t("ai_knowledge_failures_summary", { count: status.failures.length });
        failList.replaceChildren();
        for (const f of status.failures) {
          const li = document.createElement("li");
          li.textContent = `${f.file_name} (${f.reason})`;
          failList.append(li);
        }
      }
    }
  }

  document.getElementById("ai-knowledge-pause-btn")?.addEventListener("click", async () => {
    const btn = document.getElementById("ai-knowledge-pause-btn");
    const isPaused = btn?.getAttribute("aria-pressed") === "true";
    try {
      const next = await pauseKnowledgeIndexing(!isPaused);
      applyKnowledgeProgressUi(next);
    } catch (err) {
      notify("ai-knowledge", "warning", t("e19_title"), String(err));
    }
  });

  document.getElementById("ai-knowledge-ollama-embed")?.addEventListener("change", (e) => {
    const cb = e.currentTarget as HTMLInputElement;
    if (cb.checked && !entitlement.is_pro) {
      cb.checked = false;
      notifypro("ai-knowledge", {
        canTrial: entitlement.trial_started_at === 0,
        onStartTrial: () => void runstarttrial(),
        onOpenPro: options.onopenpro,
      });
      return;
    }
    knowledgeOllamaEmbed = cb.checked;
  });

  function renderRoutingUi() {
    const radios = document.querySelectorAll<HTMLInputElement>('input[name="privacy_mode"]');
    radios.forEach((r) => {
      r.checked = r.value === routingState.privacy_mode;
      r.onchange = () => {
        if (r.checked) {
          routingState.privacy_mode = r.value as PrivacyMode;
          if (routingState.privacy_mode === "local_only") {
            routingState.allow_cloud_fallback = false;
          }
          renderRoutingUi();
        }
      };
    });

    const policyCard = document.getElementById("local-only-policy-card");
    if (policyCard) policyCard.hidden = routingState.privacy_mode !== "local_only";

    const cloudFallbackEl = document.getElementById("routing-allow-cloud-fallback") as HTMLInputElement | null;
    if (cloudFallbackEl) {
      cloudFallbackEl.checked = routingState.allow_cloud_fallback && routingState.privacy_mode !== "local_only";
      cloudFallbackEl.disabled = routingState.privacy_mode === "local_only";
      cloudFallbackEl.onchange = () => {
        routingState.allow_cloud_fallback = cloudFallbackEl.checked;
      };
    }

    const chainList = document.getElementById("routing-chain-list");
    if (chainList) {
      chainList.replaceChildren();
      const rankKeys: I18nKey[] = ["ai_routing_rank_1", "ai_routing_rank_2", "ai_routing_rank_3"];
      const chain: RoutingChainEntry[] = routingState.chain.slice(0, 3);
      while (chain.length < 3) {
        chain.push({ provider: "ollama", model: "", enabled: false });
      }
      routingState.chain = chain;

      chain.forEach((entry, idx) => {
        const row = document.createElement("div");
        row.className = "routing-chain-row";
        row.dataset.rank = String(idx + 1);

        const rankBadge = document.createElement("span");
        rankBadge.className = "routing-rank-badge";
        rankBadge.textContent = t(rankKeys[idx]);

        const enCheck = document.createElement("input");
        enCheck.type = "checkbox";
        enCheck.checked = entry.enabled;
        enCheck.disabled = idx === 2 && !entitlement.is_pro;
        enCheck.addEventListener("change", () => {
          entry.enabled = enCheck.checked;
        });

        const provSel = document.createElement("select");
        for (const p of AI_PROVIDERS) {
          const opt = document.createElement("option");
          opt.value = p;
          opt.textContent = p;
          provSel.append(opt);
        }
        provSel.value = entry.provider;
        provSel.addEventListener("change", () => {
          entry.provider = provSel.value as AiProvider;
        });

        const modelIn = document.createElement("input");
        modelIn.type = "text";
        modelIn.className = "mono";
        modelIn.value = entry.model;
        modelIn.placeholder = "default model";
        modelIn.addEventListener("input", () => {
          entry.model = modelIn.value;
        });

        const upBtn = document.createElement("button");
        upBtn.type = "button";
        upBtn.textContent = "↑";
        upBtn.disabled = idx === 0;
        upBtn.addEventListener("click", () => {
          [routingState.chain[idx - 1], routingState.chain[idx]] = [routingState.chain[idx], routingState.chain[idx - 1]];
          renderRoutingUi();
        });

        const downBtn = document.createElement("button");
        downBtn.type = "button";
        downBtn.textContent = "↓";
        downBtn.disabled = idx === 2;
        downBtn.addEventListener("click", () => {
          [routingState.chain[idx], routingState.chain[idx + 1]] = [routingState.chain[idx + 1], routingState.chain[idx]];
          renderRoutingUi();
        });

        row.append(rankBadge, enCheck, provSel, modelIn, upBtn, downBtn);
        chainList.append(row);
      });
    }

    const visSel = document.getElementById("routing-vision-provider") as HTMLSelectElement | null;
    if (visSel) {
      visSel.value = routingState.rules.vision_provider ?? "";
      visSel.disabled = !entitlement.is_pro;
      visSel.onchange = () => {
        routingState.rules.vision_provider = (visSel.value as AiProvider) || null;
      };
    }
    const longSel = document.getElementById("routing-long-provider") as HTMLSelectElement | null;
    if (longSel) {
      longSel.value = routingState.rules.long_context_provider ?? "";
      longSel.disabled = !entitlement.is_pro;
      longSel.onchange = () => {
        routingState.rules.long_context_provider = (longSel.value as AiProvider) || null;
      };
    }
    const secLocal = document.getElementById("routing-secret-local") as HTMLInputElement | null;
    if (secLocal) {
      secLocal.checked = routingState.rules.secret_force_local_ollama;
      secLocal.disabled = !entitlement.is_pro;
      secLocal.onchange = () => {
        routingState.rules.secret_force_local_ollama = secLocal.checked;
      };
    }
    const compactEl = document.getElementById("routing-compact-enabled") as HTMLInputElement | null;
    if (compactEl) {
      compactEl.checked = routingState.compact_history_enabled;
      compactEl.disabled = !entitlement.is_pro;
      compactEl.onchange = () => {
        routingState.compact_history_enabled = compactEl.checked;
      };
    }
  }

  document.getElementById("ai-routing-save-btn")?.addEventListener("click", () => void commitaisettings());

  const BUILTIN_LOCKED_BLOCKLIST = [
    "1password.exe",
    "bitwarden.exe",
    "keepass.exe",
    "mstsc.exe",
    "veraport.exe",
  ];

  function renderAppContextUi() {
    const enabledEl = document.getElementById("app-context-enabled") as HTMLInputElement | null;
    if (enabledEl) {
      enabledEl.checked = appContextState.enabled;
      enabledEl.onchange = () => {
        appContextState.enabled = enabledEl.checked;
      };
    }

    const blocklistEl = document.getElementById("app-context-blocklist");
    if (blocklistEl) {
      blocklistEl.replaceChildren();
      for (const exe of BUILTIN_LOCKED_BLOCKLIST) {
        const chip = document.createElement("span");
        chip.className = "block-chip mono";
        chip.dataset.locked = "true";
        chip.textContent = `🔒 ${exe}`;
        blocklistEl.append(chip);
      }
      appContextState.user_blocklist.forEach((exe, idx) => {
        const chip = document.createElement("span");
        chip.className = "block-chip mono";
        chip.textContent = exe;
        const rm = document.createElement("button");
        rm.type = "button";
        rm.textContent = "×";
        rm.addEventListener("click", () => {
          appContextState.user_blocklist.splice(idx, 1);
          renderAppContextUi();
        });
        chip.append(rm);
        blocklistEl.append(chip);
      });
    }

    const bgOcrEl = document.getElementById("ocr-bg-folder-enabled") as HTMLInputElement | null;
    if (bgOcrEl) {
      bgOcrEl.checked = ocrState.bg_folder_ocr_enabled;
      bgOcrEl.onchange = () => {
        if (bgOcrEl.checked && !entitlement.is_pro) {
          bgOcrEl.checked = false;
          notifypro("ai-app-context", {
            canTrial: entitlement.trial_started_at === 0,
            onStartTrial: () => void runstarttrial(),
            onOpenPro: options.onopenpro,
          });
          return;
        }
        ocrState.bg_folder_ocr_enabled = bgOcrEl.checked;
      };
    }
  }

  document.getElementById("app-block-add-btn")?.addEventListener("click", () => {
    const input = document.getElementById("app-block-add-input") as HTMLInputElement | null;
    const val = input?.value.trim().toLowerCase() ?? "";
    if (!val) return;
    if (!appContextState.user_blocklist.includes(val) && appContextState.user_blocklist.length < 30) {
      appContextState.user_blocklist.push(val);
      renderAppContextUi();
    }
    if (input) input.value = "";
  });

  document.getElementById("ai-app-context-save-btn")?.addEventListener("click", () => void commitaisettings());

  void checkLocalOcrLanguages()
    .then((status) => {
      const el = document.getElementById("ocr-lang-status");
      if (!el) return;
      el.textContent = status.available
        ? t("ai_ocr_lang_ok", { langs: status.installed_tags.join(", ") })
        : t("ai_ocr_lang_missing");
    })
    .catch(() => {});

  new PackAndClaudePanelController({
    isPro: () => entitlement.is_pro,
    getAiSettings: () => latestAiSettingsView,
    onRequirePro: () =>
      notifypro("ai-workflows", {
        canTrial: entitlement.trial_started_at === 0,
        onStartTrial: () => void runstarttrial(),
        onOpenPro: options.onopenpro,
      }),
    onToast: (msg) => toast("success", msg),
    onError: (msg) => notify("ai-workflows", "warning", t("err_e33_invalid_pack"), msg),
    onPackImported: async () => {
      const ai = await getaisettings();
      fillaisettings(ai);
    },
    onClaudeServersRegistered: async (servers) => {
      for (const s of servers) {
        mcpServers.push({
          id: s.id,
          name: s.name,
          enabled: s.enabled,
          transport: "stdio",
          command: s.command,
          argsText: s.args.join("\n"),
          cwd: s.cwd ?? "",
          env: s.env.map((e) => ({
            key: e.key,
            is_secret: e.is_secret,
            value_display: e.is_secret ? "••••" : (e.value_update ?? ""),
            has_value: true,
            value_update: e.value_update ?? "",
            clear_value: false,
          })),
          endpoint_url: "",
          has_auth_token: false,
          auth_token_masked: "",
          auth_token_update: "",
          clear_auth_token: false,
          diag: null,
        });
      }
      renderMcpServers();
      await commitaisettings();
    },
  });

  void getKnowledgeIndexStatus().then(applyKnowledgeProgressUi).catch(() => {});
  void listen<KnowledgeIndexProgressPayload>("knowledge-index-progress", (event) => {
    applyKnowledgeProgressUi(event.payload);
  });

  void getaisettings().then(fillaisettings);
  void refreshKnowledgeIndexSummary();
  void listchatsessions()
    .then((store) => {
      savedSessionCount = store.sessions.length;
      rendersessionssummary();
    })
    .catch(() => {
      rendersessionssummary();
    });
  void getpetsettings().then((pet) => syncwellnessradios(pet.wellness_interval_min ?? 0));
  void getusagestats().then((stats) => {
    usagestats = stats;
    renderusagestats();
  });
  void getappversion().then((ver) => {
    appversionel.textContent = `Wobble v${ver}`;
  });
  void getentitlement().then(applyentitlement);
  void getappicon().then((icon) => {
    storedicon = icon;
    rendericons();
  });
  void getlanguage().then((info) => {
    langsetting = info.setting;
    langinputs.forEach((el) => {
      el.checked = el.value === langsetting;
    });
    options.onlanguagechanged(info);
  });

  void listen<EntitlementInfo>("entitlement-changed", (event) => {
    entitlement = event.payload;
    renderentitlement();
    options.onentitlementchanged(entitlement);
  });
  void listen<AppIcon>("app-icon-changed", (event) => {
    storedicon = event.payload;
    rendericons();
  });
  void listen<UsageStats>("usage-stats-changed", (event) => {
    usagestats = event.payload;
    renderusagestats();
  });

  return {
    getentitlementinfo: () => entitlement,
    runstarttrial,
    rerender: () => {
      rendericons();
      renderentitlement();
      renderusagestats();
      renderskillslots();
      renderknowledgefolders();
      renderKnowledgeIndexSummary();
      renderMcpServers();
      populateTtsVoices();
      syncVoiceUi();
      renderWorkflows();
      rendersessionssummary();
      syncaifields();
    },
  };
}
