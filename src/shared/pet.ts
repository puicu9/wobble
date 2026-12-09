import {
  buildkindpalette,
  renderaccessory,
  renderanimalparts,
  type PetAccessory,
  type PetPalette,
} from "./animals";
import { imageurl } from "./cursor";
import type { PetKind, PetSettings } from "./settings";

/** 잠잘 때만 보이는 Zzz (좌우 반전 영향을 받지 않도록 svg·img 밖에 둠) */
const ZZZ = `<span class="pet-zzz">Zz</span>`;

/** clipPath ID 충돌 방지용 시퀀스 (설정 썸네일 6종과 미리보기가 동시에 렌더될 수 있음) */
let clipseq = 0;

/** 종류별 꼬리 모양 (몸통 뒤쪽에서 시작하며 고양이·여우는 꼬리 끝 크림 무늬를 클리핑으로 깔끔히 채운다) */
function tail(kind: PetKind, p: PetPalette): string {
  if (kind === "cat") {
    const cid = `pet-tail-clip-${++clipseq}`;
    const shape =
      "M29 77 C17 79 9 71 10 58 C10.5 49 15 43 19.5 44.5 C23.5 46 22 52 18.5 56 C16 59 17.5 68 29 71 Z";
    return (
      `<defs><clipPath id="${cid}"><path d="${shape}" /></clipPath></defs>` +
      `<path d="${shape}" fill="${p.fur}" />` +
      `<path d="M7 40 H26 V56 Q16 53 7 57 Z" fill="${p.cream}" clip-path="url(#${cid})" />` +
      `<path d="${shape}" fill="none" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linecap="round" stroke-linejoin="round" />`
    );
  }
  if (kind === "fox") {
    const cid = `pet-tail-clip-${++clipseq}`;
    const shape =
      "M28 76 C12 82 1.5 69 3.5 53 C5 40 14.5 35 22 40 C27 44 25.5 55 23 62 C23 68 27 71 30 72 Z";
    return (
      `<defs><clipPath id="${cid}"><path d="${shape}" /></clipPath></defs>` +
      `<path d="${shape}" fill="${p.fur}" />` +
      `<path d="M0 32 H28 V52 L21 53 L16.5 49 L13.5 54 L9 50.5 L1 56 Z" fill="${p.cream}" clip-path="url(#${cid})" />` +
      `<path d="${shape}" fill="none" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linecap="round" stroke-linejoin="round" />`
    );
  }
  const tails: Record<"dog" | "rabbit" | "bear" | "panda", string> = {
    dog:
      `<path d="M28 74 C17 73 12 64 14 54 C15.5 47.5 21.5 48 22.5 53.5 C23 58 20.5 65 29 69 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path class="pet-fx-cheer" d="M9 57 Q7 51 11 46" fill="none" stroke="${p.ink}" stroke-width="${p.swmid}" stroke-linecap="round" />`,
    rabbit: `<path d="M25 75 C21 71 15 73 15 77 C11 79.5 11 85 15.5 86.5 C17.5 90 23.5 90 25.5 86 C27 82 27 77 25 75 Z" fill="${p.cream}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />`,
    bear: `<path d="M25 76 C18 74 14 79 16 84 C18 88 24 88 26 83 Z" fill="${p.furshade}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />`,
    panda: `<path d="M25 76 C18 74 14 79 16 84 C18 88 24 88 26 83 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />`,
  };
  return tails[kind];
}

/** 가까운 쪽 다리 (어깨 경계선 없이 몸통과 자연스럽게 이어지는 오픈 아웃라인 + 발가락 선) */
function nearleg(x: number, p: PetPalette, isfox: boolean, fill: string = p.fur): string {
  const outline = `M${x} 79 C${x - 0.8} 85.5 ${x - 0.3} 91.5 ${x + 1.4} 94.6 C${x + 2.8} 96.5 ${x + 8.3} 96.5 ${x + 9.4} 94 C${x + 10} 91 ${x + 8.5} 85 ${x + 7} 79`;
  const closed = `${outline} Q${x + 3.5} 77 ${x} 79 Z`;
  const sock = isfox
    ? `<path d="M${x + 0.3} 87.5 Q${x + 4.5} 89 ${x + 8.7} 87.5 L${x + 9.4} 94 C${x + 8.3} 96.5 ${x + 2.8} 96.5 ${x + 1.4} 94.6 Z" fill="${p.furdeep}" />`
    : "";
  return (
    `<path d="${closed}" fill="${fill}" />` +
    sock +
    `<path d="${outline}" fill="none" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linecap="round" stroke-linejoin="round" />` +
    `<path d="M${x + 6.4} 95.3 L${x + 6.4} 92.8" fill="none" stroke="${p.ink}" stroke-width="${p.swmid}" stroke-linecap="round" />`
  );
}

/** 먼 쪽 다리 (살짝 어두운 톤으로 앞뒤 원근감 분리) */
function farleg(x: number, p: PetPalette, isfox: boolean): string {
  const fill = isfox ? p.furdeep : p.farleg;
  return (
    `<path d="M${x} 80 C${x - 0.8} 86 ${x - 0.4} 91.5 ${x + 1.2} 94.2 C${x + 2.5} 96 ${x + 7.2} 96 ${x + 8.2} 93.8 C${x + 8.8} 91 ${x + 7.2} 85 ${x + 5.8} 80 Z" ` +
    `fill="${fill}" stroke="${p.ink}" stroke-width="${p.swfar}" stroke-linejoin="round" />`
  );
}

/** 판다 어깨띠 (어깨에서 앞다리로 이어지는 먹색 무늬, 몸통 밖으로 넘치지 않게 클리핑) */
function pandaband(torso: string, p: PetPalette): string {
  const cid = `pet-band-clip-${++clipseq}`;
  return (
    `<defs><clipPath id="${cid}"><path d="${torso}" /></clipPath></defs>` +
    `<path d="M44 55 C52 56 60 56 66 58 L60 94 L46 94 C46.5 80 45.5 66 44 55 Z" fill="${p.furdeep}" clip-path="url(#${cid})" />`
  );
}

/** 종별 몸통(배 무늬 + 턱 아래 은은한 음영 + 가슴털 포인트) */
function body(kind: PetKind, p: PetPalette): string {
  const torsopaths: Record<PetKind, string> = {
    cat: "M34 62 C23 64 20 75 24 84 C27 89.5 36 91 48 90.5 C59 90 66 85.5 66 75 C66 65 58 60 47 61 Z",
    dog: "M34 62 C23 64 20 75 24 84 C27 89.5 36 91 48 90.5 C59 90 66 85.5 66 75 C66 65 58 60 47 61 Z",
    rabbit: "M34 62 C23 65 21 76 25 85 C29 91 39 92 49 91 C59 90 65 84 64 74 C63 65 56 60 46 61 Z",
    bear: "M33 60 C21 63 19 76 23 85 C27 91 38 92 49 91.5 C61 91 68 85 67 74 C66 63 57 58 46 59 Z",
    fox: "M34 62 C23 64 20 75 24 84 C27 89.5 36 91 48 90.5 C59 90 66 85.5 66 75 C66 65 58 60 47 61 Z",
    panda: "M33 60 C21 63 19 76 23 85 C27 91 38 92 49 91.5 C61 91 68 85 67 74 C66 63 57 58 46 59 Z",
  };
  const torso = torsopaths[kind] ?? torsopaths.cat;
  const belly =
    kind === "panda"
      ? pandaband(torso, p)
      : kind === "bear"
      ? `<ellipse cx="53" cy="81" rx="11" ry="8.5" fill="${p.cream}" />`
      : `<path d="M40 89 C45 80 57 78 63 82 C61 87.5 52 90 40 89 Z" fill="${p.cream}" />`;
  const chesttuft =
    kind === "cat" || kind === "fox" || kind === "rabbit"
      ? `<path d="M51 64 C50 69 52.5 72.5 56.5 73 C58 70.5 60 72.5 62.5 70.5 C64.5 68 64 63.5 61 61 Z" fill="${p.cream}" stroke="${p.ink}" stroke-width="${p.swmid}" stroke-linejoin="round" />`
      : "";

  return (
    `<path d="${torso}" fill="${p.fur}" />` +
    belly +
    `<path d="M29 66.5 Q42 61.5 55 63.5" fill="none" stroke="${p.furhighlight}" stroke-width="2.4" stroke-linecap="round" opacity="0.42" />` +
    `<path d="M31 87.5 Q47 91 61 84.5" fill="none" stroke="${p.furshade}" stroke-width="3.2" stroke-linecap="round" opacity="0.45" />` +
    `<path d="M35 63 Q49 68 61 64" fill="none" stroke="${p.furshade}" stroke-width="4" stroke-linecap="round" opacity="0.6" />` +
    `<path d="${torso}" fill="none" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
    chesttuft
  );
}

/**
 * 펫 전신 SVG를 만든다. (3/4 반측면 몸통 + 모찌 머리, 오른쪽을 바라봄)
 * viewBox 바닥(y=100) 부근이 바닥선에 닿는다. 다리는 대각선 짝(a/b)으로 묶어 걷기 애니메이션에 사용한다.
 */
export function renderpet(kind: PetKind, color: string, accessory: PetAccessory = "none"): string {
  const p = buildkindpalette(kind, color);
  const isfox = kind === "fox";
  const nearfill = kind === "panda" ? p.furdeep : p.fur; // 판다 앞다리는 먹색
  const headacc = accessory !== "muffler" ? renderaccessory(kind, accessory, p) : "";
  const neckacc = accessory === "muffler" ? renderaccessory(kind, "muffler", p) : "";

  return (
    `<svg viewBox="0 0 100 100" overflow="visible">` +
    `<ellipse class="pet-shadow" cx="46" cy="96" rx="24" ry="4.2" />` +
    `<g class="pet-figure">` +
    `<g class="pet-tail">${tail(kind, p)}</g>` +
    // 뒤쪽(먼 쪽) 다리: 앞다리 b / 뒷다리 a
    `<g class="pet-leg pet-leg-b">${farleg(54, p, isfox)}</g>` +
    `<g class="pet-leg pet-leg-a">${farleg(32, p, isfox)}</g>` +
    body(kind, p) +
    // 앞쪽(가까운 쪽) 다리: 앞다리 a / 뒷다리 b
    `<g class="pet-leg pet-leg-a">${nearleg(48, p, isfox, nearfill)}</g>` +
    `<g class="pet-leg pet-leg-b">${nearleg(27, p, isfox, nearfill)}</g>` +
    `<g class="pet-head">${renderanimalparts(kind, color, p)}${headacc}</g>` +
    neckacc +
    `</g></svg>` +
    ZZZ
  );
}

/** 펫 설정으로 마크업을 만든다. (내 이미지는 업로드 파일, 파일이 없으면 기본 고양이) */
export async function renderpetsettings(pet: PetSettings, accessory?: PetAccessory): Promise<string> {
  if (pet.pet_kind === "image" && pet.pet_image_file) {
    return `<img class="pet-image" src="${await imageurl(pet.pet_image_file)}" alt="" draggable="false" />${ZZZ}`;
  }
  const resolved =
    accessory ?? (pet as PetSettings & { pet_accessory?: PetAccessory }).pet_accessory ?? "none";
  return renderpet(pet.pet_kind === "image" ? "cat" : pet.pet_kind, pet.pet_color, resolved);
}

const applyseq = new WeakMap<HTMLElement, number>();

/**
 * 펫 요소에 설정값 마크업을 반영한다. (펫 창·미리보기 공용)
 * 내 이미지 로드에 실패하면 기본 고양이로 대체하고 onimageerror를 호출한다. (V6)
 */
export async function applypetmarkup(
  el: HTMLElement,
  pet: PetSettings,
  onimageerror?: () => void,
  accessory?: PetAccessory,
): Promise<void> {
  const seq = (applyseq.get(el) ?? 0) + 1;
  applyseq.set(el, seq);

  const markup = await renderpetsettings(pet, accessory);
  if (applyseq.get(el) !== seq) return;

  const resolved =
    accessory ?? (pet as PetSettings & { pet_accessory?: PetAccessory }).pet_accessory ?? "none";
  el.innerHTML = markup;
  if (pet.pet_kind === "image" && pet.pet_image_file) {
    const img = el.querySelector<HTMLImageElement>("img.pet-image");
    img?.addEventListener(
      "error",
      () => {
        if (applyseq.get(el) !== seq) return;
        el.innerHTML = renderpet("cat", pet.pet_color, resolved);
        onimageerror?.();
      },
      { once: true },
    );
  }
}
