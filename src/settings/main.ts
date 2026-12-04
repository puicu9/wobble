import { listen } from "@tauri-apps/api/event";
import { applycursor, imageurl, rendershape } from "../shared/cursor";
import {
  beginsave,
  clearbanner,
  endsave,
  failsave,
  initfeedback,
  notify,
  notifyimageerror,
  renderfilechip,
  svgicon,
  toast,
} from "../shared/feedback";
import {
  formatoutputs,
  getsettings,
  savecursorimage,
  savesettings,
  takefirstrunbanner,
  type AppSettings,
} from "../shared/settings";
import { readimagefile } from "./imagefile";
import { initdropzone, type DropTab } from "./dropzone/dropzone";
import { initpetpanel } from "./pet/pet-panel";

const DEFAULT_EMOJI = "🐶";
const SHAPES: { id: AppSettings["cursor_shape"]; name: string }[] = [
  { id: "ring", name: "링" },
  { id: "target", name: "과녁" },
  { id: "crosshair", name: "십자선" },
  { id: "arrow", name: "화살표" },
];

const form = document.getElementById("settings-form") as HTMLFormElement;
const scrollel = document.getElementById("scroll") as HTMLElement;
const firstrunbannerel = document.getElementById("firstrun-banner") as HTMLElement;
const previewel = document.getElementById("preview") as HTMLElement;
const previewemptyel = document.getElementById("preview-empty") as HTMLElement;
const previewtagel = document.getElementById("preview-tag") as HTMLElement;
const hotspotmarkel = document.getElementById("preview-hotspot-mark") as HTMLElement;
const shapecardsel = document.getElementById("shape-cards") as HTMLElement;
const filechipel = document.getElementById("cursor-file-chip") as HTMLElement;
const imageinput = document.getElementById("image-input") as HTMLInputElement;
const cutoutinput = document.getElementById("cutout-input") as HTMLInputElement;
const imagepickbtn = document.getElementById("image-pick-btn") as HTMLButtonElement;
const cutoutpickbtn = document.getElementById("cutout-pick-btn") as HTMLButtonElement;
const emojinoteel = document.getElementById("emoji-note") as HTMLElement;

let current: AppSettings;
let savetimer: number | undefined;
let latestsavetoken = 0;
let renderseq = 0;
let hasmissingimagebanner = false;
let activetab: DropTab = "cursor";
const tabscroll: Record<DropTab, number> = { cursor: 0, pet: 0 };

/** 도형 선택 카드 4종을 생성한다. */
shapecardsel.innerHTML = SHAPES.map(
  ({ id, name }) =>
    `<label class="option-card"><input type="radio" name="cursor_shape" value="${id}" /><span class="thumb">${rendershape({
      cursor_shape: id,
      fill_color: "#ffc800",
      fill_opacity: 0.35,
      stroke_color: "#ff9800",
      stroke_width: 8,
    })}</span>${name}</label>`,
).join("");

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

/** 현재 표시 방식·클릭 효과 켜짐 여부에 해당하는 항목만 보이게 한다. */
function updatevisibility() {
  form.querySelectorAll<HTMLElement>("[data-mode]").forEach((el) => {
    el.hidden = !(el.dataset.mode ?? "").split(" ").includes(current.cursor_mode);
  });
  const rippleon = form.querySelector<HTMLElement>("[data-ripple-on]");
  if (rippleon) rippleon.hidden = current.click_ripple !== "on";
}

/** 미리보기, 파일 칩, 기준점 표시, 출력 단위, 항목 표시 여부를 갱신한다. */
function render() {
  const seq = ++renderseq;
  const showempty = current.cursor_mode === "image" && !current.image_file;

  previewel.hidden = showempty;
  previewemptyel.hidden = !showempty;
  previewtagel.hidden = true;
  previewtagel.replaceChildren();
  hotspotmarkel.hidden = current.cursor_mode === "shape" || showempty;
  if ((current.cursor_mode !== "image" || !current.image_file) && hasmissingimagebanner) {
    clearbanner("image");
    hasmissingimagebanner = false;
  }
  if (!showempty) {
    void applycursor(previewel, current, undefined, () => {
      if (seq !== renderseq || current.cursor_mode !== "image") return;
      hasmissingimagebanner = true;
      hotspotmarkel.hidden = true;
      previewtagel.replaceChildren(svgicon("warning"), document.createTextNode("기본 링으로 대체 중"));
      previewtagel.hidden = false;
      notify(
        "image",
        "warning",
        "저장된 커서 이미지를 찾을 수 없습니다.",
        "흔들면 기본 링으로 표시합니다. 이미지를 다시 골라 주세요.",
      );
    });
  }

  formatoutputs(form, current);

  const trimmedemoji = current.emoji.trim();
  form.querySelectorAll<HTMLButtonElement>("[data-emoji]").forEach((button) => {
    button.setAttribute("aria-pressed", String(button.dataset.emoji === trimmedemoji));
  });
  emojinoteel.innerHTML = trimmedemoji
    ? "최대 16자. 비워 두면 🐶로 표시합니다."
    : "<b>비어 있어 🐶로 표시합니다.</b> 다른 곳을 누르면 칸에 🐶가 다시 채워집니다.";

  if (!current.image_file) {
    renderfilechip(filechipel, {
      filledlabel: "현재 커서 이미지",
      emptylabel: "아직 고른 이미지가 없습니다",
      filename: "",
    });
  } else {
    const filename = current.image_file;
    void imageurl(filename).then((url) => {
      if (seq !== renderseq) return;
      renderfilechip(filechipel, {
        filledlabel: "현재 커서 이미지",
        emptylabel: "아직 고른 이미지가 없습니다",
        filename,
        url,
      });
    });
  }

  updatevisibility();
}

/** 커서 설정을 저장하고 저장 상태·오류 토스트(E9)를 갱신한다. */
async function commitsettings(next: AppSettings, token: number, syncform: boolean): Promise<boolean> {
  try {
    const saved = await savesettings(next);
    if (token === latestsavetoken) {
      current = saved;
      if (syncform) {
        fillform(current);
        render();
      }
    }
    endsave(token);
    return true;
  } catch (error) {
    failsave(token, error);
    return false;
  }
}

/** 입력이 멈춘 뒤 저장 (슬라이더 드래그 중 과도한 저장 방지) */
function schedulesave() {
  window.clearTimeout(savetimer);
  const next = current;
  const token = beginsave();
  latestsavetoken = token;
  savetimer = window.setTimeout(() => {
    savetimer = undefined;
    void commitsettings(next, token, false);
  }, 150);
}

/** 이미지 바이트를 커서 이미지로 저장하고 이미지 모드로 전환 (업로드·누끼 공통) */
async function useimage(data: ArrayBuffer, ext: string): Promise<boolean> {
  const image_file = await savecursorimage(data, ext);
  hasmissingimagebanner = false;
  clearbanner("image");
  window.clearTimeout(savetimer);
  savetimer = undefined;
  const token = beginsave();
  latestsavetoken = token;
  return commitsettings({ ...current, cursor_mode: "image", image_file }, token, true);
}

form.addEventListener("input", (event) => {
  // 파일 선택은 change 이벤트에서 별도 처리
  if (event.target === imageinput || event.target === cutoutinput) return;
  const target = event.target as HTMLInputElement;
  // 단축키는 입력 도중 등록되지 않도록 입력을 마친 뒤(change) 저장하고, 고치기 시작하면 오류 테두리를 해제
  if (target.name === "spotlight_shortcut") {
    target.removeAttribute("aria-invalid");
    return;
  }
  current = readform();
  render();
  schedulesave();
});

// 단축키·이모지 입력을 칸에서 떠날 때(change) 확정 저장
form.addEventListener("change", async (event) => {
  const input = event.target as HTMLInputElement;
  if (input.name === "emoji") {
    // 지우고 새로 치는 도중에는 끼어들지 않고, 칸을 떠날 때 비어 있으면 기본 이모지를 다시 채움 (V8, 2-6)
    if (!input.value.trim()) {
      input.value = DEFAULT_EMOJI;
      current = readform();
      render();
      window.clearTimeout(savetimer);
      savetimer = undefined;
      const token = beginsave();
      latestsavetoken = token;
      await commitsettings(current, token, false);
    }
    return;
  }
  if (input.name !== "spotlight_shortcut") return;
  window.clearTimeout(savetimer);
  savetimer = undefined;
  const wanted = input.value.trim();
  const token = beginsave();
  latestsavetoken = token;
  const ok = await commitsettings(readform(), token, true);
  if (!ok) return;
  if (wanted && wanted !== current.spotlight_shortcut) {
    input.setAttribute("aria-invalid", "true");
    notify(
      "shortcut",
      "danger",
      `"${wanted}" 단축키를 등록할 수 없습니다.`,
      `이전 단축키(${current.spotlight_shortcut})를 계속 사용합니다. 형식이 맞지 않거나 다른 앱이 쓰는 키일 수 있습니다.`,
    );
  } else {
    input.removeAttribute("aria-invalid");
    clearbanner("shortcut");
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
  let picked;
  try {
    picked = await readimagefile(file, cutout, "커서 이미지");
  } catch (error) {
    notifyimageerror("image", "커서", error);
    return;
  }
  if (!picked) return;

  try {
    const saved = await useimage(picked.data, picked.ext);
    if (saved) {
      toast("success", cutout ? "누끼 이미지를 커서로 적용했습니다." : "이미지를 커서로 적용했습니다.");
    }
  } catch (error) {
    notifyimageerror("image", "커서", error);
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

imagepickbtn.addEventListener("click", () => imageinput.click());
cutoutpickbtn.addEventListener("click", () => cutoutinput.click());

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

// 펫 탭 초기화 (드롭존에서 현재 탭이 펫일 때 호출할 핸들러 수신)
const pethandlers = initpetpanel();

// 설정 창에 이미지를 끌어다 놓으면 현재 활성 탭(커서/펫)에 그대로 사용 / 누끼 따서 사용
initdropzone({
  gettab: () => activetab,
  cursor: { use: uploadimage, cutout: cutoutimage },
  pet: pethandlers,
});

/** 탭 버튼을 누르면 해당 탭 영역만 보이게 하고 탭별 스크롤 위치를 유지한다. */
document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((tabbutton) => {
  tabbutton.addEventListener("click", () => {
    const tab = (tabbutton.dataset.tab === "pet" ? "pet" : "cursor") as DropTab;
    tabscroll[activetab] = scrollel.scrollTop;
    activetab = tab;
    document.querySelectorAll<HTMLButtonElement>("[data-tab]").forEach((el) => {
      el.setAttribute("aria-selected", String(el === tabbutton));
    });
    document.querySelectorAll<HTMLElement>("[data-tab-panel]").forEach((el) => {
      el.hidden = el.dataset.tabPanel !== tab;
    });
    scrollel.scrollTop = tabscroll[tab];
  });
});

// 첫 실행 안내 배너 닫기 (확인·X 또는 창 숨김 시 배너만 닫고 저장은 건드리지 않음, C9)
document.querySelectorAll("[data-close-firstrun]").forEach((btn) => {
  btn.addEventListener("click", () => {
    firstrunbannerel.hidden = true;
  });
});
void listen("settings-hidden", () => {
  firstrunbannerel.hidden = true;
});

initfeedback();

void takefirstrunbanner().then((show) => {
  if (show) firstrunbannerel.hidden = false;
});

getsettings().then((settings) => {
  current = settings;
  fillform(settings);
  render();
});
