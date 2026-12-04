import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { applypetmarkup } from "../shared/pet";
import { getpetsettings, type PetSettings } from "../shared/settings";

/** Rust(pet.rs)가 보내는 표시 상태 */
interface PetView {
  state: "idle" | "walk" | "sit" | "sleep" | "run" | "dash" | "cheer" | "held" | "dizzy" | "fall" | "land";
  facing: -1 | 1;
}

const petwindow = getCurrentWebviewWindow();
const petel = document.getElementById("pet")!;

/** 설정값(종류, 색상, 내 이미지)으로 펫 그림을 다시 그린다. (로드 실패 시 고양이로 대체) */
async function applypet(pet: PetSettings) {
  await applypetmarkup(petel, pet);
}

getpetsettings().then(applypet);

// 펫을 누르면 잡기, 떼면 놓기 (빠르게 흔들어 창 밖으로 벗어나도 놓기 이벤트를 받도록 포인터 캡처)
petel.addEventListener("pointerdown", (event) => {
  if (event.button !== 0) return;
  petel.setPointerCapture(event.pointerId);
  emit("pet-grab");
});
const release = () => emit("pet-release");
petel.addEventListener("pointerup", release);
petel.addEventListener("lostpointercapture", release);

Promise.all([
  // 트레이·설정 창에서 펫 설정이 바뀌면 즉시 반영
  listen<PetSettings>("pet-settings-changed", (event) => applypet(event.payload)),
  // 위치는 Rust가 창을 옮기고, 화면은 상태에 맞는 애니메이션만 바꾼다
  petwindow.listen<PetView>("pet-state", (event) => {
    petel.dataset.state = event.payload.state;
    petel.dataset.facing = String(event.payload.facing);
  }),
])
  // 리스너 등록이 끝난 뒤 현재 상태를 다시 보내 달라고 요청 (첫 로드·새로고침 대비)
  .then(() => emit("pet-ready"));
