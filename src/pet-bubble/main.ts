import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { setresolvedlang, t, type I18nKey } from "../shared/i18n";
import {
  appendnotetofile,
  askpetai,
  capturescreen,
  compresspngtojpeg,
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
  opennotelocation,
  openregionselector,
  opensettingswindow,
  pausepomodoro,
  resetpomodoro,
  savetodos,
  sendnotetowebhook,
  setclipboardtext,
  setpetbubblepinned,
  setpetbubblesidepanel,
  setpetbubblesize,
  startpomodoro,
  starttrial,
  togglepause,
  togglespotlight,
  toggleghostmode,
  type AiResponse,
  type AiRole,
  type AiSettings,
  type CaptureResult,
  type ChatTurn,
  type CustomSkill,
  type DroppedPetPayload,
  type EntitlementInfo,
  type LanguageInfo,
  type NotePreviewData,
  type PomodoroSnapshot,
  type RecentNoteItem,
  type TodoItem,
} from "../shared/settings";
import { rendersafemarkdown } from "./markdown";

interface PomodoroCompletePayload {
  completed_phase: "focus" | "break";
  next_phase: string;
  completed_sessions: number;
}

interface ChatMessageItem {
  role: "user" | "assistant";
  content: string;
  targetTitle?: string | null;
  aiRole?: AiRole;
}

const MAX_CHAT_MESSAGES = 12; // 최대 6턴 (사용자 6 + AI 6)
const PRO_ROLES: ReadonlySet<AiRole> = new Set(["dev", "writer", "tutor", "coach"]);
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
const bubblestatuspill = document.getElementById("bubble-status-pill") as HTMLElement;
const newchatbtn = document.getElementById("btn-new-chat") as HTMLButtonElement;
const quicknotepanelbtn = document.getElementById("quick-note-panel") as HTMLButtonElement;
const focuschatbtn = document.getElementById("btn-focus-chat") as HTMLButtonElement;
const quickghostbtn = document.getElementById("quick-ghost") as HTMLButtonElement;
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
const todosummarybtn = document.getElementById("btn-todo-summary") as HTMLButtonElement;
const todobodyel = document.getElementById("todo-drawer-body") as HTMLElement;
const todoaddform = document.getElementById("todo-add-form") as HTMLFormElement;
const todoinput = document.getElementById("todo-input") as HTMLInputElement;
const todoaddbtn = document.getElementById("btn-todo-add") as HTMLButtonElement;
const todolistel = document.getElementById("todo-list") as HTMLUListElement;

const responseel = document.getElementById("bubble-response") as HTMLElement;
const probannerel = document.getElementById("bubble-pro-banner") as HTMLElement;
const protitleel = document.getElementById("bubble-pro-title") as HTMLElement;
const prodescel = document.getElementById("bubble-pro-desc") as HTMLElement;
const protrialbtn = document.getElementById("btn-pro-trial") as HTMLButtonElement;
const prosettingsbtn = document.getElementById("btn-pro-settings") as HTMLButtonElement;
const proclosebtn = document.getElementById("btn-pro-close") as HTMLButtonElement;

const placeholderel = document.getElementById("bubble-placeholder") as HTMLElement;
const chatthreadel = document.getElementById("chat-thread") as HTMLElement;
const loadingel = document.getElementById("bubble-loading") as HTMLElement;
const thinkinglabelel = document.getElementById("label-thinking") as HTMLElement;
const errorel = document.getElementById("bubble-error") as HTMLElement;
const errortitleel = document.getElementById("bubble-error-title") as HTMLElement;
const errordescel = document.getElementById("bubble-error-desc") as HTMLElement;
const errorsettingsbtn = document.getElementById("btn-error-settings") as HTMLButtonElement;
const toastel = document.getElementById("bubble-toast") as HTMLElement;

const formel = document.getElementById("bubble-form") as HTMLFormElement;
const attachbtn = document.getElementById("btn-attach-screen") as HTMLButtonElement;
const attachnotesbtn = document.getElementById("btn-attach-notes") as HTMLButtonElement;
const promptinput = document.getElementById("bubble-prompt-input") as HTMLTextAreaElement;
const sendbtn = document.getElementById("btn-send") as HTMLButtonElement;

let ispinned = false;
let ispaused = false;
let attachscreen = false;
let attachnotes = false;
let busy = false;
let ispro = false;
let cantrial = true;
let selectedrole: AiRole = "general";
let customskills: CustomSkill[] = [];
let todos: TodoItem[] = [];
let messages: ChatMessageItem[] = [];
let pendingcapture: CaptureResult | null = null;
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

/** 다중 줄 textarea 높이를 내용에 맞게 30px~88px 사이로 자동 조절한다. */
function resizeinput(): void {
  promptinput.style.height = "auto";
  const next = Math.min(88, Math.max(30, promptinput.scrollHeight));
  promptinput.style.height = `${next}px`;
}

/** 첨부된 캡처 이미지 미리보기 상태를 갱신한다. */
function setpendingcapture(cap: CaptureResult | null): void {
  pendingcapture = cap;
  if (cap) {
    capturepreviewimg.src = cap.base64_png.startsWith("data:")
      ? cap.base64_png
      : `data:image/png;base64,${cap.base64_png}`;
    capturepreviewtitle.textContent = cap.target_title || t("bubble_target_active");
    capturepreviewel.hidden = false;
  } else {
    capturepreviewimg.removeAttribute("src");
    capturepreviewtitle.textContent = "";
    capturepreviewel.hidden = true;
  }
}

/** S-6 미니 토스트 표시 */
function showminitoast(text: string): void {
  window.clearTimeout(toasttimer);
  toastel.textContent = text;
  toastel.hidden = false;
  toasttimer = window.setTimeout(() => {
    toastel.hidden = true;
  }, 3000);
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

/** Quick Todo 목록 및 카운트 렌더링 */
function rendertodos(): void {
  const donecount = todos.filter((item) => item.done).length;
  todocountpill.textContent =
    todos.length === 0
      ? t("bubble_todo_empty_count")
      : t("bubble_todo_count", { done: donecount, total: todos.length });

  todolistel.replaceChildren();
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

    const span = document.createElement("span");
    span.className = "todo-item-text";
    span.textContent = item.text;

    const delbtn = document.createElement("button");
    delbtn.type = "button";
    delbtn.className = "todo-del-btn";
    delbtn.textContent = "✕";
    delbtn.setAttribute("aria-label", t("bubble_todo_delete_aria", { text: item.text }));
    delbtn.addEventListener("click", () => {
      const next = todos.filter((entry) => entry.id !== item.id);
      void committodos(next);
    });

    li.append(checkbox, span, delbtn);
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
    rendertodos(); // UI를 기존 상태로 되돌림
    const msg = err instanceof Error ? err.message : String(err);
    if (msg.startsWith("E10:")) {
      showprobanner();
    } else if (msg.startsWith("E19:")) {
      showerror(err);
    } else {
      showerror(err);
    }
  }
}

/** 대화 스레드 렌더링 */
function renderchatthread(): void {
  newchatbtn.disabled = messages.length === 0 || busy;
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
    } else {
      const head = document.createElement("div");
      head.className = "chat-msg-head";

      const namelabel = document.createElement("span");
      namelabel.textContent = `🐾 ${t("bubble_assistant_label")}`;
      head.append(namelabel);

      if (msg.aiRole && msg.aiRole in ROLE_LABEL_KEYS) {
        const rolebadge = document.createElement("span");
        rolebadge.className = "chat-role-badge";
        rolebadge.textContent = t(ROLE_LABEL_KEYS[msg.aiRole]);
        head.append(rolebadge);
      }

      if (msg.targetTitle) {
        const targetbadge = document.createElement("span");
        targetbadge.className = "target-badge";
        targetbadge.textContent = msg.targetTitle;
        head.append(targetbadge);
      }

      const donebadge = document.createElement("span");
      donebadge.className = "chat-done-badge";
      donebadge.textContent = "✓ 완료";
      head.append(donebadge);

      const mdbody = document.createElement("div");
      rendersafemarkdown(mdbody, msg.content);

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
      todobtn.textContent = "✅ 할 일 추출";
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
              });
            }
          }
          if (added.length === 0) {
            showminitoast("추가할 새 할 일이 없습니다.");
            return;
          }
          todos = [...todos, ...added];
          await savetodos(todos);
          rendertodos();
          applychatfocusmode(false);
          todotogglebtn.setAttribute("aria-expanded", "true");
          todobodyel.hidden = false;
          showminitoast(`✅ 할 일 ${added.length}건을 추가했습니다.`);
        } catch (err) {
          showerror(err);
        } finally {
          todobtn.disabled = false;
        }
      });

      actions.append(copybtn, notebtn, todobtn);
      card.append(head, mdbody, actions);
    }

    chatthreadel.append(card);
  }

  savechathistory();
  responseel.scrollTop = responseel.scrollHeight;
}

/** 현재 언어에 맞춰 말풍선 UI 텍스트를 갱신한다. */
function applybubblei18n(): void {
  titleel.textContent = t("bubble_title");
  newchatbtn.textContent = t("bubble_btn_new_chat");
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
  todosummarybtn.textContent = t("bubble_todo_summary");
  todoinput.placeholder = t("bubble_todo_placeholder");
  todoaddbtn.textContent = t("bubble_todo_add");
  rendertodos();

  placeholderel.textContent = ispro ? t("bubble_empty_hint_pro") : t("bubble_empty_hint_free");
  thinkinglabelel.textContent = t("bubble_thinking");
  errorsettingsbtn.textContent = t("bubble_btn_open_settings");

  attachbtn.title = t("bubble_attach_screen");
  promptinput.placeholder = t("bubble_input_placeholder");
  promptinput.setAttribute("aria-label", t("bubble_input_aria"));
  sendbtn.textContent = t("bubble_btn_send");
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

/** 요청 중 버튼 비활성화 토글 */
function setstatuspill(state: "idle" | "busy" | "done"): void {
  window.clearTimeout(statuspilltimer);
  if (state === "idle") {
    bubblestatuspill.hidden = true;
    bubblestatuspill.removeAttribute("data-status");
    bubblestatuspill.textContent = "";
    return;
  }
  bubblestatuspill.dataset.status = state;
  bubblestatuspill.textContent = state === "busy" ? "⏳ 처리 중…" : "✓ 완료!";
  bubblestatuspill.hidden = false;
  if (state === "done") {
    statuspilltimer = window.setTimeout(() => {
      bubblestatuspill.hidden = true;
    }, 4500);
  }
}

function setbusy(next: boolean): void {
  busy = next;
  if (next) {
    setstatuspill("busy");
  }
  screenanalyzebtn.disabled = next;
  captureregionbtn.disabled = next;
  capturecurrentbtn.disabled = next;
  todosummarybtn.disabled = next;
  sendbtn.disabled = next;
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

/** AI 또는 포모도로 완료 답변을 대화 스레드에 추가 */
function pushassistantmessage(
  text: string,
  targetTitle?: string | null,
  userLabel?: string,
  roleUsed?: AiRole,
): void {
  loadingel.hidden = true;
  errorel.hidden = true;
  setstatuspill("done");

  if (!ispro) {
    // Free 사용자는 1:1 단발성 모드로 직전 1쌍만 표시
    messages = [];
  }

  if (userLabel) {
    messages.push({ role: "user", content: userLabel });
  }
  messages.push({
    role: "assistant",
    content: text,
    targetTitle: targetTitle?.trim() || null,
    aiRole: roleUsed,
  });

  if (messages.length > MAX_CHAT_MESSAGES) {
    messages = messages.slice(messages.length - MAX_CHAT_MESSAGES);
  }
  renderchatthread();
}

/** E10 / E14~E19 에러 코드를 파싱해 안내 영역을 표시한다. */
function showerror(raw: unknown): void {
  const msg = raw instanceof Error ? raw.message : String(raw);
  loadingel.hidden = true;

  if (msg.startsWith("E10:")) {
    showprobanner();
    return;
  }

  errorel.hidden = false;
  errorsettingsbtn.hidden = true;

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
  } else {
    const detail = msg.startsWith("E16:") ? msg.slice(4).trim() : msg;
    errortitleel.textContent = t("e16_title");
    errordescel.textContent = t("e16_desc", { detail });
  }
  responseel.scrollTop = responseel.scrollHeight;
}

/** AI 액션 실행 공통 헬퍼 (다턴 맥락·역할·커스텀 스킬·이미지 경량 압축 전송) */
async function runai(
  mode: string,
  options: {
    prompt?: string;
    include_screen?: boolean;
    use_clipboard?: boolean;
    imageBase64?: string;
    targetTitle?: string;
    ai_role?: AiRole;
    custom_prompt?: string;
    userDisplay?: string;
  } = {},
): Promise<void> {
  if (busy) return;
  setbusy(true);
  showloading();

  const roleToUse = options.ai_role ?? (ispro ? selectedrole : "general");
  const historyToSend: ChatTurn[] | undefined =
    ispro && messages.length > 0
      ? messages.slice(-MAX_CHAT_MESSAGES).map((m) => ({ role: m.role, content: m.content }))
      : undefined;

  try {
    let imageBase64 = options.imageBase64;
    let targetTitle = options.targetTitle;
    let includeScreen = options.include_screen;

    // 화면 분석/첨부 요청 시 먼저 캡처해 JPEG로 압축 전송(타임아웃 방지)
    if (!imageBase64 && (includeScreen || mode === "screen_analyze")) {
      const cap = await capturescreen();
      imageBase64 = cap.base64_png;
      targetTitle = cap.target_title;
      includeScreen = false;
    }

    if (imageBase64) {
      imageBase64 = await compresspngtojpeg(imageBase64);
    }

    const res: AiResponse = await askpetai({
      mode,
      prompt: options.prompt,
      include_screen: includeScreen,
      include_notes: attachnotes,
      note_profile: activeNoteProfile || undefined,
      use_clipboard: options.use_clipboard,
      imageBase64,
      targetTitle,
      history: historyToSend,
      ai_role: roleToUse,
      custom_prompt: options.custom_prompt,
    });

    const userText = options.userDisplay ?? options.prompt;
    pushassistantmessage(res.text, res.target_title, userText, roleToUse);
  } catch (err) {
    setstatuspill("idle");
    showerror(err);
  } finally {
    setbusy(false);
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
}

/** AI 설정(기본 역할, 커스텀 스킬) 반영 */
function applyaisettingsstate(ai: AiSettings): void {
  const role = (ai.ai_role as AiRole) || "general";
  selectedrole = ispro || role === "general" ? role : "general";
  customskills = Array.isArray(ai.custom_skills) ? ai.custom_skills.slice(0, 4) : [];
  const ghostOp = Math.max(15, Math.min(80, ai.ghost_opacity ?? 36)) / 100;
  bubblerootel.style.setProperty("--ghost-opacity", String(ghostOp));
  renderroles();
  rendercustomskills();
}

// 상단 드래그 바 이동
topbarel?.addEventListener("mousedown", (event) => {
  if (event.button !== 0) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest("button, input, select, textarea, a")) return;
  void getCurrentWindow().startDragging();
});

// [새 대화] 버튼
newchatbtn.addEventListener("click", () => {
  if (busy) return;
  messages = [];
  errorel.hidden = true;
  renderchatthread();
});

// 상단 퀵 액션 이벤트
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

// ESC 키로 창 닫기
window.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    event.preventDefault();
    void hidepetbubble();
  }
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

// Quick Todo 드로어 토글
todotogglebtn.addEventListener("click", () => {
  const expanded = todotogglebtn.getAttribute("aria-expanded") === "true";
  todotogglebtn.setAttribute("aria-expanded", String(!expanded));
  todobodyel.hidden = expanded;
});

// Quick Todo 추가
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

// ✨ AI 하루 요약/회고
todosummarybtn.addEventListener("click", () => {
  if (!ispro) {
    showprobanner();
    return;
  }
  const doneList = todos.filter((item) => item.done).map((item) => `- [x] ${item.text}`);
  const pendingList = todos.filter((item) => !item.done).map((item) => `- [ ] ${item.text}`);
  const context = [
    t("bubble_todo_summary_prompt"),
    `Pomodoro sessions completed: ${pomosnap.completed_sessions}`,
    doneList.length > 0 ? `Completed:\n${doneList.join("\n")}` : "Completed: (none)",
    pendingList.length > 0 ? `Remaining:\n${pendingList.join("\n")}` : "",
  ]
    .filter(Boolean)
    .join("\n\n");

  void runai("chat", {
    ai_role: "coach",
    prompt: context,
    userDisplay: t("bubble_todo_summary"),
  });
});

// 화면/창 선택 오버레이 열기
captureregionbtn.addEventListener("click", () => {
  void openregionselector().catch(showerror);
});

// 현재 화면 즉시 캡처 버튼 클릭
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

// 첨부된 캡처 미리보기 해제
captureclearbtn.addEventListener("click", () => {
  setpendingcapture(null);
});

// 메인 화면 분석
screenanalyzebtn.addEventListener("click", () => {
  if (pendingcapture) {
    const cap = pendingcapture;
    setpendingcapture(null);
    void runai("screen_analyze", {
      imageBase64: cap.base64_png,
      targetTitle: cap.target_title,
      userDisplay: t("bubble_btn_screen"),
    });
    return;
  }
  void runai("screen_analyze", {
    include_screen: true,
    userDisplay: t("bubble_btn_screen"),
  });
});

// 클립보드·정리 AI 칩 5종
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
        });
      } else {
        void runai("organize", { include_screen: true, userDisplay: label });
      }
      return;
    }
    void runai(mode, { use_clipboard: true, userDisplay: label });
  });
}

// E14 에러 시 설정 창 열기
errorsettingsbtn.addEventListener("click", () => {
  void opensettingstab("ai");
});

// 하단 화면 첨부 토글
attachbtn.addEventListener("click", () => {
  attachscreen = !attachscreen;
  attachbtn.setAttribute("aria-pressed", String(attachscreen));
});

// 다중 줄 입력창 자동 높이 조절 및 Enter/Shift+Enter 처리
promptinput.addEventListener("input", resizeinput);
promptinput.addEventListener("keydown", (event) => {
  if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
    event.preventDefault();
    formel.requestSubmit();
  }
});

// 하단 입력 전송
formel.addEventListener("submit", (event) => {
  event.preventDefault();
  const prompt = promptinput.value.trim();
  const cap = pendingcapture;
  if (!prompt && !attachscreen && !cap) return;

  const include = attachscreen;
  attachscreen = false;
  attachbtn.setAttribute("aria-pressed", "false");
  promptinput.value = "";
  resizeinput();
  if (cap) {
    setpendingcapture(null);
  }

  void runai("chat", {
    prompt: prompt || undefined,
    include_screen: cap ? false : include,
    imageBase64: cap?.base64_png,
    targetTitle: cap?.target_title,
    userDisplay: prompt || t("bubble_btn_screen"),
  });
});

// 초기 데이터 로드 및 이벤트 구독
void Promise.all([
  getentitlement().then(applyentitlementstate),
  getaisettings().then(applyaisettingsstate),
  gettodos().then((list) => {
    todos = list;
    rendertodos();
  }),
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

void listen<AiSettings>("ai-settings-changed", (event) => {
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
    // AI 포모도로 코칭 시도 → 키 미설정/오프라인/실패 시 기존 오프라인 문구로 부드럽게 폴백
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

// ==================== 창 자유 리사이즈 & 노트 미리보기 사이드 패널 ====================

const BUBBLE_SIZE_STORAGE_KEY = "wobble_bubble_base_size";
const SIDE_PANEL_WIDTH = 320;
let basebubblewidth = 400;
let basebubbleheight = 480;
let sidepanelopen = false;

const notesidepane = document.getElementById("note-side-pane") as HTMLElement;
const notepanefileel = document.getElementById("note-pane-file") as HTMLElement;
const notepaneclosebtn = document.getElementById("btn-note-pane-close") as HTMLButtonElement;
const noteopenfilebtn = document.getElementById("btn-note-open-file") as HTMLButtonElement;
const noteopenfolderbtn = document.getElementById("btn-note-open-folder") as HTMLButtonElement;
const noteprofileselect = document.getElementById("note-profile-select") as HTMLSelectElement;
const notehistorysearch = document.getElementById("note-history-search") as HTMLInputElement;
const axbriefingbtn = document.getElementById("btn-ax-briefing") as HTMLButtonElement;
const briefingalertbar = document.getElementById("briefing-alert-bar") as HTMLElement;
const briefingnowbtn = document.getElementById("btn-briefing-now") as HTMLButtonElement;
const briefingdismissbtn = document.getElementById("btn-briefing-dismiss") as HTMLButtonElement;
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
const notedrafttitle = document.getElementById("note-draft-title") as HTMLInputElement;
const notedraftcontent = document.getElementById("note-draft-content") as HTMLTextAreaElement;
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
    // 저장된 크기 파싱 실패 시 기본값 유지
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
    // localStorage 접근 불가 시 무시
  }
}

quickresizetogglebtn.addEventListener("click", () => {
  const isExpanded = basebubblewidth >= 540 || basebubbleheight >= 580;
  const targetW = isExpanded ? 400 : 620;
  const targetH = isExpanded ? 480 : 660;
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
    void setpetbubblesize(400, 480, anchorRightBottom).then(([actualW, actualH]) => {
      savebubblesize(actualW, actualH);
      showminitoast("창 크기를 기본값(400×480)으로 복원했습니다.");
    });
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
      if (rafId) {
        window.cancelAnimationFrame(rafId);
      }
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
    : `${heading}\n\n(내용을 입력하세요)\n\n---`;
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
  notehistorylist.innerHTML = "";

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
      ? `아직 파일이 생성되지 않았습니다.\n저장 시 ${data.file_name}에 기록됩니다.`
      : query
        ? "검색어와 일치하는 노트가 없습니다."
        : "아직 기록된 노트가 없습니다.";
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
    copyhistbtn.textContent = "복사";
    copyhistbtn.addEventListener("click", () => {
      void setclipboardtext(item.content).then(() => {
        showminitoast("노트 내용을 복사했습니다.");
      });
    });

    const quotehistbtn = document.createElement("button");
    quotehistbtn.type = "button";
    quotehistbtn.className = "note-mini-btn";
    quotehistbtn.textContent = "대화에 인용";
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
  if (draft) {
    notedrafttitle.focus();
  }
}

quicknotepanelbtn.addEventListener("click", () => {
  void setsidepanelopen(!sidepanelopen).then(() => {
    if (sidepanelopen && !notedraftcontent.value.trim()) {
      switchnotetab("history");
    }
  });
});

notepaneclosebtn.addEventListener("click", () => {
  void setsidepanelopen(false);
});

noteopenfilebtn.addEventListener("click", () => {
  void opennotelocation(false, activeNoteProfile || undefined).catch(showerror);
});

noteopenfolderbtn.addEventListener("click", () => {
  void opennotelocation(true, activeNoteProfile || undefined).catch(showerror);
});

noteprofileselect.addEventListener("change", () => {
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
  await setsidepanelopen(true);
  switchnotetab("history");
  axbriefingbtn.click();
});

briefingdismissbtn.addEventListener("click", () => {
  briefingalertbar.hidden = true;
});

void listen<{ time: string; date: string }>("pet-daily-briefing-reminder", () => {
  briefingalertbar.hidden = false;
});

notehistorysearch.addEventListener("input", () => {
  if (cachednotesdata) {
    rendernotepreviewdata(cachednotesdata);
  }
});

axbriefingbtn.addEventListener("click", async () => {
  if (axbriefingbtn.disabled) return;
  axbriefingbtn.disabled = true;
  const origText = axbriefingbtn.textContent;
  axbriefingbtn.textContent = "⏳ 브리핑 생성 중…";

  try {
    const now = new Date();
    const today = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
    const todayNotes = (cachednotesdata?.recent_notes ?? []).filter((n) =>
      n.timestamp.startsWith(today),
    );
    const doneTodos = todos.filter((item) => item.done).map((item) => `- [x] ${item.text}`);
    const pendingTodos = todos.filter((item) => !item.done).map((item) => `- [ ] ${item.text}`);
    const noteSummaryLines = todayNotes.map((n) =>
      n.title ? `- **${n.title}**: ${n.content.slice(0, 180)}` : `- ${n.content.slice(0, 180)}`,
    );

    const rawContext = [
      `날짜: ${today}`,
      doneTodos.length ? `완료된 할 일:\n${doneTodos.join("\n")}` : "완료된 할 일: 없음",
      pendingTodos.length ? `남은 할 일:\n${pendingTodos.join("\n")}` : "남은 할 일: 없음",
      noteSummaryLines.length ? `오늘의 노트:\n${noteSummaryLines.join("\n")}` : "오늘의 노트: 없음",
    ].join("\n\n");

    let briefingContent: string;
    try {
      const res = await askpetai({
        mode: "daily_review",
        prompt: `아래 오늘의 할 일과 노트를 바탕으로 Slack/팀즈에 바로 공유할 수 있는 깔끔한 '데일리 AX 업무 브리핑'(1. 완료 업무, 2. 진행 예정, 3. 주요 메모/인사이트)을 Markdown으로 작성해줘.\n\n${rawContext}`,
      });
      briefingContent = res.text;
    } catch {
      // API 키 미설정/오프라인 환경에서도 즉시 사용 가능한 로컬 템플릿 폴백
      briefingContent = [
        `### 1. 완료 업무 (${doneTodos.length}건)`,
        doneTodos.length ? doneTodos.join("\n") : "- (완료된 항목 없음)",
        "",
        `### 2. 진행 예정 (${pendingTodos.length}건)`,
        pendingTodos.length ? pendingTodos.join("\n") : "- (남은 항목 없음)",
        "",
        `### 3. 오늘의 주요 메모 (${todayNotes.length}건)`,
        noteSummaryLines.length ? noteSummaryLines.join("\n") : "- (기록된 노트 없음)",
      ].join("\n");
    }

    await opennotepreview({
      title: `${today} 데일리 AX 업무 브리핑`,
      content: briefingContent,
    });
  } catch (err) {
    showerror(err);
  } finally {
    axbriefingbtn.disabled = false;
    axbriefingbtn.textContent = origText;
  }
});

notecancelbtn.addEventListener("click", () => {
  void setsidepanelopen(false);
});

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
    showminitoast("📤 웹훅으로 전송했습니다!");
  } catch (err) {
    showerror(err);
  } finally {
    notewebhookbtn.disabled = notedraftcontent.value.trim().length === 0;
  }
});

attachnotesbtn.addEventListener("click", () => {
  attachnotes = !attachnotes;
  attachnotesbtn.setAttribute("aria-pressed", String(attachnotes));
  if (attachnotes) {
    showminitoast("📚 내 노트 참고 모드가 켜졌습니다.");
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

// ==================== 대화 기록 영구 저장, 클립보드 이미지 붙여넣기, 펫 드롭 연동 ====================

const CHAT_HISTORY_STORAGE_KEY = "wobble_bubble_chat_history";

function savechathistory(): void {
  try {
    const trimmed = messages.slice(-MAX_CHAT_MESSAGES);
    window.localStorage.setItem(CHAT_HISTORY_STORAGE_KEY, JSON.stringify(trimmed));
  } catch {
    // localStorage 접근 불가 시 무시
  }
}

function loadchathistory(): void {
  try {
    const raw = window.localStorage.getItem(CHAT_HISTORY_STORAGE_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw) as ChatMessageItem[];
    if (Array.isArray(parsed) && parsed.length > 0) {
      messages = parsed.slice(-MAX_CHAT_MESSAGES);
      renderchatthread();
    }
  } catch {
    // 손상된 기록 무시
  }
}

loadchathistory();

// 입력창에 클립보드 이미지 붙여넣기(Ctrl+V) 지원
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
        target_title: "📋 클립보드 이미지",
      });
      showminitoast("클립보드 이미지를 첨부했습니다.");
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
      showminitoast(`드롭한 이미지(${payload.title})를 첨부했습니다.`);
      promptinput.focus();
    };
    img.src = dataUrl;
  } else if (payload.kind === "text" && payload.text) {
    const prefix = promptinput.value.trim();
    promptinput.value = prefix ? `${prefix}\n\n${payload.text}` : payload.text;
    resizeinput();
    showminitoast(`드롭한 내용(${payload.title})을 입력창에 불러왔습니다.`);
    promptinput.focus();
  }
});

// ==================== 대화 집중 모드, 고스트 모드, 꼬리 위치 추적 ====================

const CHAT_FOCUS_STORAGE_KEY = "wobble_bubble_chat_focus";

function applychatfocusmode(collapsed: boolean): void {
  bubbletoolscollapsible.hidden = collapsed;
  focuschatbtn.setAttribute("aria-pressed", String(collapsed));
  try {
    window.localStorage.setItem(CHAT_FOCUS_STORAGE_KEY, String(collapsed));
  } catch {
    // localStorage 접근 불가 시 무시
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
      showminitoast("고스트 모드 켜짐 (해제: Ctrl+Shift+G 또는 트레이 메뉴)");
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
