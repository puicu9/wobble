import { t } from "../../shared/i18n";

/** 드롭 대상 탭 */
export type DropTab = "cursor" | "pet";

/** 탭별 드롭 처리 함수 (use: 그대로 사용, cutout: 누끼 따서 사용) */
export interface TabDropHandlers {
  use: (file: File) => Promise<void>;
  cutout: (file: File) => Promise<void>;
}

/** 드롭존 초기화 옵션 */
export interface DropZoneOptions {
  gettab: () => DropTab | "pro";
  cursor: TabDropHandlers;
  pet: TabDropHandlers;
}

const overlayel = document.getElementById("drop-overlay") as HTMLElement;
const headingel = document.getElementById("drop-heading") as HTMLElement;
const usedescel = document.getElementById("drop-use-desc") as HTMLElement;
let depth = 0; // 자식 요소 진입·이탈로 dragenter/leave가 중복 발생하므로 깊이로 판정
let activetab: DropTab = "cursor";

/** 드래그 중인 항목에 파일이 있는지 확인 */
function hasfiles(event: DragEvent): boolean {
  return event.dataTransfer?.types.includes("Files") ?? false;
}

/** 이벤트 위치의 드롭 대상 요소 */
function droptarget(event: DragEvent): HTMLElement | null {
  return (event.target as HTMLElement).closest<HTMLElement>(".drop-target");
}

/** 현재 탭에 맞춰 드롭 막 제목과 설명을 갱신한다. */
function updatelabels(tab: DropTab) {
  activetab = tab;
  headingel.textContent = t(tab === "pet" ? "drop_title_pet" : "drop_title_cursor");
  usedescel.textContent = t(tab === "pet" ? "drop_use_pet" : "drop_use_cursor");
}

/** 오버레이와 강조 상태 초기화 */
function hideoverlay() {
  depth = 0;
  overlayel.hidden = true;
  overlayel.querySelectorAll(".drop-target.active").forEach((el) => el.classList.remove("active"));
}

/** 설정 창 전체에 현재 탭 기준 이미지 드롭 처리를 연결한다. (누끼 편집 창이 열려 있거나 Pro 탭이면 무시) */
export function initdropzone(options: DropZoneOptions) {
  window.addEventListener("dragenter", (event) => {
    const tab = options.gettab();
    if (tab === "pro" || !hasfiles(event) || document.querySelector("dialog[open]")) return;
    if (depth === 0) updatelabels(tab);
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
    const tabhandlers = activetab === "pet" ? options.pet : options.cursor;
    hideoverlay();
    // 이미지가 아닌 파일(TXT 등)은 막만 닫고 아무것도 하지 않음 (V10)
    if (!target || !file?.type.startsWith("image/")) return;
    await (target.dataset.dropAction === "cutout" ? tabhandlers.cutout : tabhandlers.use)(file);
  });
}
