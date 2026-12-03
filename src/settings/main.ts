import { CHARACTERS, characterurl, iscycling, nextcharacter } from "../shared/characters";
import { applycursor } from "../shared/cursor";
import { listen } from "@tauri-apps/api/event";
import { getappicon, getsettings, savecursorimage, savesettings, setappicon, type AppIcon, type AppSettings } from "../shared/settings";
import iconn2 from "../../src-tauri/icons/variants/n2-app128.png";
import iconn2a from "../../src-tauri/icons/variants/n2a-app128.png";
import iconn2b from "../../src-tauri/icons/variants/n2b-app128.png";
import iconn2c from "../../src-tauri/icons/variants/n2c-app128.png";
import { readimagefile } from "./imagefile";
import { initdropzone } from "./dropzone/dropzone";
import { initpetpanel } from "./pet/pet-panel";
import { initpreset } from "./preset";

const form = document.getElementById("settings-form") as HTMLFormElement;
const appform = document.getElementById("app-form") as HTMLFormElement;
const previewel = document.getElementById("preview") as HTMLElement;
const imageinput = document.getElementById("image-input") as HTMLInputElement;
const cutoutinput = document.getElementById("cutout-input") as HTMLInputElement;
const imagenameel = document.getElementById("image-name") as HTMLElement;
const charactergridel = document.getElementById("character-grid") as HTMLElement;
const icongridel = document.getElementById("icon-grid") as HTMLElement;
// 앱 아이콘 목록 (Rust app_icon::ICONS와 동일 순서)
const APP_ICONS: { id: AppIcon; name: string; url: string }[] = [
  { id: "n2", name: "뒤돌아보는 누룽이", url: iconn2 },
  { id: "n2a", name: "헤헤 누룽이", url: iconn2a },
  { id: "n2b", name: "붕붕 꼬리", url: iconn2b },
  { id: "n2c", name: "옷 입은 누룽이", url: iconn2c },
];
const PREVIEW_CYCLE_MS = 1200; // 미리보기 캐릭터 교체 주기
let current: AppSettings;
let savetimer: number | undefined;
let previewindex = 0;

/** 설정값을 폼 입력에 채운다. */
function fillform(settings: AppSettings) {
  for (const [key, value] of Object.entries(settings)) {
    const field = form.elements.namedItem(key) as HTMLInputElement | RadioNodeList | null;
    if (field) field.value = String(value);
  }
}

/** 폼 입력값을 설정값으로 읽는다. (숫자 항목은 숫자로 변환, 폼에 없는 항목은 현재값 유지) */
function readform(): AppSettings {
  const data = new FormData(form);
  const result: Record<string, string | number> = {};
  for (const [key, value] of Object.entries(current)) {
    const raw = String(data.get(key) ?? value);
    result[key] = typeof value === "number" ? Number(raw) : raw;
  }
  return result as unknown as AppSettings;
}

/** 현재 표시 방식에 해당하는 항목만 보이게 한다. (data-mode는 공백 구분 목록) */
function updatevisibility() {
  form.querySelectorAll<HTMLElement>("[data-mode]").forEach((el) => {
    el.hidden = !(el.dataset.mode ?? "").split(" ").includes(current.cursor_mode);
  });
  // 이모지 고정/순환에 해당하는 항목만 표시
  form.querySelectorAll<HTMLElement>("[data-emoji-style]").forEach((el) => {
    el.hidden = el.dataset.emojiStyle !== current.emoji_style;
  });
  // 교체 간격은 흔드는 동안 계속 교체일 때만 표시
  form.querySelectorAll<HTMLElement>("[data-cycle]").forEach((el) => {
    el.hidden = el.dataset.cycle !== current.character_cycle;
  });
}

/** 미리보기, 슬라이더 값 표시, 항목 표시 여부를 갱신한다. */
function render() {
  applycursor(previewel, current, CHARACTERS[previewindex].id);
  form.querySelectorAll<HTMLOutputElement>("output[data-for]").forEach((outputel) => {
    outputel.textContent = String(current[outputel.dataset.for as keyof AppSettings]);
  });
  imagenameel.textContent = current.image_file
    ? "업로드한 이미지를 사용 중입니다."
    : "선택된 이미지가 없습니다.";
  updatevisibility();
}

/** 입력이 멈춘 뒤 저장 (슬라이더 드래그 중 과도한 저장 방지) */
function schedulesave() {
  window.clearTimeout(savetimer);
  savetimer = window.setTimeout(() => savesettings(current), 150);
}

/** 이미지 바이트를 커서 이미지로 저장하고 이미지 모드로 전환 (업로드·누끼 공통) */
async function useimage(data: ArrayBuffer, ext: string) {
  const image_file = await savecursorimage(data, ext);
  window.clearTimeout(savetimer);
  current = await savesettings({ ...current, cursor_mode: "image", image_file });
  fillform(current);
  render();
}

form.addEventListener("input", (event) => {
  // 파일 선택은 change 이벤트에서 별도 처리
  if (event.target === imageinput || event.target === cutoutinput) return;
  // 단축키는 입력 도중 등록되지 않도록 입력을 마친 뒤(change) 저장
  if ((event.target as HTMLInputElement).name === "spotlight_shortcut") return;
  current = readform();
  render();
  schedulesave();
});

// 단축키 입력을 마치면 즉시 저장 (등록 실패 시 Rust가 이전 단축키로 되돌림)
form.addEventListener("change", async (event) => {
  const input = event.target as HTMLInputElement;
  if (input.name !== "spotlight_shortcut") return;
  window.clearTimeout(savetimer);
  const wanted = input.value.trim();
  current = await savesettings(readform());
  fillform(current);
  render();
  if (wanted && wanted !== current.spotlight_shortcut) {
    window.alert(`"${wanted}" 단축키를 등록할 수 없어 ${current.spotlight_shortcut}을(를) 유지합니다.`);
  }
});

// 이모지 프리셋 클릭 시 입력값 교체
form.querySelectorAll<HTMLButtonElement>("[data-emoji]").forEach((button) => {
  button.addEventListener("click", () => {
    const emojiinput = form.elements.namedItem("emoji") as HTMLInputElement;
    emojiinput.value = button.dataset.emoji ?? "";
    emojiinput.dispatchEvent(new Event("input", { bubbles: true }));
  });
});

/** 이미지 파일을 읽어(필요 시 누끼) 커서 이미지로 사용 (파일 선택·드롭 공통) */
async function usepicked(file: File, cutout: boolean) {
  try {
    const picked = await readimagefile(file, cutout);
    if (picked) await useimage(picked.data, picked.ext);
  } catch (error) {
    window.alert(String(error));
  }
}

/** 이미지 파일을 그대로 커서 이미지로 사용 */
async function uploadimage(file: File) {
  await usepicked(file, false);
}

/** 누끼 편집 창을 열고, 적용하면 PNG로 커서 이미지 사용 */
async function cutoutimage(file: File) {
  await usepicked(file, true);
}

// 이미지 선택 시 앱 데이터 폴더에 저장하고 이미지 모드로 전환
imageinput.addEventListener("change", async () => {
  const file = imageinput.files?.[0];
  if (file) await uploadimage(file);
  imageinput.value = "";
});

// 사진 선택 시 누끼 편집 창을 열고, 적용하면 PNG로 저장
cutoutinput.addEventListener("change", async () => {
  const file = cutoutinput.files?.[0];
  if (file) await cutoutimage(file);
  cutoutinput.value = "";
});

// 설정 창에 이미지를 끌어다 놓으면 그대로 사용 / 누끼 따서 사용
initdropzone({ use: uploadimage, cutout: cutoutimage });

// 펫 탭 (커서 설정과 별도 저장)
initpetpanel();

// 커서 프리셋 내보내기/가져오기 (가져오면 저장 대기 중인 입력을 버리고 폼 갱신)
initpreset((settings) => {
  window.clearTimeout(savetimer);
  current = settings;
  fillform(settings);
  render();
});

// 캐릭터 썸네일 목록 (표시 전용)
charactergridel.innerHTML = CHARACTERS.map(
  ({ id, name }) => `<img src="${characterurl(id)}" alt="${name}" title="${name}" draggable="false" />`,
).join("");

/** 캐릭터 순환 모드일 때 미리보기를 다음 캐릭터로 교체한다. (timer 방식은 설정 간격, 그 외는 기본 주기) */
function cyclepreview() {
  if (current && iscycling(current)) {
    previewindex = nextcharacter(previewindex, current.character_order);
    applycursor(previewel, current, CHARACTERS[previewindex].id);
  }
  const delay = current?.character_cycle === "timer" ? current.character_interval_ms : PREVIEW_CYCLE_MS;
  window.setTimeout(cyclepreview, delay);
}
window.setTimeout(cyclepreview, PREVIEW_CYCLE_MS);

// 앱 아이콘 선택 카드
icongridel.innerHTML = APP_ICONS.map(
  ({ id, name, url }) =>
    `<label title="${name}"><input type="radio" name="app_icon" value="${id}" /><img src="${url}" alt="" draggable="false" />${name}</label>`,
).join("");

/** 앱 아이콘 선택 표시를 맞춘다. */
function checkappicon(icon_key: string) {
  const field = appform.elements.namedItem("app_icon") as RadioNodeList;
  field.value = icon_key;
}

// 앱 아이콘은 커서 설정과 별도 폼에서 저장
appform.addEventListener("input", (event) => {
  const input = event.target as HTMLInputElement;
  if (input.name === "app_icon") {
    setappicon(input.value as AppIcon).catch((error) => window.alert(String(error)));
  }
});

/** 탭 버튼을 누르면 해당 탭 영역만 보이게 한다. */
document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((tabbutton) => {
  tabbutton.addEventListener("click", () => {
    const tab = tabbutton.dataset.tab;
    document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((el) => {
      el.setAttribute("aria-selected", String(el === tabbutton));
    });
    document.querySelectorAll<HTMLElement>("[data-tab-panel]").forEach((el) => {
      el.hidden = el.dataset.tabPanel !== tab;
    });
  });
});
getappicon().then(checkappicon);
// 트레이 메뉴에서 바꾼 경우에도 선택 표시 반영
listen<string>("app-icon-changed", (event) => checkappicon(event.payload));

getsettings().then((settings) => {
  current = settings;
  fillform(settings);
  render();
});
