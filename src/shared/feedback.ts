import { t } from "./i18n";
import { createSvgElement } from "./safe-dom";

export type BannerTone = "info" | "success" | "warning" | "danger";
export type SaveState = "idle" | "saving" | "saved";
export type SvgIconName =
  | "check"
  | "info"
  | "warning"
  | "danger"
  | "close"
  | "sync"
  | "image"
  | "scissors"
  | "undo"
  | "redo";

export interface BannerAction {
  label: string;
  primary?: boolean;
  onClick: () => void;
}

const TOAST_DURATION_MS = 3000;
const SAVED_RESET_MS = 1500;

interface SvgShapeSpec {
  tag: "path" | "circle" | "rect";
  attrs: Record<string, string>;
}

const ICON_DEFS: Record<SvgIconName, { viewBox: string; shapes: SvgShapeSpec[] }> = {
  check: {
    viewBox: "0 0 16 16",
    shapes: [{ tag: "path", attrs: { d: "M3 8.5l3.2 3L13 4.5" } }],
  },
  info: {
    viewBox: "0 0 16 16",
    shapes: [
      { tag: "circle", attrs: { cx: "8", cy: "8", r: "6.5" } },
      { tag: "path", attrs: { d: "M8 7.2v4M8 4.8v.1" } },
    ],
  },
  warning: {
    viewBox: "0 0 16 16",
    shapes: [
      { tag: "path", attrs: { d: "M8 1.8l6.6 11.7H1.4z" } },
      { tag: "path", attrs: { d: "M8 6.2v3.4M8 11.6v.1" } },
    ],
  },
  danger: {
    viewBox: "0 0 16 16",
    shapes: [
      { tag: "circle", attrs: { cx: "8", cy: "8", r: "6.5" } },
      { tag: "path", attrs: { d: "M8 4.6v4.2M8 11.2v.1" } },
    ],
  },
  close: {
    viewBox: "0 0 16 16",
    shapes: [{ tag: "path", attrs: { d: "M4 4l8 8M12 4l-8 8" } }],
  },
  sync: {
    viewBox: "0 0 16 16",
    shapes: [
      { tag: "path", attrs: { d: "M13.5 8A5.5 5.5 0 0 1 3.6 11.3M2.5 8a5.5 5.5 0 0 1 9.9-3.3" } },
      { tag: "path", attrs: { d: "M12.6 1.8v3h-3M3.4 14.2v-3h3" } },
    ],
  },
  image: {
    viewBox: "0 0 24 24",
    shapes: [
      { tag: "rect", attrs: { x: "3", y: "4", width: "18", height: "16", rx: "2" } },
      { tag: "circle", attrs: { cx: "9", cy: "10", r: "1.8" } },
      { tag: "path", attrs: { d: "M21 16l-5-5-9 9" } },
    ],
  },
  scissors: {
    viewBox: "0 0 24 24",
    shapes: [
      { tag: "circle", attrs: { cx: "6", cy: "6", r: "3" } },
      { tag: "circle", attrs: { cx: "6", cy: "18", r: "3" } },
      { tag: "path", attrs: { d: "M8.1 8.1L20 20M8.1 15.9L20 4" } },
    ],
  },
  undo: {
    viewBox: "0 0 16 16",
    shapes: [
      { tag: "path", attrs: { d: "M5 3L2 6l3 3" } },
      { tag: "path", attrs: { d: "M2 6h7.5a4 4 0 0 1 0 8H7" } },
    ],
  },
  redo: {
    viewBox: "0 0 16 16",
    shapes: [
      { tag: "path", attrs: { d: "M11 3l3 3-3 3" } },
      { tag: "path", attrs: { d: "M14 6H6.5a4 4 0 0 0 0 8H9" } },
    ],
  },
};

const TONE_ICON: Record<BannerTone, SvgIconName> = {
  info: "info",
  success: "check",
  warning: "warning",
  danger: "danger",
};

let savetoken = 0;
let resettimer: number | undefined;
let lastsavestate: SaveState = "idle";

/** 공용 선형 SVG 아이콘 요소를 생성한다. */
export function svgicon(name: SvgIconName): SVGSVGElement {
  const def = ICON_DEFS[name];
  const svg = createSvgElement("svg", {
    class: "icon",
    viewBox: def.viewBox,
    "aria-hidden": "true",
  });
  for (const shape of def.shapes) {
    svg.append(createSvgElement(shape.tag, shape.attrs));
  }
  return svg;
}

/** 배너 슬롯 요소 조회 (이름 문자열 또는 HTMLElement 허용) */
function resolveslot(slot: string | HTMLElement): HTMLElement | null {
  return typeof slot === "string" ? document.querySelector<HTMLElement>(`[data-banner-slot="${slot}"]`) : slot;
}

/**
 * 지정한 묶음/대화상자 배너 자리에 알림 배너를 표시한다.
 * 제목·설명 문자열은 textContent로 삽입해 입력값에 특수문자가 있어도 안전하게 렌더링한다.
 */
export function notify(
  slot: string | HTMLElement,
  tone: BannerTone,
  title: string,
  text?: string,
  actions?: BannerAction[],
): void {
  const host = resolveslot(slot);
  if (!host) return;

  const banner = document.createElement("div");
  banner.className = `banner banner--${tone}`;
  banner.setAttribute("role", tone === "danger" || tone === "warning" ? "alert" : "status");

  const body = document.createElement("div");
  body.className = "banner-body";

  const titleel = document.createElement("span");
  titleel.className = "banner-title";
  titleel.textContent = title;
  body.append(titleel);

  if (text) {
    const textel = document.createElement("span");
    textel.className = "banner-text";
    textel.textContent = text;
    body.append(textel);
  }

  if (actions && actions.length > 0) {
    const row = document.createElement("div");
    row.className = "banner-actions";
    for (const action of actions) {
      const btn = document.createElement("button");
      btn.type = "button";
      if (action.primary) btn.className = "primary";
      btn.textContent = action.label;
      btn.addEventListener("click", action.onClick);
      row.append(btn);
    }
    body.append(row);
  }

  const closebtn = document.createElement("button");
  closebtn.type = "button";
  closebtn.className = "banner-close";
  closebtn.setAttribute("aria-label", t("btn_close"));
  closebtn.append(svgicon("close"));
  closebtn.addEventListener("click", () => {
    host.replaceChildren();
  });

  banner.append(svgicon(TONE_ICON[tone]), body, closebtn);
  host.replaceChildren(banner);
}

/** Pro 전용 기능 전환 안내 배너(E10)를 표시한다. */
export function notifypro(
  slot: string | HTMLElement,
  opts: { canTrial: boolean; onStartTrial: () => void; onOpenPro: () => void },
): void {
  const actions: BannerAction[] = [];
  if (opts.canTrial) {
    actions.push({ label: t("e10_action_trial"), primary: true, onClick: opts.onStartTrial });
  }
  actions.push({ label: t("e10_action_pro"), primary: !opts.canTrial, onClick: opts.onOpenPro });
  notify(slot, "info", t("e10_title"), t("e10_desc"), actions);
}

/** 지정한 배너 자리의 배너를 제거한다. */
export function clearbanner(slot: string | HTMLElement): void {
  resolveslot(slot)?.replaceChildren();
}

/** 이미지 업로드·누끼 오류(E1~E3)를 해당 묶음 배너 문구로 표시한다. */
export function notifyimageerror(slot: string, target: "cursor" | "pet", error: unknown): void {
  const message = error instanceof Error ? error.message : String(error);
  const keep = t(target === "cursor" ? "err_keep_cursor" : "err_keep_pet");
  if (message === "이미지는 10MB 이하여야 합니다." || message === t("err_size")) {
    notify(slot, "danger", t("err_size"), `${keep} ${t("err_smaller")}`);
    return;
  }
  if (message === "PNG, WebP, GIF, JPG 이미지만 사용할 수 있습니다." || message === t("err_ext")) {
    notify(slot, "danger", t("err_ext"), keep);
    return;
  }
  if (message === "이미지 파일이 손상되었거나 형식이 맞지 않습니다." || message === t("err_corrupt")) {
    notify(slot, "danger", t("err_corrupt"), keep);
    return;
  }
  console.error(`${target} 이미지 처리 실패:`, error);
  notify(slot, "danger", t("err_img_load"), keep);
}

/**
 * 현재 이미지 칩(.file-chip) 내용을 갱신한다. (커서 ④ · 펫 ② 공용)
 * url이 있으면 <img> 요소를 반환한다.
 */
export function renderfilechip(
  el: HTMLElement,
  opts: { filledlabel: string; emptylabel: string; filename: string; url?: string },
): HTMLImageElement | null {
  const mini = document.createElement("span");
  const meta = document.createElement("span");
  meta.className = "meta";
  const title = document.createElement("span");

  if (!opts.filename || !opts.url) {
    el.className = "file-chip is-empty";
    mini.className = "mini";
    mini.append(svgicon("image"));
    title.textContent = opts.emptylabel;
    meta.append(title);
    el.replaceChildren(mini, meta);
    return null;
  }

  el.className = "file-chip";
  mini.className = "mini checkerboard";
  const img = document.createElement("img");
  img.src = opts.url;
  img.alt = "";
  img.draggable = false;
  // 파일이 사라져 로드에 실패해도 깨진 이미지 아이콘 대신 기본 아이콘으로 표시
  img.addEventListener(
    "error",
    () => {
      mini.className = "mini";
      mini.replaceChildren(svgicon("image"));
    },
    { once: true },
  );
  mini.append(img);

  title.textContent = opts.filledlabel;
  const sub = document.createElement("small");
  sub.textContent = opts.filename;
  meta.append(title, sub);
  el.replaceChildren(mini, meta);
  return img;
}

/** 설정 창 하단 가운데에 토스트를 띄운다. (성공은 3초 뒤 자동 닫힘, 오류는 닫기 전까지 유지) */
export function toast(tone: "success" | "danger", text: string): void {
  const region = document.getElementById("toast-region");
  if (!region) return;

  // 같은 오류 토스트가 이미 열려 있으면 중복으로 쌓지 않음
  if (tone === "danger") {
    for (const existing of region.querySelectorAll<HTMLElement>(".toast--danger")) {
      if (existing.dataset.message === text) return;
    }
  }

  const el = document.createElement("div");
  el.className = `toast toast--${tone}`;
  el.dataset.message = text;
  el.setAttribute("role", tone === "danger" ? "alert" : "status");

  const label = document.createElement("span");
  label.textContent = text;
  el.append(svgicon(tone === "danger" ? "danger" : "check"), label);

  if (tone === "danger") {
    const closebtn = document.createElement("button");
    closebtn.type = "button";
    closebtn.className = "banner-close";
    closebtn.setAttribute("aria-label", t("btn_close"));
    closebtn.append(svgicon("close"));
    closebtn.addEventListener("click", () => el.remove());
    el.append(closebtn);
  } else {
    window.setTimeout(() => el.remove(), TOAST_DURATION_MS);
  }

  region.append(el);
}

/** 탭 줄 오른쪽 저장 표시 상태를 갱신한다. */
function rendersavestate(state: SaveState): void {
  lastsavestate = state;
  const el = document.getElementById("save-state");
  if (!el) return;

  el.dataset.state = state;
  const label = document.createElement("span");
  if (state === "saving") {
    label.textContent = t("save_saving");
    el.replaceChildren(svgicon("sync"), label);
  } else if (state === "saved") {
    label.textContent = t("save_saved");
    el.replaceChildren(svgicon("check"), label);
  } else {
    label.textContent = t("save_idle");
    el.replaceChildren(svgicon("check"), label);
  }
}

/** 언어 변경 시 현재 저장 표시 문구를 다시 그린다. */
export function refreshsavestate(): void {
  rendersavestate(lastsavestate);
}

/** 저장 표시 초기 상태를 설정한다. */
export function initfeedback(): void {
  rendersavestate("idle");
}

/** 저장 시작(대기 포함)을 알리고 요청 토큰을 반환한다. */
export function beginsave(): number {
  window.clearTimeout(resettimer);
  resettimer = undefined;
  const token = ++savetoken;
  rendersavestate("saving");
  return token;
}

/** 저장 성공 시 최신 요청이면 '저장됨'을 잠깐 표시한 뒤 평소 문구로 되돌린다. */
export function endsave(token: number): void {
  if (token !== savetoken) return;
  rendersavestate("saved");
  window.clearTimeout(resettimer);
  resettimer = window.setTimeout(() => {
    resettimer = undefined;
    rendersavestate("idle");
  }, SAVED_RESET_MS);
}

/** 저장 실패 시 '저장됨' 없이 평소 문구로 돌리고 E9 오류 토스트를 남긴다. (오류 원문은 로그로만 기록) */
export function failsave(token: number, error: unknown): void {
  console.error("설정 저장 실패:", error);
  if (token === savetoken) {
    window.clearTimeout(resettimer);
    resettimer = undefined;
    rendersavestate("idle");
  }
  toast("danger", t("save_error"));
}
