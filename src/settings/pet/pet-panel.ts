import { listen } from "@tauri-apps/api/event";
import { imageurl } from "../../shared/cursor";
import { renderpet, renderpetsettings } from "../../shared/pet";
import {
  getpetsettings,
  savepetimage,
  savepetsettings,
  type PetKind,
  type PetSettings,
} from "../../shared/settings";
import { readimagefile } from "../imagefile";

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
const petpreviewel = document.getElementById("pet-preview") as HTMLElement;
const kindgridel = document.getElementById("pet-kind-grid") as HTMLElement;
const imageinput = document.getElementById("pet-image-input") as HTMLInputElement;
const cutoutinput = document.getElementById("pet-cutout-input") as HTMLInputElement;
let pet: PetSettings | undefined;
let savetimer: number | undefined;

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

/** 종류 썸네일 마크업 (동물은 현재 털 색, 내 이미지는 올린 파일, 없으면 ＋) */
async function renderthumb(kind: PetSettings["pet_kind"], settings: PetSettings): Promise<string> {
  if (kind !== "image") return renderpet(kind as PetKind, settings.pet_color);
  if (!settings.pet_image_file) return `<b class="pet-thumb-empty">＋</b>`;
  return `<img src="${await imageurl(settings.pet_image_file)}" alt="" draggable="false" />`;
}

/** 미리보기, 종류 썸네일, 슬라이더 값 표시, 종류별 항목 표시 여부를 갱신한다. */
async function renderpetpanel(settings: PetSettings) {
  // 종류에 따라 이미지 선택(내 이미지일 때) / 털 색상(동물일 때) 항목만 표시
  petform.querySelectorAll<HTMLElement>("[data-pet-kind]").forEach((el) => {
    el.hidden = el.dataset.petKind !== settings.pet_kind;
  });
  petform.querySelectorAll<HTMLElement>("[data-pet-kind-not]").forEach((el) => {
    el.hidden = el.dataset.petKindNot === settings.pet_kind;
  });
  petform.querySelectorAll<HTMLOutputElement>("output[data-for]").forEach((outputel) => {
    outputel.textContent = String(settings[outputel.dataset.for as keyof PetSettings]);
  });
  petpreviewel.innerHTML = await renderpetsettings(settings);
  for (const thumbel of kindgridel.querySelectorAll<HTMLElement>("[data-pet-thumb]")) {
    thumbel.innerHTML = await renderthumb(thumbel.dataset.petThumb as PetSettings["pet_kind"], settings);
  }
}

/** 저장 결과나 트레이 변경을 화면에 반영한다. */
function applypetsettings(settings: PetSettings) {
  pet = settings;
  fillpetform(settings);
  renderpetpanel(settings);
}

/** 이미지 파일을 읽어(필요 시 누끼) 펫 이미지로 저장하고 내 이미지 펫으로 전환한다. */
async function usepetimage(file: File, cutout: boolean) {
  try {
    const picked = await readimagefile(file, cutout);
    if (!picked || !pet) return;
    const pet_image_file = await savepetimage(picked.data, picked.ext);
    window.clearTimeout(savetimer);
    savetimer = undefined;
    applypetsettings(await savepetsettings({ ...pet, pet_kind: "image", pet_image_file }));
  } catch (error) {
    window.alert(String(error));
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

/** 펫 탭을 초기화한다. */
export function initpetpanel() {
  // 종류 선택 카드 (전신 썸네일)
  kindgridel.innerHTML = PET_KINDS.map(
    ({ id, name }) =>
      `<label title="${name}"><input type="radio" name="pet_kind" value="${id}" /><span data-pet-thumb="${id}"></span>${name}</label>`,
  ).join("");

  petform.addEventListener("input", (event) => {
    // 파일 선택은 change 이벤트에서 별도 처리
    if (event.target === imageinput || event.target === cutoutinput) return;
    if (!pet) return;
    pet = readpetform(pet);
    renderpetpanel(pet);
    window.clearTimeout(savetimer);
    const next = pet;
    savetimer = window.setTimeout(() => {
      savetimer = undefined;
      savepetsettings(next).catch((error) => window.alert(String(error)));
    }, SAVE_DELAY_MS);
  });

  bindimageinput(imageinput, false);
  bindimageinput(cutoutinput, true);

  // 미리보기 동작 버튼
  document.querySelectorAll<HTMLButtonElement>("[data-pet-state]").forEach((button) => {
    button.addEventListener("click", () => {
      petpreviewel.dataset.state = button.dataset.petState;
    });
  });

  getpetsettings().then(applypetsettings);
  // 트레이 "펫 보이기" 등 외부 변경 반영 (입력 직후 저장 대기 중이면 덮어쓰지 않음)
  listen<PetSettings>("pet-settings-changed", (event) => {
    if (savetimer === undefined) applypetsettings(event.payload);
  });
}
