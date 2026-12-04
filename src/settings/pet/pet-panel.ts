import { listen } from "@tauri-apps/api/event";
import { imageurl } from "../../shared/cursor";
import {
  beginsave,
  clearbanner,
  endsave,
  failsave,
  notify,
  notifyimageerror,
  renderfilechip,
  svgicon,
  toast,
} from "../../shared/feedback";
import { applypetmarkup, renderpet } from "../../shared/pet";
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

/** 펫 종류 선택지 (Rust settings::PET_KINDS와 동일) */
const PET_KINDS: { id: PetSettings["pet_kind"]; name: string }[] = [
  { id: "cat", name: "고양이" },
  { id: "dog", name: "강아지" },
  { id: "rabbit", name: "토끼" },
  { id: "bear", name: "곰" },
  { id: "fox", name: "여우" },
  { id: "panda", name: "판다" },
  { id: "image", name: "내 이미지" },
];
const SAVE_DELAY_MS = 150; // 슬라이더 드래그 중 과도한 저장 방지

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
let pet: PetSettings | undefined;
let savetimer: number | undefined;
let wasemptypetimage = false;
let missingpetimage = false;
let hasmissingpetbanner = false;
let renderseq = 0;

/** 폼에서 key에 해당하는 입력 요소 */
function petfield(key: string) {
  return petform.elements.namedItem(key) as HTMLInputElement | RadioNodeList | null;
}

/** 펫 설정값을 폼에 채운다. (bool은 체크박스, 나머지는 값) */
function fillpetform(settings: PetSettings) {
  for (const [key, value] of Object.entries(settings)) {
    const field = petfield(key);
    if (!field) continue;
    if (typeof value === "boolean") (field as HTMLInputElement).checked = value;
    else field.value = String(value);
  }
}

/** 폼 입력값을 현재값의 타입(bool·숫자·문자열)에 맞춰 읽는다. (폼에 없는 항목은 현재값 유지) */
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

/** 펫 미리보기 상태 꼬리표 갱신 (사라진 이미지 경고 > 꺼짐·빈 내 이미지 합침 표기) */
function updatepreviewtag(settings: PetSettings) {
  if (missingpetimage && settings.pet_kind === "image" && settings.pet_image_file) {
    petpreviewtagel.dataset.tone = "warning";
    const text = settings.pet_enabled ? "고양이로 대체 중" : "펫 꺼짐 · 고양이로 대체 중";
    petpreviewtagel.replaceChildren(svgicon("warning"), document.createTextNode(text));
    petpreviewtagel.hidden = false;
    return;
  }
  delete petpreviewtagel.dataset.tone;
  const emptyimage = settings.pet_kind === "image" && !settings.pet_image_file;
  if (!settings.pet_enabled && emptyimage) {
    petpreviewtagel.textContent = "펫 꺼짐 · 이미지를 올리기 전까지 고양이";
    petpreviewtagel.hidden = false;
  } else if (!settings.pet_enabled) {
    petpreviewtagel.textContent = "펫 꺼짐 · 화면에 보이지 않음";
    petpreviewtagel.hidden = false;
  } else if (emptyimage) {
    petpreviewtagel.textContent = "이미지를 올리기 전까지 고양이";
    petpreviewtagel.hidden = false;
  } else {
    petpreviewtagel.hidden = true;
    petpreviewtagel.textContent = "";
  }
}

/** 종류 썸네일 마크업 (동물은 현재 털 색, 내 이미지는 올린 파일, 없으면 ＋) */
function buildthumb(
  kind: PetSettings["pet_kind"],
  settings: PetSettings,
  imageurlstr: string,
): { empty: boolean; html: string } {
  if (kind !== "image") {
    return { empty: false, html: renderpet(kind as PetKind, settings.pet_color) };
  }
  if (!settings.pet_image_file || !imageurlstr) {
    return { empty: true, html: "＋" };
  }
  return { empty: false, html: `<img src="${imageurlstr}" alt="" draggable="false" />` };
}

/** 미리보기, 종류 썸네일, 파일 칩, 슬라이더 값 표시, 종류별 항목 표시 여부를 갱신한다. */
async function renderpetpanel(settings: PetSettings) {
  const seq = ++renderseq;
  // 종류에 따라 이미지 선택(내 이미지일 때) / 털 색상(동물일 때) 항목만 표시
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
  updatepreviewtag(settings);

  // 내 이미지를 골랐지만 올린 이미지가 없을 때 안내 배너(E7) 표시 (다른 종류로 바꾸면 자동 닫힘)
  const isemptypetimage = settings.pet_kind === "image" && !settings.pet_image_file;
  if (isemptypetimage && !wasemptypetimage) {
    notify(
      "pet",
      "info",
      "아직 올린 이미지가 없습니다.",
      "이미지를 올리기 전까지는 고양이로 표시합니다. 아래에서 이미지를 고르거나 사진 누끼를 따 보세요.",
    );
  } else if (!isemptypetimage && wasemptypetimage) {
    clearbanner("pet");
  }
  wasemptypetimage = isemptypetimage;

  const petimgurl = settings.pet_image_file ? await imageurl(settings.pet_image_file) : "";
  if (seq !== renderseq) return;

  renderfilechip(petfilechipel, {
    filledlabel: "현재 펫 이미지",
    emptylabel: "아직 올린 이미지가 없습니다",
    filename: settings.pet_image_file,
    url: petimgurl,
  });

  await applypetmarkup(petpreviewel, settings, () => {
    if (seq !== renderseq || settings.pet_kind !== "image") return;
    missingpetimage = true;
    hasmissingpetbanner = true;
    updatepreviewtag(settings);
    notify(
      "pet",
      "warning",
      "저장된 펫 이미지를 찾을 수 없습니다.",
      "고양이로 표시하고 있습니다. 이미지를 다시 올려 주세요.",
    );
  });
  if (seq !== renderseq) return;

  for (const thumbel of kindgridel.querySelectorAll<HTMLElement>("[data-pet-thumb]")) {
    const thumb = buildthumb(thumbel.dataset.petThumb as PetSettings["pet_kind"], settings, petimgurl);
    thumbel.classList.toggle("is-empty", thumb.empty);
    thumbel.innerHTML = thumb.html;
    const thumbimg = thumbel.querySelector("img");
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

/** 펫 설정을 저장하고 저장 표시·오류 토스트(E9)를 갱신한다. */
async function commitpetsettings(next: PetSettings, token: number): Promise<boolean> {
  try {
    const saved = await savepetsettings(next);
    endsave(token);
    if (savetimer === undefined) applypetsettings(saved);
    return true;
  } catch (error) {
    failsave(token, error);
    return false;
  }
}

/** 저장 결과나 트레이 변경을 화면에 반영한다. */
function applypetsettings(settings: PetSettings) {
  pet = settings;
  fillpetform(settings);
  void renderpetpanel(settings);
}

/** 이미지 파일을 읽어(필요 시 누끼) 펫 이미지로 저장하고 내 이미지 펫으로 전환한다. */
async function usepetimage(file: File, cutout: boolean) {
  let picked;
  try {
    picked = await readimagefile(file, cutout, "펫 이미지");
  } catch (error) {
    notifyimageerror("pet", "펫", error);
    return;
  }
  if (!picked || !pet) return;

  let pet_image_file: string;
  try {
    pet_image_file = await savepetimage(picked.data, picked.ext);
  } catch (error) {
    notifyimageerror("pet", "펫", error);
    return;
  }

  clearbanner("pet");
  wasemptypetimage = false;
  missingpetimage = false;
  hasmissingpetbanner = false;
  window.clearTimeout(savetimer);
  savetimer = undefined;
  const token = beginsave();
  if (await commitpetsettings({ ...pet, pet_kind: "image", pet_image_file }, token)) {
    toast("success", cutout ? "누끼 이미지를 펫으로 적용했습니다." : "이미지를 펫으로 적용했습니다.");
  }
}

/** 파일 입력에서 고른 이미지를 펫 이미지로 사용하고 입력값을 비운다. */
function bindimageinput(input: HTMLInputElement, cutout: boolean) {
  input.addEventListener("change", async () => {
    const file = input.files?.[0];
    if (file) await usepetimage(file, cutout);
    input.value = "";
  });
}

/** 펫 탭을 초기화하고 드롭존 연결용 이미지 핸들러를 반환한다. */
export function initpetpanel(): TabDropHandlers {
  // 종류 선택 카드 7종 (48px 한 줄)
  kindgridel.innerHTML = PET_KINDS.map(
    ({ id, name }) =>
      `<label class="option-card" title="${name}"><input type="radio" name="pet_kind" value="${id}" /><span class="thumb" data-pet-thumb="${id}"></span>${name}</label>`,
  ).join("");

  petform.addEventListener("input", (event) => {
    // 파일 선택은 change 이벤트에서 별도 처리
    if (event.target === imageinput || event.target === cutoutinput) return;
    if (!pet) return;
    pet = readpetform(pet);
    // 다른 캐릭터(동물)를 고르면 이전 이미지 오류·안내 배너를 닫음
    if (pet.pet_kind !== "image") clearbanner("pet");
    void renderpetpanel(pet);
    window.clearTimeout(savetimer);
    const next = pet;
    const token = beginsave();
    savetimer = window.setTimeout(() => {
      savetimer = undefined;
      void commitpetsettings(next, token);
    }, SAVE_DELAY_MS);
  });

  imagepickbtn.addEventListener("click", () => imageinput.click());
  cutoutpickbtn.addEventListener("click", () => cutoutinput.click());
  bindimageinput(imageinput, false);
  bindimageinput(cutoutinput, true);

  // 미리보기 동작 버튼 (미리보기 전용, 저장 상태는 바꾸지 않음)
  const statebuttons = document.querySelectorAll<HTMLButtonElement>("[data-pet-state]");
  statebuttons.forEach((button) => {
    button.addEventListener("click", () => {
      petpreviewel.dataset.state = button.dataset.petState;
      statebuttons.forEach((btn) => btn.setAttribute("aria-pressed", String(btn === button)));
    });
  });

  getpetsettings().then(applypetsettings);
  // 트레이 "펫 보이기" 등 외부 변경 반영 (입력 직후 저장 대기 중이면 덮어쓰지 않음)
  listen<PetSettings>("pet-settings-changed", (event) => {
    if (savetimer === undefined) applypetsettings(event.payload);
  });

  return {
    use: (file: File) => usepetimage(file, false),
    cutout: (file: File) => usepetimage(file, true),
  };
}
