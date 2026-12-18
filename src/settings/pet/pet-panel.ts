import { listen } from "@tauri-apps/api/event";
import { imageurl } from "../../shared/cursor";
import {
  beginsave,
  clearbanner,
  endsave,
  failsave,
  notify,
  notifyimageerror,
  notifypro,
  renderfilechip,
  svgicon,
  toast,
} from "../../shared/feedback";
import { t, type I18nKey } from "../../shared/i18n";
import { applypetmarkup, renderpet } from "../../shared/pet";
import { replaceWithSvg } from "../../shared/safe-dom";
import {
  formatoutputs,
  getpetsettings,
  savepetimage,
  savepetsettings,
  type PetKind,
  type PetSettings,
} from "../../shared/settings";
import { readimagefile } from "../imagefile";
import type { TabDropHandlers } from "../dropzone/dropzone";

const PET_KINDS: { id: PetSettings["pet_kind"]; key: I18nKey; pro: boolean }[] = [
  { id: "cat", key: "pet_cat", pro: false },
  { id: "dog", key: "pet_dog", pro: true },
  { id: "rabbit", key: "pet_rabbit", pro: true },
  { id: "bear", key: "pet_bear", pro: true },
  { id: "fox", key: "pet_fox", pro: true },
  { id: "panda", key: "pet_panda", pro: true },
  { id: "image", key: "pet_image", pro: true },
];
const SAVE_DELAY_MS = 150;

export interface PetPanelInitOptions {
  ispro: () => boolean;
  cantrial: () => boolean;
  onstarttrial: () => void;
  onopenpro: () => void;
}

export interface PetPanelController {
  drop: TabDropHandlers;
  rerender: () => void;
}

const petform = document.getElementById("pet-form") as HTMLFormElement;
const petstageel = document.getElementById("pet-stage") as HTMLElement;
const petpreviewel = document.getElementById("pet-preview") as HTMLElement;
const petpreviewtagel = document.getElementById("pet-preview-tag") as HTMLElement;
const petfilechipel = document.getElementById("pet-file-chip") as HTMLElement;
const kindgridel = document.getElementById("pet-kind-grid") as HTMLElement;
const imageinput = document.getElementById("pet-image-input") as HTMLInputElement;
const cutoutinput = document.getElementById("pet-cutout-input") as HTMLInputElement;
const imagepickbtn = document.getElementById("pet-image-pick-btn") as HTMLButtonElement;
const cutoutpickbtn = document.getElementById("pet-cutout-pick-btn") as HTMLButtonElement;

let savedpet: PetSettings | undefined;
let previewpet: PetSettings | undefined;
let savetimer: number | undefined;
let wasemptypetimage = false;
let missingpetimage = false;
let hasmissingpetbanner = false;
let renderseq = 0;

function petfield(key: string) {
  return petform.elements.namedItem(key) as HTMLInputElement | RadioNodeList | null;
}

function fillpetform(settings: PetSettings) {
  for (const [key, value] of Object.entries(settings)) {
    const field = petfield(key);
    if (!field) continue;
    if (typeof value === "boolean") (field as HTMLInputElement).checked = value;
    else field.value = String(value);
  }
}

function readpetform(base: PetSettings): PetSettings {
  const result: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(base)) {
    const field = petfield(key);
    if (!field) result[key] = value;
    else if (typeof value === "boolean") result[key] = (field as HTMLInputElement).checked;
    else if (typeof value === "number") result[key] = Number(field.value);
    else result[key] = field.value;
  }
  return result as unknown as PetSettings;
}

/** 펫 설정값이 비Pro 상태에서 Pro 전용(고양이·기본색 외)인지 판별 */
function ispropet(settings: PetSettings): boolean {
  return settings.pet_kind !== "cat" || settings.pet_color.toLowerCase() !== "#f4a259";
}

/** 펫 미리보기 상태 꼬리표 갱신 (사라진 이미지 경고 > 비Pro 미리보기 전용 > 꺼짐·빈 내 이미지 합침 표기) */
function updatepreviewtag(settings: PetSettings, ispro: boolean) {
  if (missingpetimage && settings.pet_kind === "image" && settings.pet_image_file) {
    petpreviewtagel.dataset.tone = "warning";
    const key: I18nKey = settings.pet_enabled ? "pet_tag_missing" : "pet_tag_off_missing";
    petpreviewtagel.replaceChildren(svgicon("warning"), document.createTextNode(t(key)));
    petpreviewtagel.hidden = false;
    return;
  }
  delete petpreviewtagel.dataset.tone;

  if (!ispro && ispropet(settings)) {
    const key: I18nKey = settings.pet_enabled ? "pet_tag_preview_pro" : "pet_tag_off_preview_pro";
    petpreviewtagel.textContent = t(key);
    petpreviewtagel.hidden = false;
    return;
  }

  const emptyimage = settings.pet_kind === "image" && !settings.pet_image_file;
  if (!settings.pet_enabled && emptyimage) {
    petpreviewtagel.textContent = t("pet_tag_off_empty");
    petpreviewtagel.hidden = false;
  } else if (!settings.pet_enabled) {
    petpreviewtagel.textContent = t("pet_tag_off");
    petpreviewtagel.hidden = false;
  } else if (emptyimage) {
    petpreviewtagel.textContent = t("pet_tag_empty");
    petpreviewtagel.hidden = false;
  } else {
    petpreviewtagel.hidden = true;
    petpreviewtagel.textContent = "";
  }
}

function applythumb(
  thumbel: HTMLElement,
  kind: PetSettings["pet_kind"],
  settings: PetSettings,
  imageurlstr: string,
): HTMLImageElement | null {
  if (kind !== "image") {
    thumbel.classList.remove("is-empty");
    replaceWithSvg(thumbel, renderpet(kind as PetKind, settings.pet_color, settings.pet_accessory));
    return null;
  }
  if (!settings.pet_image_file || !imageurlstr) {
    thumbel.classList.add("is-empty");
    thumbel.replaceChildren(document.createTextNode("＋"));
    return null;
  }
  thumbel.classList.remove("is-empty");
  const img = document.createElement("img");
  img.src = imageurlstr;
  img.alt = "";
  img.draggable = false;
  thumbel.replaceChildren(img);
  return img;
}

/** 펫 탭 초기화 및 다국어·엔타이틀먼트 연동 */
export function initpetpanel(opts: PetPanelInitOptions): PetPanelController {
  function showprobanner() {
    notifypro("pet", {
      canTrial: opts.cantrial(),
      onStartTrial: opts.onstarttrial,
      onOpenPro: opts.onopenpro,
    });
  }

  function renderkindcards() {
    const frag = document.createDocumentFragment();
    for (const { id, key, pro } of PET_KINDS) {
      const name = t(key);
      const label = document.createElement("label");
      label.className = "option-card";
      label.title = name;
      if (pro) {
        const badge = document.createElement("span");
        badge.className = "pro-badge card-pro-badge";
        badge.textContent = t("pro_badge");
        label.append(badge);
      }
      const input = document.createElement("input");
      input.type = "radio";
      input.name = "pet_kind";
      input.value = id;
      const thumb = document.createElement("span");
      thumb.className = "thumb";
      thumb.dataset.petThumb = id;
      const span = document.createElement("span");
      span.textContent = name;
      label.append(input, thumb, span);
      frag.append(label);
    }
    kindgridel.replaceChildren(frag);
    if (previewpet) fillpetform(previewpet);
  }

  async function renderpetpanel(settings: PetSettings) {
    const seq = ++renderseq;
    const ispro = opts.ispro();
    petform.querySelectorAll<HTMLElement>("[data-pet-kind]").forEach((el) => {
      el.hidden = el.dataset.petKind !== settings.pet_kind;
    });
    petform.querySelectorAll<HTMLElement>("[data-pet-kind-not]").forEach((el) => {
      el.hidden = el.dataset.petKindNot === settings.pet_kind;
    });
    formatoutputs(petform, settings);

    petstageel.toggleAttribute("data-off", !settings.pet_enabled);
    const previewside = Math.round(settings.pet_size * 1.25);
    petpreviewel.style.width = `${previewside}px`;
    petpreviewel.style.height = `${previewside}px`;
    missingpetimage = false;
    if ((settings.pet_kind !== "image" || !settings.pet_image_file) && hasmissingpetbanner) {
      clearbanner("pet");
      hasmissingpetbanner = false;
    }
    updatepreviewtag(settings, ispro);

    const isemptypetimage = settings.pet_kind === "image" && !settings.pet_image_file;
    if (ispro) {
      if (isemptypetimage && !wasemptypetimage) {
        notify("pet", "info", t("empty_pet_title"), t("empty_pet_desc"));
      } else if (!isemptypetimage && wasemptypetimage) {
        clearbanner("pet");
      }
    }
    wasemptypetimage = isemptypetimage;

    const petimgurl = settings.pet_image_file ? await imageurl(settings.pet_image_file) : "";
    if (seq !== renderseq) return;

    renderfilechip(petfilechipel, {
      filledlabel: t("chip_pet_filled"),
      emptylabel: t("chip_pet_empty"),
      filename: settings.pet_image_file,
      url: petimgurl,
    });

    await applypetmarkup(
      petpreviewel,
      settings,
      () => {
        if (seq !== renderseq || settings.pet_kind !== "image") return;
        missingpetimage = true;
        hasmissingpetbanner = true;
        updatepreviewtag(settings, ispro);
        notify("pet", "warning", t("missing_pet_title"), t("missing_pet_desc"));
      },
      settings.pet_accessory,
    );
    if (seq !== renderseq) return;

    for (const thumbel of kindgridel.querySelectorAll<HTMLElement>("[data-pet-thumb]")) {
      const thumbimg = applythumb(thumbel, thumbel.dataset.petThumb as PetSettings["pet_kind"], settings, petimgurl);
      thumbimg?.addEventListener(
        "error",
        () => {
          if (seq !== renderseq) return;
          thumbel.classList.add("is-empty");
          thumbel.textContent = "＋";
        },
        { once: true },
      );
    }
  }

  async function commitpetsettings(next: PetSettings, token: number, syncform: boolean): Promise<boolean> {
    try {
      const saved = await savepetsettings(next);
      savedpet = saved;
      endsave(token);
      if (savetimer === undefined && syncform) {
        previewpet = saved;
        fillpetform(saved);
        void renderpetpanel(saved);
      }
      return true;
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      if (msg.startsWith("PRO_REQUIRED:")) {
        endsave(token);
        showprobanner();
        return false;
      }
      failsave(token, error);
      return false;
    }
  }

  function applypetsettings(settings: PetSettings) {
    savedpet = settings;
    previewpet = settings;
    fillpetform(settings);
    void renderpetpanel(settings);
  }

  async function usepetimage(file: File, cutout: boolean) {
    if (!opts.ispro()) {
      showprobanner();
      return;
    }
    let picked;
    try {
      picked = await readimagefile(file, cutout, "pet");
    } catch (error) {
      notifyimageerror("pet", "pet", error);
      return;
    }
    if (!picked || !savedpet) return;

    let pet_image_file: string;
    try {
      pet_image_file = await savepetimage(picked.data, picked.ext);
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      if (msg.startsWith("PRO_REQUIRED:")) {
        showprobanner();
        return;
      }
      notifyimageerror("pet", "pet", error);
      return;
    }

    clearbanner("pet");
    wasemptypetimage = false;
    missingpetimage = false;
    hasmissingpetbanner = false;
    window.clearTimeout(savetimer);
    savetimer = undefined;
    const token = beginsave();
    if (await commitpetsettings({ ...savedpet, pet_kind: "image", pet_image_file }, token, true)) {
      toast("success", t(cutout ? "s1_pet_cutout" : "s1_pet_img"));
    }
  }

  function bindimageinput(input: HTMLInputElement, cutout: boolean) {
    input.addEventListener("change", async () => {
      const file = input.files?.[0];
      if (file) await usepetimage(file, cutout);
      input.value = "";
    });
  }

  renderkindcards();

  petform.addEventListener("input", (event) => {
    if (event.target === imageinput || event.target === cutoutinput) return;
    if (!previewpet || !savedpet) return;
    const target = event.target as HTMLInputElement;
    const nextpreview = readpetform(previewpet);
    previewpet = nextpreview;
    void renderpetpanel(previewpet);

    const ispro = opts.ispro();
    const touchedpro =
      target.name === "pet_kind" ? nextpreview.pet_kind !== "cat" : target.name === "pet_color";

    if (!ispro && touchedpro) {
      // 비Pro: 왼쪽 미리보기는 허용하되 저장하지 않고 E10 안내 (V19)
      showprobanner();
      return;
    }
    if (ispro && nextpreview.pet_kind !== "image") {
      clearbanner("pet");
    }

    // 비Pro가 Pro 항목을 미리보는 중 Free 항목(크기·속도·켜기 등)을 바꾸면 저장본과 병합해 안전 저장
    const tosave: PetSettings = ispro
      ? nextpreview
      : {
          ...nextpreview,
          pet_kind: nextpreview.pet_kind === "cat" ? "cat" : savedpet.pet_kind,
          pet_color:
            nextpreview.pet_color.toLowerCase() === "#f4a259"
              ? nextpreview.pet_color
              : savedpet.pet_color,
        };
    window.clearTimeout(savetimer);
    const token = beginsave();
    savetimer = window.setTimeout(() => {
      savetimer = undefined;
      void commitpetsettings(tosave, token, false);
    }, SAVE_DELAY_MS);
  });

  imagepickbtn.addEventListener("click", () => {
    if (!opts.ispro()) {
      showprobanner();
      return;
    }
    imageinput.click();
  });
  cutoutpickbtn.addEventListener("click", () => {
    if (!opts.ispro()) {
      showprobanner();
      return;
    }
    cutoutinput.click();
  });
  bindimageinput(imageinput, false);
  bindimageinput(cutoutinput, true);

  const statebuttons = document.querySelectorAll<HTMLButtonElement>("[data-pet-state]");
  statebuttons.forEach((button) => {
    button.addEventListener("click", () => {
      petpreviewel.dataset.state = button.dataset.petState;
      statebuttons.forEach((btn) => btn.setAttribute("aria-pressed", String(btn === button)));
    });
  });

  void getpetsettings().then(applypetsettings);
  void listen<PetSettings>("pet-settings-changed", (event) => {
    if (savetimer === undefined) applypetsettings(event.payload);
  });

  return {
    drop: {
      use: (file: File) => usepetimage(file, false),
      cutout: (file: File) => usepetimage(file, true),
    },
    rerender: () => {
      renderkindcards();
      if (previewpet) void renderpetpanel(previewpet);
    },
  };
}
