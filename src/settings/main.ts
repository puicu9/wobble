import { listen } from "@tauri-apps/api/event";
import { CHARACTERS, characterurl } from "../shared/characters";
import { applycursor, imageurl, rendershape } from "../shared/cursor";
import {
  beginsave,
  clearbanner,
  endsave,
  failsave,
  initfeedback,
  notify,
  notifyimageerror,
  notifypro,
  refreshsavestate,
  renderfilechip,
  svgicon,
  toast,
} from "../shared/feedback";
import { applydomi18n, charlabel, setresolvedlang, t, type I18nKey } from "../shared/i18n";
import { renderSafeInlineRichText, replaceWithSvg } from "../shared/safe-dom";
import {
  formatoutputs,
  getsettings,
  savecursorimage,
  savesettings,
  takefirstrunbanner,
  type AppSettings,
  type LanguageInfo,
  type RippleButton,
} from "../shared/settings";
import { readimagefile } from "./imagefile";
import { initdropzone } from "./dropzone/dropzone";
import { initpetpanel } from "./pet/pet-panel";
import { initpreset } from "./preset";
import { initpropanel } from "./pro-panel";

type TabName = "cursor" | "pet" | "ai" | "pro";

const DEFAULT_EMOJI = "🐶";
const SHAPES: { id: AppSettings["cursor_shape"]; key: I18nKey }[] = [
  { id: "ring", key: "shape_ring" },
  { id: "target", key: "shape_target" },
  { id: "crosshair", key: "shape_crosshair" },
  { id: "arrow", key: "shape_arrow" },
];

const form = document.getElementById("settings-form") as HTMLFormElement;
const scrollel = document.getElementById("scroll") as HTMLElement;
const firstrunbannerel = document.getElementById("firstrun-banner") as HTMLElement;
const previewboxel = document.getElementById("preview-box") as HTMLElement;
const previewel = document.getElementById("preview") as HTMLElement;
const previewemptyel = document.getElementById("preview-empty") as HTMLElement;
const previewtagel = document.getElementById("preview-tag") as HTMLElement;
const hotspotmarkel = document.getElementById("preview-hotspot-mark") as HTMLElement;
const shapecardsel = document.getElementById("shape-cards") as HTMLElement;
const characterstripel = document.getElementById("character-strip") as HTMLElement;
const filechipel = document.getElementById("cursor-file-chip") as HTMLElement;
const imageinput = document.getElementById("image-input") as HTMLInputElement;
const cutoutinput = document.getElementById("cutout-input") as HTMLInputElement;
const imagepickbtn = document.getElementById("image-pick-btn") as HTMLButtonElement;
const cutoutpickbtn = document.getElementById("cutout-pick-btn") as HTMLButtonElement;
const emojinoteel = document.getElementById("emoji-note") as HTMLElement;

let savedcursor: AppSettings;
let previewcursor: AppSettings;
let savetimer: number | undefined;
let latestsavetoken = 0;
let renderseq = 0;
let hasmissingimagebanner = false;
let activetab: TabName = "cursor";
let previewcharindex = 0;
let previewcycletimer: number | undefined;
const tabscroll: Record<TabName, number> = { cursor: 0, pet: 0, ai: 0, pro: 0 };

function switchtab(tab: TabName) {
  tabscroll[activetab] = scrollel.scrollTop;
  activetab = tab;
  document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((el) => {
    el.setAttribute("aria-selected", String(el.dataset.tab === tab));
  });
  document.querySelectorAll<HTMLElement>("[data-tab-panel]").forEach((el) => {
    el.hidden = el.dataset.tabPanel !== tab;
  });
  scrollel.scrollTop = tabscroll[tab];
}

function rendershapecards() {
  const frag = document.createDocumentFragment();
  for (const { id, key } of SHAPES) {
    const label = document.createElement("label");
    label.className = "option-card";
    const input = document.createElement("input");
    input.type = "radio";
    input.name = "cursor_shape";
    input.value = id;
    const thumb = document.createElement("span");
    thumb.className = "thumb";
    replaceWithSvg(
      thumb,
      rendershape({
        cursor_shape: id,
        fill_color: "#ffc800",
        fill_opacity: 0.35,
        stroke_color: "#ff9800",
        stroke_width: 8,
      }),
    );
    const span = document.createElement("span");
    span.textContent = t(key);
    label.append(input, thumb, span);
    frag.append(label);
  }
  shapecardsel.replaceChildren(frag);
  if (previewcursor) fillform(previewcursor);
}

function rendercharacterstrip() {
  const frag = document.createDocumentFragment();
  for (const { id, name } of CHARACTERS) {
    const label = charlabel(id, name);
    const img = document.createElement("img");
    img.src = characterurl(id);
    img.alt = label;
    img.title = label;
    img.draggable = false;
    frag.append(img);
  }
  characterstripel.replaceChildren(frag);
}

rendercharacterstrip();

function fillform(settings: AppSettings) {
  for (const [key, value] of Object.entries(settings)) {
    if (key === "ripple_buttons" && Array.isArray(value)) {
      form.querySelectorAll<HTMLInputElement>('input[name="ripple_buttons"]').forEach((box) => {
        box.checked = value.includes(box.value as RippleButton);
      });
      continue;
    }
    const field = form.elements.namedItem(key) as HTMLInputElement | RadioNodeList | null;
    if (field) field.value = String(value);
  }
}

function readform(base: AppSettings): AppSettings {
  const data = new FormData(form);
  const result: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(base)) {
    if (key === "ripple_buttons") {
      const checked = data.getAll("ripple_buttons").map(String) as RippleButton[];
      result[key] = checked.length > 0 ? checked : ["left"];
      continue;
    }
    const raw = String(data.get(key) ?? value);
    result[key] = typeof value === "number" ? Number(raw) : raw;
  }
  return result as unknown as AppSettings;
}

function updatevisibility() {
  form.querySelectorAll<HTMLElement>("[data-mode]").forEach((el) => {
    el.hidden = !(el.dataset.mode ?? "").split(" ").includes(previewcursor.cursor_mode);
  });
  form.querySelectorAll<HTMLElement>("[data-emoji-style]").forEach((el) => {
    el.hidden = el.dataset.emojiStyle !== previewcursor.emoji_style;
  });
  const cycleTimerRow = form.querySelector<HTMLElement>("[data-cycle-timer]");
  if (cycleTimerRow) {
    cycleTimerRow.hidden = previewcursor.character_cycle !== "timer";
  }
  const rippleon = form.querySelector<HTMLElement>("[data-ripple-on]");
  if (rippleon) rippleon.hidden = previewcursor.click_ripple !== "on";

  form.querySelectorAll<HTMLElement>("[data-ripple-btn]").forEach((el) => {
    const btn = el.dataset.rippleBtn as RippleButton;
    el.hidden = !previewcursor.ripple_buttons.includes(btn);
  });
}

function stoppreviewcycle() {
  window.clearInterval(previewcycletimer);
  previewcycletimer = undefined;
}

function startpreviewcycle() {
  stoppreviewcycle();
  if (!previewcursor || previewcursor.cursor_mode !== "emoji" || previewcursor.emoji_style !== "cycle") {
    return;
  }
  if (previewcursor.character_cycle === "timer") {
    previewcycletimer = window.setInterval(() => {
      previewcharindex = (previewcharindex + 1) % CHARACTERS.length;
      if (previewcursor) {
        void applycursor(previewel, previewcursor, CHARACTERS[previewcharindex].id);
      }
    }, previewcursor.character_interval_ms);
  }
}

// Pro 컨트롤러와 펫 패널 초기화
const proctrl = initpropanel({
  onlanguagechanged: (info: LanguageInfo) => {
    setresolvedlang(info.resolved);
    applydomi18n(document);
    refreshsavestate();
    rendershapecards();
    rendercharacterstrip();
    if (previewcursor) render();
    petctrl?.rerender();
    proctrl?.rerender();
  },
  onentitlementchanged: (info) => {
    if (info.is_pro) {
      clearbanner("emoji");
      clearbanner("image");
      clearbanner("ripple");
      clearbanner("preset");
      clearbanner("pet");
      if (savedcursor) {
        previewcursor = savedcursor;
        fillform(savedcursor);
      }
    }
    if (previewcursor) render();
    petctrl?.rerender();
  },
  onopenpro: () => switchtab("pro"),
});

const petctrl = initpetpanel({
  ispro: () => proctrl.getentitlementinfo().is_pro,
  cantrial: () => proctrl.getentitlementinfo().trial_started_at === 0,
  onstarttrial: () => void proctrl.runstarttrial(),
  onopenpro: () => switchtab("pro"),
});

function showprobanner(slot: "emoji" | "image" | "ripple" | "preset") {
  notifypro(slot, {
    canTrial: proctrl.getentitlementinfo().trial_started_at === 0,
    onStartTrial: () => void proctrl.runstarttrial(),
    onOpenPro: () => switchtab("pro"),
  });
}

function render() {
  if (!previewcursor) return;
  const seq = ++renderseq;
  const ispro = proctrl.getentitlementinfo().is_pro;
  const showempty = previewcursor.cursor_mode === "image" && !previewcursor.image_file;

  previewel.hidden = showempty;
  previewemptyel.hidden = !showempty;
  previewtagel.hidden = true;
  previewtagel.replaceChildren();
  delete previewtagel.dataset.tone;

  const iscycle = previewcursor.cursor_mode === "emoji" && previewcursor.emoji_style === "cycle";
  hotspotmarkel.hidden = previewcursor.cursor_mode === "shape" || showempty;
  if ((previewcursor.cursor_mode !== "image" || !previewcursor.image_file) && hasmissingimagebanner) {
    clearbanner("image");
    hasmissingimagebanner = false;
  }

  if (!ispro) {
    if (previewcursor.cursor_mode === "image") {
      previewtagel.textContent = t("tag_preview_ring");
      previewtagel.hidden = false;
    } else if (iscycle) {
      previewtagel.textContent = t("tag_preview_emoji");
      previewtagel.hidden = false;
    }
  }

  if (!showempty) {
    void applycursor(previewel, previewcursor, CHARACTERS[previewcharindex].id, () => {
      if (seq !== renderseq || previewcursor.cursor_mode !== "image") return;
      hasmissingimagebanner = true;
      hotspotmarkel.hidden = true;
      previewtagel.dataset.tone = "warning";
      previewtagel.replaceChildren(svgicon("warning"), document.createTextNode(t("tag_fallback_ring")));
      previewtagel.hidden = false;
      notify("image", "warning", t("missing_cursor_title"), t("missing_cursor_desc"));
    });
  }

  formatoutputs(form, previewcursor);

  const trimmedemoji = previewcursor.emoji.trim();
  form.querySelectorAll<HTMLButtonElement>("[data-emoji]").forEach((button) => {
    button.setAttribute("aria-pressed", String(button.dataset.emoji === trimmedemoji));
  });
  renderSafeInlineRichText(emojinoteel, trimmedemoji ? t("emoji_note_default") : t("emoji_note_empty"));

  if (!previewcursor.image_file) {
    renderfilechip(filechipel, {
      filledlabel: t("chip_cursor_filled"),
      emptylabel: t("chip_cursor_empty"),
      filename: "",
    });
  } else {
    const filename = previewcursor.image_file;
    void imageurl(filename).then((url) => {
      if (seq !== renderseq) return;
      renderfilechip(filechipel, {
        filledlabel: t("chip_cursor_filled"),
        emptylabel: t("chip_cursor_empty"),
        filename,
        url,
      });
    });
  }

  updatevisibility();
  startpreviewcycle();
}

// 미리보기 상자 클릭 시 순환 모드일 때 다음 캐릭터 체험
previewboxel.addEventListener("click", () => {
  if (!previewcursor || previewcursor.cursor_mode !== "emoji" || previewcursor.emoji_style !== "cycle") return;
  previewcharindex = (previewcharindex + 1) % CHARACTERS.length;
  void applycursor(previewel, previewcursor, CHARACTERS[previewcharindex].id);
});

async function commitsettings(next: AppSettings, token: number, syncform: boolean): Promise<boolean> {
  try {
    const saved = await savesettings(next);
    savedcursor = saved;
    if (token === latestsavetoken) {
      if (syncform) {
        previewcursor = saved;
        fillform(saved);
        render();
      }
    }
    endsave(token);
    return true;
  } catch (error) {
    const msg = error instanceof Error ? error.message : String(error);
    if (msg.startsWith("PRO_REQUIRED:")) {
      endsave(token);
      if (msg.includes("cycle")) showprobanner("emoji");
      else if (msg.includes("image")) showprobanner("image");
      else showprobanner("ripple");
      return false;
    }
    failsave(token, error);
    return false;
  }
}

function schedulesave(next: AppSettings) {
  window.clearTimeout(savetimer);
  const token = beginsave();
  latestsavetoken = token;
  savetimer = window.setTimeout(() => {
    savetimer = undefined;
    void commitsettings(next, token, false);
  }, 150);
}

async function useimage(data: ArrayBuffer, ext: string): Promise<boolean> {
  const image_file = await savecursorimage(data, ext);
  hasmissingimagebanner = false;
  clearbanner("image");
  window.clearTimeout(savetimer);
  savetimer = undefined;
  const token = beginsave();
  latestsavetoken = token;
  return commitsettings({ ...savedcursor, cursor_mode: "image", image_file }, token, true);
}

form.addEventListener("input", (event) => {
  if (event.target === imageinput || event.target === cutoutinput) return;
  if (!previewcursor || !savedcursor) return;
  const target = event.target as HTMLInputElement;
  if (target.name === "spotlight_shortcut") {
    target.removeAttribute("aria-invalid");
    return;
  }
  // V16: 클릭 물결 버튼 모두 해제 시 왼쪽 버튼 자동 유지
  if (target.name === "ripple_buttons") {
    const checked = form.querySelectorAll<HTMLInputElement>('input[name="ripple_buttons"]:checked');
    if (checked.length === 0) {
      const leftbox = form.querySelector<HTMLInputElement>('input[name="ripple_buttons"][value="left"]');
      if (leftbox) leftbox.checked = true;
    }
  }

  const next = readform(previewcursor);
  previewcursor = next;
  render();

  const ispro = proctrl.getentitlementinfo().is_pro;
  if (!ispro) {
    if (target.name === "emoji_style" && next.emoji_style === "cycle") {
      showprobanner("emoji");
      return;
    }
    if (target.name === "cursor_mode" && next.cursor_mode === "image") {
      showprobanner("image");
      return;
    }
    if (
      (target.name === "ripple_buttons" && target.value !== "left" && target.checked) ||
      target.name === "ripple_right_color" ||
      target.name === "ripple_middle_color"
    ) {
      showprobanner("ripple");
      return;
    }
  }

  // 비Pro 상태에서 미리보기 중인 Pro 필드가 있더라도 Free 필드만 안전 병합해 저장 (V19)
  const tosave: AppSettings = ispro
    ? next
    : {
        ...next,
        cursor_mode: next.cursor_mode === "image" ? savedcursor.cursor_mode : next.cursor_mode,
        emoji_style: next.emoji_style === "cycle" ? savedcursor.emoji_style : next.emoji_style,
        ripple_buttons: savedcursor.ripple_buttons,
        ripple_right_color: savedcursor.ripple_right_color,
        ripple_middle_color: savedcursor.ripple_middle_color,
      };
  schedulesave(tosave);
});

form.addEventListener("change", async (event) => {
  if (!previewcursor || !savedcursor) return;
  const input = event.target as HTMLInputElement;
  if (input.name === "emoji") {
    if (!input.value.trim()) {
      input.value = DEFAULT_EMOJI;
      previewcursor = readform(previewcursor);
      render();
      window.clearTimeout(savetimer);
      savetimer = undefined;
      const token = beginsave();
      latestsavetoken = token;
      await commitsettings(
        {
          ...savedcursor,
          emoji: previewcursor.emoji,
        },
        token,
        false,
      );
    }
    return;
  }
  if (input.name !== "spotlight_shortcut") return;
  window.clearTimeout(savetimer);
  savetimer = undefined;
  const wanted = input.value.trim();
  const token = beginsave();
  latestsavetoken = token;
  const ok = await commitsettings({ ...savedcursor, spotlight_shortcut: wanted }, token, true);
  if (!ok) return;
  if (wanted && wanted !== savedcursor.spotlight_shortcut) {
    input.setAttribute("aria-invalid", "true");
    notify(
      "shortcut",
      "danger",
      t("shortcut_err_title", { wanted }),
      t("shortcut_err_desc", { prev: savedcursor.spotlight_shortcut }),
    );
  } else {
    input.removeAttribute("aria-invalid");
    clearbanner("shortcut");
  }
});

form.querySelectorAll<HTMLButtonElement>("[data-emoji]").forEach((button) => {
  button.addEventListener("click", () => {
    const emojiinput = form.elements.namedItem("emoji") as HTMLInputElement;
    emojiinput.value = button.dataset.emoji ?? "";
    emojiinput.dispatchEvent(new Event("input", { bubbles: true }));
  });
});

async function usepicked(file: File, cutout: boolean) {
  if (!proctrl.getentitlementinfo().is_pro) {
    // 비이미지 모드(shape/emoji)에서 S4 드롭으로 진입한 경우에도 이미지 묶음과 E10 배너가 즉시 보이도록 미리보기 전환 (비저장)
    if (previewcursor && previewcursor.cursor_mode !== "image") {
      previewcursor = { ...previewcursor, cursor_mode: "image" };
      fillform(previewcursor);
      render();
    }
    showprobanner("image");
    return;
  }
  let picked;
  try {
    picked = await readimagefile(file, cutout, "cursor");
  } catch (error) {
    notifyimageerror("image", "cursor", error);
    return;
  }
  if (!picked) return;

  try {
    const saved = await useimage(picked.data, picked.ext);
    if (saved) {
      toast("success", t(cutout ? "s1_cursor_cutout" : "s1_cursor_img"));
    }
  } catch (error) {
    const msg = error instanceof Error ? error.message : String(error);
    if (msg.startsWith("PRO_REQUIRED:")) {
      showprobanner("image");
      return;
    }
    notifyimageerror("image", "cursor", error);
  }
}

const uploadimage = (file: File) => usepicked(file, false);
const cutoutimage = (file: File) => usepicked(file, true);

imagepickbtn.addEventListener("click", () => {
  if (!proctrl.getentitlementinfo().is_pro) {
    showprobanner("image");
    return;
  }
  imageinput.click();
});
cutoutpickbtn.addEventListener("click", () => {
  if (!proctrl.getentitlementinfo().is_pro) {
    showprobanner("image");
    return;
  }
  cutoutinput.click();
});

imageinput.addEventListener("change", async () => {
  const file = imageinput.files?.[0];
  if (file) await uploadimage(file);
  imageinput.value = "";
});

cutoutinput.addEventListener("change", async () => {
  const file = cutoutinput.files?.[0];
  if (file) await cutoutimage(file);
  cutoutinput.value = "";
});

initpreset({
  ispro: () => proctrl.getentitlementinfo().is_pro,
  onprorequired: () => showprobanner("preset"),
  onimported: (settings) => {
    savedcursor = settings;
    previewcursor = settings;
    fillform(settings);
    render();
  },
});

initdropzone({
  gettab: () => (activetab === "ai" ? "pro" : activetab),
  cursor: { use: uploadimage, cutout: cutoutimage },
  pet: petctrl.drop,
});

document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((tabbutton) => {
  tabbutton.addEventListener("click", () => {
    const raw = tabbutton.dataset.tab;
    const tab: TabName =
      raw === "pet" ? "pet" : raw === "ai" ? "ai" : raw === "pro" ? "pro" : "cursor";
    switchtab(tab);
  });
});

document.querySelectorAll<HTMLElement>("[data-goto-pro]").forEach((el) => {
  el.addEventListener("click", () => switchtab("pro"));
});

document.querySelectorAll("[data-close-firstrun]").forEach((btn) => {
  btn.addEventListener("click", () => {
    firstrunbannerel.hidden = true;
  });
});
void listen("settings-hidden", () => {
  firstrunbannerel.hidden = true;
});
void listen<{ tab?: TabName }>("settings-switch-tab", (event) => {
  const next = event.payload?.tab;
  if (next === "cursor" || next === "pet" || next === "ai" || next === "pro") {
    switchtab(next);
  }
});

rendershapecards();
initfeedback();

void takefirstrunbanner().then((show) => {
  if (show) firstrunbannerel.hidden = false;
});

void getsettings().then((settings) => {
  savedcursor = settings;
  previewcursor = settings;
  fillform(settings);
  render();
});
