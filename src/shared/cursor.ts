import { convertFileSrc } from "@tauri-apps/api/core";
import { appDataDir, join } from "@tauri-apps/api/path";
import { CHARACTERS, characterurl, iscycling } from "./characters";
import type { AppSettings } from "./settings";

let cursordir: Promise<string> | undefined;

/** 저장된 커서·펫 이미지 파일명을 webview에서 읽을 수 있는 URL로 변환 */
export async function imageurl(file: string): Promise<string> {
  if (!cursordir) cursordir = appDataDir().then((dir) => join(dir, "cursors"));
  return convertFileSrc(await join(await cursordir, file));
}

/** HTML 특수문자 이스케이프 */
function escapehtml(value: string): string {
  return value.replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
}

/** 도형 모드 SVG (viewBox 중심 50,50이 실제 커서 위치) */
function rendershape(s: AppSettings): string {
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

/** 설정값으로 커서 마크업을 만든다. (도형 / 이모지(고정·순환) / 이미지 모드) */
async function rendercursor(s: AppSettings, character: string): Promise<string> {
  if (iscycling(s)) {
    return `<img src="${characterurl(character)}" alt="" draggable="false" />`;
  }
  if (s.cursor_mode === "emoji") {
    return (
      `<svg viewBox="0 0 100 100" overflow="visible">` +
      `<text x="50" y="50" font-size="80" text-anchor="middle" dominant-baseline="central">` +
      `${escapehtml(s.emoji)}</text></svg>`
    );
  }
  if (s.cursor_mode === "image" && s.image_file) {
    return `<img src="${await imageurl(s.image_file)}" alt="" draggable="false" />`;
  }
  return rendershape(s);
}

/** 커서 표시 요소에 설정값(마크업, 크기, 기준점)을 반영 (오버레이·미리보기 공통, character는 순환 모드에서 표시할 캐릭터 id) */
export async function applycursor(
  el: HTMLElement,
  s: AppSettings,
  character: string = CHARACTERS[0].id,
): Promise<void> {
  el.innerHTML = await rendercursor(s, character);
  el.style.setProperty("--cursor-size", `${s.cursor_size}px`);
  el.dataset.hotspot = s.cursor_mode === "shape" ? "center" : s.hotspot;
}
