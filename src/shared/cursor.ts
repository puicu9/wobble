import { convertFileSrc } from "@tauri-apps/api/core";
import { appDataDir, join } from "@tauri-apps/api/path";
import { CHARACTERS, characterurl, iscycling } from "./characters";
import { createSvgElement, replaceWithSvg } from "./safe-dom";
import type { AppSettings } from "./settings";

let cursordir: Promise<string> | undefined;

/** 저장된 커서·펫 이미지 파일명을 webview에서 읽을 수 있는 URL로 변환 */
export async function imageurl(file: string): Promise<string> {
  if (!cursordir) cursordir = appDataDir().then((dir) => join(dir, "cursors"));
  return convertFileSrc(await join(await cursordir, file));
}

/** 도형 모드 SVG (viewBox 중심 50,50이 실제 커서 위치, 설정 도형 카드 썸네일과 공용) */
export function rendershape(
  s: Pick<AppSettings, "cursor_shape" | "fill_color" | "fill_opacity" | "stroke_color" | "stroke_width">,
): string {
  const paint =
    `fill="${s.fill_color}" fill-opacity="${s.fill_opacity}" ` +
    `stroke="${s.stroke_color}" stroke-width="${s.stroke_width}" stroke-linejoin="round"`;
  const shapes: Record<AppSettings["cursor_shape"], string> = {
    ring: `<circle cx="50" cy="50" r="40" ${paint} />`,
    target:
      `<circle cx="50" cy="50" r="40" ${paint} />` +
      `<circle cx="50" cy="50" r="10" fill="${s.stroke_color}" />`,
    crosshair:
      `<circle cx="50" cy="50" r="28" ${paint} />` +
      `<path d="M50 4V30M50 70V96M4 50H30M70 50H96" fill="none" stroke="${s.stroke_color}" ` +
      `stroke-width="${Math.max(s.stroke_width, 2)}" stroke-linecap="round" />`,
    // 화살표 끝이 중심(50,50)에 오도록 그림
    arrow: `<path d="M50 50V94L61 83L70 100L79 96L70 79H86Z" ${paint} />`,
  };
  return `<svg viewBox="0 0 100 100" overflow="visible">${shapes[s.cursor_shape] ?? shapes.ring}</svg>`;
}

/** 이미지 누락·로드 실패 시 표시할 고정 기본 링 (직전 도형 설정과 무관) */
export function renderdefaultring(): string {
  return rendershape({
    cursor_shape: "ring",
    fill_color: "#ffc800",
    fill_opacity: 0.35,
    stroke_color: "#ff9800",
    stroke_width: 6,
  });
}

/** 설정값으로 커서 DOM 노드를 만든다. (도형 / 이모지(고정·순환) / 이미지 모드) */
async function rendercursornode(s: AppSettings, character: string): Promise<Node> {
  if (iscycling(s)) {
    const img = document.createElement("img");
    img.src = characterurl(character);
    img.alt = "";
    img.draggable = false;
    return img;
  }
  if (s.cursor_mode === "emoji") {
    const emoji = s.emoji.trim() || "🐶";
    const svg = createSvgElement("svg", { viewBox: "0 0 100 100", overflow: "visible" });
    const text = createSvgElement("text", {
      x: "50",
      y: "50",
      "font-size": "80",
      "text-anchor": "middle",
      "dominant-baseline": "central",
    });
    text.textContent = emoji;
    svg.append(text);
    return svg;
  }
  if (s.cursor_mode === "image") {
    if (!s.image_file) {
      const host = document.createElement("span");
      replaceWithSvg(host, renderdefaultring());
      return host.firstChild ?? document.createTextNode("");
    }
    const img = document.createElement("img");
    img.src = await imageurl(s.image_file);
    img.alt = "";
    img.draggable = false;
    return img;
  }
  const host = document.createElement("span");
  replaceWithSvg(host, rendershape(s));
  return host.firstChild ?? document.createTextNode("");
}

const applyseq = new WeakMap<HTMLElement, number>();

/**
 * 커서 표시 요소에 설정값(마크업, 크기, 기준점)을 반영한다. (오버레이·미리보기 공용)
 * 이미지 모드에서 이미지가 없거나 로드에 실패하면 기본 링으로 대체한다. (V6)
 */
export async function applycursor(
  el: HTMLElement,
  s: AppSettings,
  character: string = CHARACTERS[0].id,
  onimageerror?: () => void,
): Promise<void> {
  const seq = (applyseq.get(el) ?? 0) + 1;
  applyseq.set(el, seq);

  const node = await rendercursornode(s, character);
  if (applyseq.get(el) !== seq) return;

  el.replaceChildren(node);
  el.style.setProperty("--cursor-size", `${s.cursor_size}px`);
  const usecenter = s.cursor_mode === "shape" || (s.cursor_mode === "image" && !s.image_file);
  el.dataset.hotspot = usecenter ? "center" : s.hotspot;

  if (s.cursor_mode === "image" && s.image_file) {
    const img = el.querySelector("img");
    img?.addEventListener(
      "error",
      () => {
        if (applyseq.get(el) !== seq) return;
        replaceWithSvg(el, renderdefaultring());
        el.dataset.hotspot = "center";
        onimageerror?.();
      },
      { once: true },
    );
  }
}
