import { emit, listen } from "@tauri-apps/api/event";
import { save } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import iconn2 from "../../src-tauri/icons/variants/n2-app128.png";
import iconn2a from "../../src-tauri/icons/variants/n2a-app128.png";
import iconn2b from "../../src-tauri/icons/variants/n2b-app128.png";
import iconn2c from "../../src-tauri/icons/variants/n2c-app128.png";
import { clearbanner, notify, notifypro, toast } from "../shared/feedback";
import { t, type I18nKey } from "../shared/i18n";
import {
  activatelicense,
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
  saveaisettings,
  savepetsettings,
  setappicon,
  setlanguage,
  starttrial,
  testaiconnection,
  type AiModelOption,
  type AiProvider,
  type AiRole,
  type AiSettings,
  type AppIcon,
  type CustomSkill,
  type EntitlementInfo,
  type LanguageInfo,
  type LanguageSetting,
  type UsageStats,
} from "../shared/settings";

/** Polar.sh 상용 결제 체크아웃 URL (출시 전 실제 상품 URL로 교체, .docs/commercial/README.md 참고) */
const BUY_PRO_URL = "https://polar.sh";

const APP_ICONS: { id: AppIcon; key: I18nKey; url: string }[] = [
  { id: "n2", key: "icon_n2", url: iconn2 },
  { id: "n2a", key: "icon_n2a", url: iconn2a },
  { id: "n2b", key: "icon_n2b", url: iconn2b },
  { id: "n2c", key: "icon_n2c", url: iconn2c },
];

const AI_DEFAULT_MODELS: Record<AiProvider, string> = {
  gemini: "gemini-2.5-flash",
  openai: "gpt-4o-mini",
  claude: "claude-3-5-haiku-latest",
  ollama: "llama3.2-vision",
};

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
  const aiapikeyrow = document.getElementById("ai-api-key-row") as HTMLElement;
  const aiapikeyinput = document.getElementById("ai-api-key") as HTMLInputElement;
  const aiapikeytoggle = document.getElementById("ai-api-key-toggle") as HTMLButtonElement;
  const aimodelselect = document.getElementById("ai-model-select") as HTMLSelectElement;
  const aimodelinput = document.getElementById("ai-model") as HTMLInputElement;
  const aibaseurlrow = document.getElementById("ai-base-url-row") as HTMLElement;
  const aibaseurlinput = document.getElementById("ai-base-url") as HTMLInputElement;
  const aibubbleshortcutinput = document.getElementById("ai-bubble-shortcut") as HTMLInputElement;
  const aighostshortcutinput = document.getElementById("ai-ghost-shortcut") as HTMLInputElement;
  const aighostopacityinput = document.getElementById("ai-ghost-opacity") as HTMLInputElement;
  const aighostopacityvalue = document.getElementById("ai-ghost-opacity-value") as HTMLElement;
  aighostopacityinput.addEventListener("input", () => {
    aighostopacityvalue.textContent = `${aighostopacityinput.value}%`;
  });
  const ainotefilepathinput = document.getElementById("ai-note-file-path") as HTMLInputElement;
  const aiwebhookurlinput = document.getElementById("ai-webhook-url") as HTMLInputElement;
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

  function syncaifields() {
    aiproviderinputs.forEach((el) => {
      el.checked = el.value === aiprovider;
    });
    const isollama = aiprovider === "ollama";
    aiapikeyrow.hidden = isollama;
    aibaseurlrow.hidden = !isollama;
    aiapikeyinput.placeholder = t("ai_api_key_placeholder");
    aimodelinput.placeholder = t("ai_model_placeholder", { model: AI_DEFAULT_MODELS[aiprovider] });
    aibaseurlinput.placeholder = t("ai_base_url_placeholder");
    ainotefilepathinput.placeholder = t("ai_note_file_placeholder");
  }

  function clearmodelselect() {
    aimodelselect.innerHTML = "";
    aimodelselect.hidden = true;
  }

  function fillmodelselect(models: AiModelOption[]) {
    if (models.length === 0) {
      clearmodelselect();
      return;
    }
    aimodelselect.innerHTML = "";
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

  function readaisettings(): AiSettings {
    return {
      provider: aiprovider,
      api_key: aiapikeyinput.value.trim(),
      model: aimodelinput.value.trim(),
      base_url: aibaseurlinput.value.trim() || "http://localhost:11434",
      bubble_shortcut: aibubbleshortcutinput.value.trim(),
      ghost_shortcut: aighostshortcutinput.value.trim(),
      ghost_opacity: Number(aighostopacityinput.value) || 36,
      note_file_path: ainotefilepathinput.value.trim(),
      webhook_url: aiwebhookurlinput.value.trim(),
      daily_briefing_time: aibriefingtimeinput.value.trim(),
      ai_role: airole,
      custom_skills: customskills.map((s, idx) => ({
        id: s.id || `skill_${idx + 1}`,
        label: s.label.trim(),
        prompt: s.prompt.trim(),
      })),
    };
  }

  function fillaisettings(ai: AiSettings) {
    aiprovider = ai.provider;
    aiapikeyinput.value = ai.api_key;
    aimodelinput.value = ai.model;
    aibaseurlinput.value = ai.base_url || "http://localhost:11434";
    aibubbleshortcutinput.value = ai.bubble_shortcut ?? "Ctrl+Alt+A";
    aighostshortcutinput.value = ai.ghost_shortcut ?? "Ctrl+Shift+G";
    const ghostOp = String(ai.ghost_opacity ?? 36);
    aighostopacityinput.value = ghostOp;
    aighostopacityvalue.textContent = `${ghostOp}%`;
    ainotefilepathinput.value = ai.note_file_path ?? "";
    aiwebhookurlinput.value = ai.webhook_url ?? "";
    aibriefingtimeinput.value = ai.daily_briefing_time ?? "";
    airole = (ai.ai_role as AiRole) || "general";
    airoleinputs.forEach((el) => {
      el.checked = el.value === airole;
    });
    customskills = Array.isArray(ai.custom_skills) ? ai.custom_skills.map((s) => ({ ...s })) : [];
    renderskillslots();
    syncaifields();
  }

  function rendericons() {
    icongridel.innerHTML = APP_ICONS.map(({ id, key, url }) => {
      const name = t(key);
      const checked = storedicon === id ? "checked" : "";
      return `<label class="option-card" title="${name}"><input type="radio" name="app_icon" value="${id}" ${checked} /><span class="thumb"><img src="${url}" alt="" draggable="false" /></span><span>${name}</span></label>`;
    }).join("");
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
      aiprovider = input.value as AiProvider;
      aistatusel.textContent = "";
      delete aistatusel.dataset.tone;
      clearmodelselect();
      syncaifields();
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
    let loadedcount = 0;
    try {
      const models = await listaimodels(current);
      loadedcount = models.length;
      fillmodelselect(models);

      const result = await testaiconnection(readaisettings());
      aistatusel.dataset.tone = "success";
      aistatusel.textContent =
        loadedcount > 0
          ? t("ai_models_loaded_ok", { count: loadedcount, result })
          : t("ai_test_ok", { result });
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      const detail = msg.startsWith("E16:") ? msg.slice(4).trim() : msg;
      aistatusel.dataset.tone = "danger";
      if (msg.startsWith("E14:")) {
        aistatusel.textContent = t("e14_title");
      } else if (loadedcount > 0) {
        aistatusel.textContent = t("ai_models_loaded_warn", { count: loadedcount, detail });
      } else {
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
    clearbanner("ai-skills");
    try {
      const saved = await saveaisettings(readaisettings());
      fillaisettings(saved);
      void emit("ai-settings-changed", saved);
      toast("success", t("ai_saved"));
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      if (msg.startsWith("E10:") || msg.startsWith("PRO_REQUIRED:")) {
        notifypro("ai-skills", {
          canTrial: entitlement.trial_started_at === 0,
          onStartTrial: () => void runstarttrial(),
          onOpenPro: options.onopenpro,
        });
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
      syncaifields();
    },
  };
}
