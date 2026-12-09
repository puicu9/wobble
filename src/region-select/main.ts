import { listen } from "@tauri-apps/api/event";
import { setresolvedlang, t } from "../shared/i18n";
import {
  cancelregionselection,
  finishregionselection,
  finishwindowselection,
  getlanguage,
  hittestwindow,
  type CaptureTarget,
  type LanguageInfo,
} from "../shared/settings";

const overlayel = document.getElementById("region-overlay") as HTMLElement;
const hoverboxel = document.getElementById("hover-box") as HTMLElement;
const hoverbadgeel = document.getElementById("hover-badge") as HTMLElement;
const boxel = document.getElementById("selection-box") as HTMLElement;
const badgeel = document.getElementById("size-badge") as HTMLElement;

interface RegionSelectBounds {
  x: number;
  y: number;
  width: number;
  height: number;
}

const DRAG_THRESHOLD_PX = 8;
const HIT_TEST_THROTTLE_MS = 40;

let dragging = false;
let submitting = false;
let startx = 0;
let starty = 0;
let hovered: CaptureTarget | null = null;
let lasthittestat = 0;
let hittestpending = false;
let virtualbounds: RegionSelectBounds | null = null;

/** 뷰포트 CSS 좌표를 물리 가상 화면 좌표로 선형 환산한다. (다중 DPI 모니터 정밀 보정) */
function clienttophysical(clientx: number, clienty: number): { x: number; y: number } {
  const vw = Math.max(1, window.innerWidth);
  const vh = Math.max(1, window.innerHeight);
  if (virtualbounds && virtualbounds.width > 0 && virtualbounds.height > 0) {
    return {
      x: Math.round(virtualbounds.x + (clientx / vw) * virtualbounds.width),
      y: Math.round(virtualbounds.y + (clienty / vh) * virtualbounds.height),
    };
  }
  const dpr = window.devicePixelRatio || 1;
  return {
    x: Math.round((window.screenX + clientx) * dpr),
    y: Math.round((window.screenY + clienty) * dpr),
  };
}

function physicalrecttoclient(
  px: number,
  py: number,
  pw: number,
  ph: number,
): { left: number; top: number; width: number; height: number } {
  const vw = Math.max(1, window.innerWidth);
  const vh = Math.max(1, window.innerHeight);
  if (virtualbounds && virtualbounds.width > 0 && virtualbounds.height > 0) {
    return {
      left: ((px - virtualbounds.x) / virtualbounds.width) * vw,
      top: ((py - virtualbounds.y) / virtualbounds.height) * vh,
      width: (pw / virtualbounds.width) * vw,
      height: (ph / virtualbounds.height) * vh,
    };
  }
  const dpr = window.devicePixelRatio || 1;
  return {
    left: px / dpr - window.screenX,
    top: py / dpr - window.screenY,
    width: pw / dpr,
    height: ph / dpr,
  };
}

function clientrecttophysicalsize(width: number, height: number): { w: number; h: number } {
  const vw = Math.max(1, window.innerWidth);
  const vh = Math.max(1, window.innerHeight);
  if (virtualbounds && virtualbounds.width > 0 && virtualbounds.height > 0) {
    return {
      w: Math.round((width / vw) * virtualbounds.width),
      h: Math.round((height / vh) * virtualbounds.height),
    };
  }
  const dpr = window.devicePixelRatio || 1;
  return {
    w: Math.round(width * dpr),
    h: Math.round(height * dpr),
  };
}

/** 호버 창 하이라이트(빨간 테두리·제목 배지)를 숨긴다. */
function hidehover(): void {
  hovered = null;
  hoverboxel.hidden = true;
  hoverbadgeel.hidden = true;
}

/** 탐지된 창 위치에 빨간 테두리와 상단 제목 배지를 표시한다. */
function showhover(target: CaptureTarget): void {
  hovered = target;
  const { left, top, width, height } = physicalrecttoclient(
    target.x,
    target.y,
    target.width,
    target.height,
  );

  hoverboxel.style.left = `${left}px`;
  hoverboxel.style.top = `${top}px`;
  hoverboxel.style.width = `${width}px`;
  hoverboxel.style.height = `${height}px`;
  hoverboxel.hidden = false;

  hoverbadgeel.textContent = t("region_hover_hint", {
    title: target.title,
    w: target.width,
    h: target.height,
  });

  const badgetop = top >= 30 ? top - 28 : Math.max(6, top + 6);
  const badgeleft = Math.min(Math.max(6, left), Math.max(6, window.innerWidth - 220));
  hoverbadgeel.style.left = `${badgeleft}px`;
  hoverbadgeel.style.top = `${Math.min(badgetop, window.innerHeight - 30)}px`;
  hoverbadgeel.hidden = false;
}

/** 드래그 선택 사각형과 크기 배지를 초기화한다. */
function resetselection(): void {
  dragging = false;
  boxel.hidden = true;
  badgeel.hidden = true;
}

/** 현재 드래그 좌표로 사각형과 실시간 W×H 배지를 갱신한다. */
function updateselection(curx: number, cury: number): {
  left: number;
  top: number;
  width: number;
  height: number;
} {
  const left = Math.min(startx, curx);
  const top = Math.min(starty, cury);
  const width = Math.abs(curx - startx);
  const height = Math.abs(cury - starty);

  boxel.style.left = `${left}px`;
  boxel.style.top = `${top}px`;
  boxel.style.width = `${width}px`;
  boxel.style.height = `${height}px`;
  boxel.hidden = false;

  const { w: physw, h: physh } = clientrecttophysicalsize(width, height);
  badgeel.textContent = `${physw}×${physh}`;

  const badgetop = top >= 28 ? top - 26 : top + height + 6;
  const badgeleft = Math.min(Math.max(4, left), Math.max(4, window.innerWidth - 96));
  badgeel.style.left = `${badgeleft}px`;
  badgeel.style.top = `${Math.min(Math.max(4, badgetop), window.innerHeight - 28)}px`;
  badgeel.hidden = false;

  return { left, top, width, height };
}

/** 호버 중인 창을 스로틀링하며 조회한다. */
async function probehoverwindow(clientx: number, clienty: number): Promise<void> {
  const now = performance.now();
  if (hittestpending || now - lasthittestat < HIT_TEST_THROTTLE_MS) return;
  lasthittestat = now;
  hittestpending = true;

  const { x: physx, y: physy } = clienttophysical(clientx, clienty);

  try {
    const target = await hittestwindow(physx, physy);
    if (dragging || submitting) return;
    if (target) {
      showhover(target);
    } else {
      hidehover();
    }
  } catch {
    if (!dragging && !submitting) hidehover();
  } finally {
    hittestpending = false;
  }
}

/** 영역 선택을 취소하고 오버레이를 닫는다. */
async function cancel(): Promise<void> {
  if (submitting) return;
  submitting = true;
  resetselection();
  hidehover();
  try {
    await cancelregionselection();
  } catch (error) {
    console.error("영역 선택 취소 실패:", error);
  } finally {
    submitting = false;
  }
}

overlayel.addEventListener("mousedown", (event) => {
  if (submitting) return;
  if (event.button === 2) {
    event.preventDefault();
    void cancel();
    return;
  }
  if (event.button !== 0) return;

  dragging = true;
  startx = event.clientX;
  starty = event.clientY;
});

window.addEventListener("mousemove", (event) => {
  if (submitting) return;
  if (!dragging) {
    void probehoverwindow(event.clientX, event.clientY);
    return;
  }
  const dist = Math.hypot(event.clientX - startx, event.clientY - starty);
  if (dist >= DRAG_THRESHOLD_PX) {
    hidehover();
    updateselection(event.clientX, event.clientY);
  }
});

window.addEventListener("mouseup", async (event) => {
  if (!dragging || submitting || event.button !== 0) return;
  dragging = false;

  const dist = Math.hypot(event.clientX - startx, event.clientY - starty);
  if (dist < DRAG_THRESHOLD_PX) {
    const target = hovered;
    resetselection();
    if (!target || !target.hwnd) return;

    submitting = true;
    hidehover();
    try {
      await finishwindowselection(target.hwnd);
    } catch (error) {
      console.error("창 캡처 완료 실패:", error);
    } finally {
      submitting = false;
    }
    return;
  }

  const { left, top, width, height } = updateselection(event.clientX, event.clientY);
  if (width < 10 || height < 10) {
    resetselection();
    return;
  }

  submitting = true;
  const { x: physx, y: physy } = clienttophysical(left, top);
  const { w: physw, h: physh } = clientrecttophysicalsize(width, height);

  resetselection();
  hidehover();
  try {
    await finishregionselection(physx, physy, physw, physh);
  } catch (error) {
    console.error("영역 캡처 완료 실패:", error);
  } finally {
    submitting = false;
  }
});

window.addEventListener("contextmenu", (event) => {
  event.preventDefault();
  void cancel();
});

window.addEventListener("keydown", (event) => {
  if (event.key === "Escape") {
    event.preventDefault();
    void cancel();
  }
});

void getlanguage()
  .then((info) => {
    setresolvedlang(info.resolved);
  })
  .catch(() => {});

void listen<LanguageInfo>("language-changed", (event) => {
  setresolvedlang(event.payload.resolved);
});

void listen<RegionSelectBounds | null>("region-select-open", (event) => {
  if (event.payload && typeof event.payload.width === "number") {
    virtualbounds = event.payload;
  }
  submitting = false;
  resetselection();
  hidehover();
});
