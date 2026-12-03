/** 드롭 대상별 처리 함수 (use: 그대로 사용, cutout: 누끼 따서 사용) */
export interface DropHandlers {
  use: (file: File) => Promise<void>;
  cutout: (file: File) => Promise<void>;
}

const overlayel = document.getElementById("drop-overlay") as HTMLElement;
let depth = 0; // 자식 요소 진입·이탈로 dragenter/leave가 중복 발생하므로 깊이로 판정

/** 드래그 중인 항목에 파일이 있는지 확인 */
function hasfiles(event: DragEvent): boolean {
  return event.dataTransfer?.types.includes("Files") ?? false;
}

/** 이벤트 위치의 드롭 대상 요소 */
function droptarget(event: DragEvent): HTMLElement | null {
  return (event.target as HTMLElement).closest<HTMLElement>(".drop-target");
}

/** 오버레이와 강조 상태 초기화 */
function hideoverlay() {
  depth = 0;
  overlayel.hidden = true;
  overlayel.querySelectorAll(".drop-target.active").forEach((el) => el.classList.remove("active"));
}

/** 설정 창 전체에 이미지 드롭 처리를 연결한다. (누끼 편집 창이 열려 있으면 무시) */
export function initdropzone(handlers: DropHandlers) {
  window.addEventListener("dragenter", (event) => {
    if (!hasfiles(event) || document.querySelector("dialog[open]")) return;
    depth++;
    overlayel.hidden = false;
  });
  window.addEventListener("dragleave", () => {
    if (depth > 0 && --depth === 0) hideoverlay();
  });
  window.addEventListener("dragover", (event) => {
    if (overlayel.hidden) return;
    event.preventDefault();
    const target = droptarget(event);
    overlayel
      .querySelectorAll<HTMLElement>(".drop-target")
      .forEach((el) => el.classList.toggle("active", el === target));
    if (event.dataTransfer) event.dataTransfer.dropEffect = target ? "copy" : "none";
  });
  window.addEventListener("drop", async (event) => {
    if (overlayel.hidden) return;
    event.preventDefault();
    const target = droptarget(event);
    const file = event.dataTransfer?.files[0];
    hideoverlay();
    if (!target || !file?.type.startsWith("image/")) return;
    await (target.dataset.dropAction === "cutout" ? handlers.cutout : handlers.use)(file);
  });
}
