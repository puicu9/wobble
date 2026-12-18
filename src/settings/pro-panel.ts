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
  getlanguage,
  getpetsettings,
  getthirdpartynotices,
  getusagestats,
  listaimodels,
  listchatsessions,
  saveaisettings,
  savepetsettings,
  setappicon,
  setlanguage,
  starttrial,
  testaiconnection,
  testwebhook,
  type AiConnectionDiagnosis,
  type AiModelOption,
  type AiProvider,
  type AiRole,
  type AiSettingsUpdateInput,
  type AiSettingsView,
  type AppIcon,
  type CustomSkill,
  type EntitlementInfo,
  type LanguageInfo,
  type LanguageSetting,
  type ProviderConfigUpdateInput,
  type ProviderConfigView,
  type QuickClipboardAction,
  type UsageStats,
} from "../shared/settings";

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
    aiskillscountel.textContent = `${customskills.length}/4`;
    aiskilladdbtn.disabled = customskills.length >= 4;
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
      promptinput.maxLength = 500;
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
      })),
    };
  }

  function fillaisettings(ai: AiSettingsView) {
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
    aisavebtn.disabled = true;
    aiskillssavebtn.disabled = true;
    clearbanner("ai-provider");
    clearbanner("ai-knowledge");
    clearbanner("ai-shortcuts");
    clearbanner("ai-webhook");
    clearbanner("ai-skills");
    aibaseurlinput.removeAttribute("aria-invalid");
    aiwebhookurlinput.removeAttribute("aria-invalid");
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
        notify("ai-provider", "warning", t("e21_title"), t("e21_desc"));
      } else if (msg.startsWith("E22:")) {
        aiwebhookurlinput.setAttribute("aria-invalid", "true");
        notify("ai-webhook", "warning", t("e22_title"), t("e22_desc", { detail: msg.slice(4).trim() }));
      } else if (msg.startsWith("E23:")) {
        notify("ai-knowledge", "warning", t("e23_title"), t("e23_desc"));
      } else if (msg.startsWith("E19:SHORTCUT_CONFLICT")) {
        aibubbleshortcutinput.value = savedBubbleShortcut;
        aighostshortcutinput.value = savedGhostShortcut;
        aiquickclipshortcutinput.value = savedQuickClipShortcut;
        aiquickclipshortcutinput.setAttribute("aria-invalid", "true");
        notify("ai-shortcuts", "warning", t("e19_title"), t("e19_shortcut_conflict"));
      } else if (msg.startsWith("E19:SHORTCUT_RESERVED")) {
        aibubbleshortcutinput.value = savedBubbleShortcut;
        aighostshortcutinput.value = savedGhostShortcut;
        aiquickclipshortcutinput.value = savedQuickClipShortcut;
        aiquickclipshortcutinput.setAttribute("aria-invalid", "true");
        notify("ai-shortcuts", "warning", t("e19_title"), t("e19_shortcut_reserved"));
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
    if (customskills.length >= 4) {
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

  void getaisettings().then(fillaisettings);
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
      rendersessionssummary();
      syncaifields();
    },
  };
}
