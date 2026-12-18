import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { applypetmarkup } from "../shared/pet";
import {
  getaisettings,
  getghostmode,
  getpomodorostate,
  getruntimepetsettings,
  readdroppedfileforpet,
  showpetbubble,
  togglepetbubble,
  type AiSettingsView,
  type DroppedPetPayload,
  type PetSettings,
  type PomodoroSnapshot,
} from "../shared/settings";

/** Rust(pet.rs)가 보내는 표시 상태 */
interface PetView {
  state:
    | "idle"
    | "walk"
    | "sit"
    | "sleep"
    | "run"
    | "dash"
    | "cheer"
    | "held"
    | "dizzy"
    | "fall"
    | "land"
    | "thinking"
    | "focus"
    | "stretch";
  facing: -1 | 1;
}

const DRAG_THRESHOLD_PX = 5;

const petwindow = getCurrentWebviewWindow();
const petel = document.getElementById("pet")!;
const pomobadgeel = document.getElementById("pet-pomodoro-badge") as HTMLElement | null;

/** 남은 초를 MM:SS 문자열로 포맷한다. */
function formatmmss(totalSecs: number): string {
  const safe = Math.max(0, Math.floor(totalSecs));
  const m = String(Math.floor(safe / 60)).padStart(2, "0");
  const s = String(safe % 60).padStart(2, "0");
  return `${m}:${s}`;
}

/** 포모도로 스냅샷에 맞춰 펫 상단 미니 배지를 갱신한다. */
function renderpomobadge(snap: PomodoroSnapshot): void {
  if (!pomobadgeel) return;
  if (snap.phase === "idle") {
    pomobadgeel.hidden = true;
    pomobadgeel.textContent = "";
    delete pomobadgeel.dataset.phase;
    return;
  }
  const time = formatmmss(snap.remaining_secs);
  pomobadgeel.dataset.phase = snap.phase;
  pomobadgeel.textContent = snap.phase === "break" ? `☕ ${time}` : time;
  pomobadgeel.hidden = false;
}

/** 엔타이틀먼트가 반영된 런타임 펫 설정으로 그림을 다시 그린다. (V19, 로드 실패 시 고양이로 대체) */
async function syncpet() {
  const pet: PetSettings = await getruntimepetsettings();
  await applypetmarkup(petel, pet, undefined, pet.pet_accessory);
}

void syncpet();
void getpomodorostate()
  .then(renderpomobadge)
  .catch(() => {});
void getghostmode()
  .then((on) => {
    petel.dataset.ghost = String(on);
  })
  .catch(() => {});

function applyghostopacity(ai: AiSettingsView): void {
  const op = Math.max(15, Math.min(80, ai.ghost_opacity ?? 36)) / 100;
  petel.style.setProperty("--ghost-opacity", String(op));
}

void getaisettings()
  .then(applyghostopacity)
  .catch(() => {});

// 클릭(5px 미만 이동) vs 드래그(5px 이상 이동) 구분
let activepointerid: number | null = null;
let downx = 0;
let downy = 0;
let grabbed = false;

petel.addEventListener("pointerdown", (event) => {
  if (event.button !== 0) return;
  activepointerid = event.pointerId;
  downx = event.clientX;
  downy = event.clientY;
  grabbed = false;
  petel.setPointerCapture(event.pointerId);
});

petel.addEventListener("pointermove", (event) => {
  if (activepointerid !== event.pointerId || grabbed) return;
  const dist = Math.hypot(event.clientX - downx, event.clientY - downy);
  if (dist >= DRAG_THRESHOLD_PX) {
    grabbed = true;
    emit("pet-grab");
  }
});

petel.addEventListener("pointerup", (event) => {
  if (activepointerid !== event.pointerId) return;
  const wasgrabbed = grabbed;
  const dist = Math.hypot(event.clientX - downx, event.clientY - downy);
  activepointerid = null;
  grabbed = false;

  if (wasgrabbed) {
    emit("pet-release");
  } else if (dist < DRAG_THRESHOLD_PX) {
    void togglepetbubble();
  }
});

petel.addEventListener("lostpointercapture", (event) => {
  if (activepointerid !== event.pointerId) return;
  const wasgrabbed = grabbed;
  activepointerid = null;
  grabbed = false;
  if (wasgrabbed) {
    emit("pet-release");
  }
});

// 우클릭으로도 AI 말풍선 창을 토글한다
petel.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  void togglepetbubble();
});

// 펫 위로 텍스트나 이미지 드래그 앤 드롭 시 말풍선을 열어 즉시 전달한다
async function forwarddroptobubble(payload: DroppedPetPayload): Promise<void> {
  await showpetbubble();
  window.setTimeout(() => {
    void emit("pet-dropped-payload", payload);
  }, 80);
}

petel.addEventListener("dragover", (event) => {
  event.preventDefault();
});

petel.addEventListener("drop", async (event) => {
  event.preventDefault();
  const dt = event.dataTransfer;
  if (!dt) return;

  const imgFile = Array.from(dt.files ?? []).find((f) => f.type.startsWith("image/"));
  if (imgFile) {
    const reader = new FileReader();
    reader.onload = () => {
      if (typeof reader.result === "string") {
        void forwarddroptobubble({
          kind: "image",
          title: imgFile.name || "드롭한 이미지",
          base64_png: reader.result,
        });
      }
    };
    reader.readAsDataURL(imgFile);
    return;
  }

  const droppedText = dt.getData("text/plain")?.trim();
  if (droppedText) {
    void forwarddroptobubble({
      kind: "text",
      title: "드롭한 텍스트",
      text: droppedText,
    });
  }
});

// OS 파일 탐색기에서 펫 위로 파일 드롭 지원
void petwindow.onDragDropEvent(async (event) => {
  if (event.payload.type !== "drop" || !event.payload.paths.length) return;
  try {
    const payload = await readdroppedfileforpet(event.payload.paths[0]);
    await forwarddroptobubble(payload);
  } catch {
    // 미지원 파일 형식/크기 초과 시 무시
  }
});

Promise.all([
  // 트레이·설정 창·엔타이틀먼트 변경 시 즉시 반영
  listen("pet-settings-changed", () => void syncpet()),
  listen("entitlement-changed", () => void syncpet()),
  // 포모도로 상태 갱신 시 펫 상단 미니 배지 갱신
  listen<PomodoroSnapshot>("pet-pomodoro", (event) => {
    renderpomobadge(event.payload);
  }),
  // 고스트 모드 변경 시 반투명 상태 동기화
  listen<boolean>("ghost-mode-changed", (event) => {
    petel.dataset.ghost = String(event.payload);
  }),
  listen<AiSettingsView>("ai-settings-changed", (event) => {
    applyghostopacity(event.payload);
  }),
  // 위치는 Rust가 창을 옮기고, 화면은 상태에 맞는 애니메이션만 바꾼다
  petwindow.listen<PetView>("pet-state", (event) => {
    petel.dataset.state = event.payload.state;
    petel.dataset.facing = String(event.payload.facing);
  }),
])
  // 리스너 등록이 끝난 뒤 현재 상태를 다시 보내 달라고 요청 (첫 로드·새로고침 대비)
  .then(() => emit("pet-ready"));
