import type { PetKind } from "./settings";

/** 기본 외곽 경계선 굵기 (viewBox 100 기준) */
const DEFAULT_STROKE = 1.8;

/** 펫 액세서리 종류 */
export type PetAccessory = "none" | "glasses" | "beret" | "muffler" | "headset";

/** 펫 SVG에서 공용으로 쓰는 따뜻한 손그림 색상·선 굵기 팔레트 */
export interface PetPalette {
  fur: string;
  ink: string;
  furshade: string;
  furdeep: string;
  furhighlight: string;
  farleg: string;
  cream: string;
  earpink: string;
  blush: string;
  nosepink: string;
  nosedark: string;
  tongue: string;
  sw: number;
  swfar: number;
  swmid: number;
  swfine: number;
}

/** #rrggbb 문자열을 [R, G, B] 배열로 변환 */
function hextorgb(hex: string): [number, number, number] {
  const value = parseInt(hex.slice(1), 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255];
}

/** [R, G, B] 값을 #rrggbb 문자열로 변환 */
function rgbtohex(r: number, g: number, b: number): string {
  return (
    "#" +
    [r, g, b]
      .map((c) => Math.max(0, Math.min(255, Math.round(c))).toString(16).padStart(2, "0"))
      .join("")
  );
}

/** 두 #rrggbb 색상을 t(0~1) 비율로 자연스럽게 섞는다 */
function mixcolor(hexa: string, hexb: string, t: number): string {
  const [r1, g1, b1] = hextorgb(hexa);
  const [r2, g2, b2] = hextorgb(hexb);
  return rgbtohex(r1 + (r2 - r1) * t, g1 + (g2 - g1) * t, b1 + (b2 - b1) * t);
}

/** #rrggbb 색상을 밝게(+) 또는 어둡게(-) 조정한다. (amount: -1 ~ 1) */
export function shadecolor(hex: string, amount: number): string {
  const [r, g, b] = hextorgb(hex);
  return rgbtohex(
    amount < 0 ? r * (1 + amount) : r + (255 - r) * amount,
    amount < 0 ? g * (1 + amount) : g + (255 - g) * amount,
    amount < 0 ? b * (1 + amount) : b + (255 - b) * amount,
  );
}

/** 털 색상에 어우러지는 따뜻한 에스프레소 선화·음영·크림 팔레트를 만든다. */
export function buildpetpalette(color: string, strokewidth: number = DEFAULT_STROKE): PetPalette {
  const sw = Number(strokewidth);
  return {
    fur: color,
    ink: mixcolor(color, "#38261D", 0.78),
    furshade: mixcolor(color, "#3F2316", 0.16),
    furdeep: mixcolor(color, "#361E14", 0.36),
    furhighlight: mixcolor(color, "#FFFFFF", 0.35),
    farleg: mixcolor(color, "#3B2216", 0.19),
    cream: mixcolor(color, "#FFF7EC", 0.9),
    earpink: mixcolor(color, "#FFAEBE", 0.8),
    blush: "#FF8B9C",
    nosepink: "#F28B9C",
    nosedark: "#3B2820",
    tongue: "#F38388",
    sw: +sw.toFixed(2),
    swfar: +(sw * 0.92).toFixed(2),
    swmid: +Math.max(1.15, sw * 0.68).toFixed(2),
    swfine: +Math.max(0.95, sw * 0.52).toFixed(2),
  };
}

/** 판다 흰 털 색 (털 색상 설정과 무관하게 고정) */
const PANDA_FUR = "#F7F4EF";

/** 종류에 맞는 팔레트를 만든다. 판다는 흰 털 + 먹색 무늬로 고정하고, 나머지는 털 색상을 따른다. */
export function buildkindpalette(kind: PetKind, color: string): PetPalette {
  if (kind !== "panda") return buildpetpalette(color);
  return {
    ...buildpetpalette(PANDA_FUR),
    ink: "#2E2624", // 선·눈은 무늬보다 진하게 해 눈동자가 묻히지 않게
    furdeep: "#4A403C", // 귀·눈 무늬·앞다리·어깨띠
    farleg: "#3B3330", // 먼 쪽 다리는 한 톤 더 어둡게
  };
}

/** 종별 코·눈·입과 상태별 표정 레이어(대기 깜빡임·잠자기·환호·어지러움·잡힘) */
function renderexpressions(kind: PetKind, p: PetPalette): string {
  const isbear = kind === "bear";
  const isround = isbear || kind === "panda"; // 곰·판다는 둥근 주둥이 위치 공유
  const isfox = kind === "fox";
  const eyey = 45.2;
  const nosey = isround ? 50.2 : 51.2;
  const mouthx = kind === "dog" ? 63.5 : 61.5;
  const mouthy = isround ? 55 : 54.8;
  const eyestroke = +Math.max(1.6, p.sw * 0.95).toFixed(2);
  const mouthstroke = +Math.max(1.35, p.sw * 0.8).toFixed(2);

  // 종별 코 모양
  const noses: Record<PetKind, string> = {
    cat: `<path d="M59.8 50.4 Q61.8 49.4 63.8 50.4 Q62.8 52.8 61.8 53 Q60.8 52.8 59.8 50.4 Z" fill="${p.nosepink}" stroke="${p.ink}" stroke-width="${p.swfine}" stroke-linejoin="round" />`,
    rabbit: `<ellipse cx="61.6" cy="50.8" rx="2.3" ry="1.7" fill="${p.nosepink}" />`,
    dog:
      `<ellipse cx="64.5" cy="50.3" rx="3.9" ry="2.7" fill="${p.nosedark}" />` +
      `<circle cx="63.3" cy="49.5" r="0.9" fill="#ffffff" opacity="0.8" />`,
    bear:
      `<ellipse cx="61.8" cy="49.8" rx="4.2" ry="3" fill="${p.nosedark}" />` +
      `<circle cx="60.6" cy="48.9" r="0.95" fill="#ffffff" opacity="0.7" />`,
    panda:
      `<ellipse cx="61.8" cy="49.8" rx="4.2" ry="3" fill="${p.ink}" />` +
      `<circle cx="60.6" cy="48.9" r="0.95" fill="#ffffff" opacity="0.7" />`,
    fox:
      `<ellipse cx="62.4" cy="51.2" rx="3.4" ry="2.4" fill="${p.nosedark}" />` +
      `<circle cx="61.3" cy="50.4" r="0.85" fill="#ffffff" opacity="0.75" />`,
  };

  // 3/4 시점에 맞춰 먼 쪽(오른쪽) 눈을 살짝 좁게 표현
  const leftrx = isbear ? 3.3 : 3.7;
  const leftry = isbear ? 3.9 : isfox ? 4.0 : 4.4;
  const rightrx = +(leftrx * 0.9).toFixed(2);
  const rightry = +(leftry * 0.96).toFixed(2);

  const foxlashes = isfox
    ? `<path d="M44.5 43.2 Q47.5 40.5 51.5 41.8 M67.2 41.6 Q70.8 40.2 74 42.8" fill="none" stroke="${p.ink}" stroke-width="${mouthstroke}" stroke-linecap="round" />`
    : "";

  // 판다 눈 무늬: 바깥 아래로 처진 타원 (눈·하이라이트보다 먼저 그림)
  const pandapatches =
    kind === "panda"
      ? `<ellipse cx="47.2" cy="46.4" rx="6.3" ry="7.6" transform="rotate(28 47.2 46.4)" fill="${p.furdeep}" />` +
        `<ellipse cx="71.3" cy="46" rx="5.5" ry="7" transform="rotate(-28 71.3 46)" fill="${p.furdeep}" />`
      : "";

  const normaleyes =
    `<g class="pet-expr-normal pet-eyes-blink">` +
    `<ellipse cx="48.5" cy="${eyey}" rx="${leftrx}" ry="${leftry}" fill="${p.ink}" />` +
    `<ellipse cx="70.5" cy="${eyey - 0.3}" rx="${rightrx}" ry="${rightry}" fill="${p.ink}" />` +
    `<circle cx="47.4" cy="${eyey - 1.5}" r="1.4" fill="#ffffff" />` +
    `<circle cx="69.6" cy="${eyey - 1.7}" r="1.25" fill="#ffffff" />` +
    foxlashes +
    `</g>`;

  const sleepeyes =
    `<g class="pet-expr-sleep">` +
    `<path d="M44.5 45.2 Q48.5 48.6 52.5 45.2" fill="none" stroke="${p.ink}" stroke-width="${eyestroke}" stroke-linecap="round" />` +
    `<path d="M67 44.9 Q70.5 48.1 74 44.9" fill="none" stroke="${p.ink}" stroke-width="${eyestroke}" stroke-linecap="round" />` +
    `</g>`;

  const happyeyes =
    `<g class="pet-expr-happy">` +
    `<path d="M44.5 46 Q48.5 40.5 52.5 46" fill="none" stroke="${p.ink}" stroke-width="${eyestroke}" stroke-linecap="round" />` +
    `<path d="M67 45.7 Q70.5 40.5 74 45.7" fill="none" stroke="${p.ink}" stroke-width="${eyestroke}" stroke-linecap="round" />` +
    `</g>`;

  const dizzyeyes =
    `<g class="pet-expr-dizzy">` +
    `<path d="M45 42.5 L51.5 45.3 L45 48.2" fill="none" stroke="${p.ink}" stroke-width="${eyestroke}" stroke-linecap="round" stroke-linejoin="round" />` +
    `<path d="M73.5 42.3 L67.5 45 L73.5 47.8" fill="none" stroke="${p.ink}" stroke-width="${eyestroke}" stroke-linecap="round" stroke-linejoin="round" />` +
    `</g>`;

  // 생각 중: 위쪽 응시 눈동자 + 살짝 갸웃 눈썹 + 작은 물결 입
  const thinkingexpr =
    `<g class="pet-expr-thinking">` +
    `<ellipse cx="48.5" cy="${eyey - 0.4}" rx="${leftrx}" ry="${leftry}" fill="${p.ink}" />` +
    `<ellipse cx="70.5" cy="${eyey - 0.7}" rx="${rightrx}" ry="${rightry}" fill="${p.ink}" />` +
    `<circle cx="49.6" cy="${eyey - 2.1}" r="1.35" fill="#ffffff" />` +
    `<circle cx="71.4" cy="${eyey - 2.3}" r="1.2" fill="#ffffff" />` +
    `<path d="M44.5 39.2 Q48.5 37.8 52.2 39.4 M67.2 39.2 Q70.5 38.2 73.8 39.6" fill="none" stroke="${p.ink}" stroke-width="${p.swfine}" stroke-linecap="round" />` +
    `<path d="M${mouthx - 2.6} ${mouthy + 1.4} Q${mouthx} ${mouthy + 0.2} ${mouthx + 2.6} ${mouthy + 1.4}" fill="none" stroke="${p.ink}" stroke-width="${mouthstroke}" stroke-linecap="round" />` +
    `</g>`;

  // 집중: 또렷한 눈매 + 살짝 모은 눈썹 + 다문 입
  const focusexpr =
    `<g class="pet-expr-focus">` +
    `<ellipse cx="48.5" cy="${eyey + 0.3}" rx="${leftrx}" ry="${+(leftry * 0.74).toFixed(2)}" fill="${p.ink}" />` +
    `<ellipse cx="70.5" cy="${eyey}" rx="${rightrx}" ry="${+(rightry * 0.74).toFixed(2)}" fill="${p.ink}" />` +
    `<circle cx="47.8" cy="${eyey - 0.7}" r="1.25" fill="#ffffff" />` +
    `<circle cx="69.8" cy="${eyey - 0.9}" r="1.1" fill="#ffffff" />` +
    `<path d="M44.2 39.8 L52.5 41.5 M74.2 39.6 L66.8 41.3" fill="none" stroke="${p.ink}" stroke-width="${mouthstroke}" stroke-linecap="round" />` +
    `<path d="M${mouthx - 3} ${mouthy + 1.2} Q${mouthx} ${mouthy + 2} ${mouthx + 3} ${mouthy + 1.2}" fill="none" stroke="${p.ink}" stroke-width="${mouthstroke}" stroke-linecap="round" />` +
    `</g>`;

  // 기지개: 편안한 실눈 + 개운한 미소
  const stretchexpr =
    `<g class="pet-expr-stretch">` +
    `<path d="M44.5 45.2 Q48.5 42.2 52.5 45.2" fill="none" stroke="${p.ink}" stroke-width="${eyestroke}" stroke-linecap="round" />` +
    `<path d="M67 44.9 Q70.5 42.0 74 44.9" fill="none" stroke="${p.ink}" stroke-width="${eyestroke}" stroke-linecap="round" />` +
    `<path d="M${mouthx - 3} ${mouthy + 0.8} Q${mouthx} ${mouthy + 3.8} ${mouthx + 3} ${mouthy + 0.8}" fill="none" stroke="${p.ink}" stroke-width="${mouthstroke}" stroke-linecap="round" />` +
    `</g>`;

  const mouthw =
    `<g class="pet-mouth-normal">` +
    `<path d="M${mouthx} ${nosey + 1.5} L${mouthx} ${mouthy} M${mouthx} ${mouthy} Q${mouthx - 3.2} ${mouthy + 3.2} ${mouthx - 6.2} ${mouthy + 0.8} M${mouthx} ${mouthy} Q${mouthx + 3.2} ${mouthy + 3.2} ${mouthx + 5.8} ${mouthy + 0.8}" fill="none" stroke="${p.ink}" stroke-width="${mouthstroke}" stroke-linecap="round" stroke-linejoin="round" />` +
    `</g>`;

  const mouthhappy =
    `<g class="pet-expr-happy">` +
    `<path d="M${mouthx - 4.8} ${mouthy + 0.2} Q${mouthx} ${mouthy + 6.5} ${mouthx + 4.8} ${mouthy + 0.2} Z" fill="${p.tongue}" stroke="${p.ink}" stroke-width="${mouthstroke}" stroke-linejoin="round" />` +
    `</g>`;

  const mouthheld =
    `<g class="pet-expr-held">` +
    `<ellipse cx="${mouthx}" cy="${mouthy + 2.2}" rx="2.4" ry="2.8" fill="${p.tongue}" stroke="${p.ink}" stroke-width="${mouthstroke}" />` +
    `</g>`;

  const cheeks =
    `<ellipse cx="40.5" cy="52.5" rx="4.6" ry="2.9" fill="${p.blush}" opacity="0.45" />` +
    `<ellipse cx="75.8" cy="51.2" rx="3.8" ry="2.6" fill="${p.blush}" opacity="0.45" />`;

  const dogbrows =
    kind === "dog"
      ? `<ellipse cx="48.5" cy="37.2" rx="2.5" ry="1.5" fill="${p.cream}" />` +
        `<ellipse cx="70" cy="36.9" rx="2.2" ry="1.4" fill="${p.cream}" />`
      : "";

  const whiskers =
    kind === "cat"
      ? `<path d="M22 48.5 Q29 48.8 34 50.2 M21 54.5 Q28 54 34 54.2 M78 49 Q84 48.2 89 47.5 M78 53 Q84 53.2 89 54" fill="none" stroke="${p.ink}" stroke-width="${p.swfine}" stroke-linecap="round" opacity="0.75" />`
      : "";

  const cheerfx =
    `<g class="pet-fx-cheer">` +
    `<path d="M84 22 L85.5 25.5 L89 27 L85.5 28.5 L84 32 L82.5 28.5 L79 27 L82.5 25.5 Z" fill="#FFD166" stroke="${p.ink}" stroke-width="${p.swfine}" stroke-linejoin="round" />` +
    `<circle cx="20" cy="24" r="2.2" fill="#FF8B9C" />` +
    `</g>`;

  const dashfx =
    `<g class="pet-fx-dash">` +
    `<path d="M6 42 L17 42 M3 50 L15 50 M8 58 L18 58" fill="none" stroke="${p.ink}" stroke-width="${mouthstroke}" stroke-linecap="round" opacity="0.55" />` +
    `</g>`;

  const thinkingfx =
    `<g class="pet-fx-thinking">` +
    `<circle cx="79.5" cy="30.5" r="1.4" fill="#FFFDF9" stroke="${p.ink}" stroke-width="${p.swfine}" />` +
    `<circle cx="83.5" cy="25.5" r="2.1" fill="#FFFDF9" stroke="${p.ink}" stroke-width="${p.swfine}" />` +
    `<rect x="78" y="9.5" width="19.5" height="12" rx="6" fill="#FFFDF9" stroke="${p.ink}" stroke-width="${p.swfine}" />` +
    `<circle cx="83.5" cy="15.5" r="1.15" fill="${p.ink}" />` +
    `<circle cx="87.7" cy="15.5" r="1.15" fill="${p.ink}" />` +
    `<circle cx="91.9" cy="15.5" r="1.15" fill="${p.ink}" />` +
    `</g>`;

  const focusfx =
    `<g class="pet-fx-focus">` +
    `<path d="M85 18 L86.3 21.3 L89.6 22.6 L86.3 23.9 L85 27.2 L83.7 23.9 L80.4 22.6 L83.7 21.3 Z" fill="#FFA53D" stroke="${p.ink}" stroke-width="${p.swfine}" stroke-linejoin="round" />` +
    `<path d="M91.5 28.5 L92.3 30.3 L94.1 31.1 L92.3 31.9 L91.5 33.7 L90.7 31.9 L88.9 31.1 L90.7 30.3 Z" fill="#FFD166" />` +
    `</g>`;

  const stretchfx =
    `<g class="pet-fx-stretch">` +
    `<path d="M13 35 Q16.5 30 20.5 33.5 M82.5 32 Q86 27.5 89.5 31" fill="none" stroke="#FFA53D" stroke-width="${p.swmid}" stroke-linecap="round" />` +
    `</g>`;

  return (
    pandapatches +
    cheeks +
    dogbrows +
    normaleyes +
    sleepeyes +
    happyeyes +
    dizzyeyes +
    thinkingexpr +
    focusexpr +
    stretchexpr +
    `<g class="pet-expr-normal">${mouthw}</g>` +
    `<g class="pet-expr-sleep"><path d="M${mouthx - 2.5} ${mouthy + 1} Q${mouthx} ${mouthy + 2.8} ${mouthx + 2.5} ${mouthy + 1}" fill="none" stroke="${p.ink}" stroke-width="${mouthstroke}" stroke-linecap="round" /></g>` +
    `<g class="pet-expr-dizzy"><path d="M${mouthx - 4.5} ${mouthy + 1.8} Q${mouthx - 2} ${mouthy - 0.5} ${mouthx} ${mouthy + 1.8} Q${mouthx + 2} ${mouthy + 4} ${mouthx + 4.5} ${mouthy + 1.8}" fill="none" stroke="${p.ink}" stroke-width="${mouthstroke}" stroke-linecap="round" /></g>` +
    mouthhappy +
    mouthheld +
    (noses[kind] ?? noses.cat) +
    whiskers +
    cheerfx +
    dashfx +
    thinkingfx +
    focusfx +
    stretchfx
  );
}

/**
 * 3/4 반측면 모찌형 동물 머리 파츠(svg 태그 제외)를 만든다.
 * 전신 SVG(100x100 viewBox)의 머리 위치에 맞춰 그려져 별도 축소 변환 없이 얹는다.
 */
export function renderanimalparts(kind: PetKind, color: string, palette?: PetPalette): string {
  const p = palette ?? buildkindpalette(kind, color);
  const mochihead =
    "M54 21 C68.5 21 78 28.5 80 41 C82 51 79.5 59.5 71.5 64 C64.5 67.5 45 67.5 35.5 64 C25.5 59.5 24 49.5 27 39 C30 27.5 40 21 54 21 Z";
  const foxhead =
    "M54 21 C68 21 78 28.5 80 41 L82.8 45.2 L79.5 48 L81.4 52.5 L77.5 55.5 C75 60.5 71.5 63.2 68.8 64.3 C61.8 67.5 45 67.5 35.5 64 C30.5 62 27 59 24.5 55.5 L21 52 L24 48 L21.5 44.5 L26 40.5 C29.5 28 39.5 21 54 21 Z";
  const foxmask =
    "M24 48 Q40 47.5 52.5 54 Q60 57.5 68 54 Q75 49 79.5 48 L81.4 52.5 L77.5 55.5 C75 60.5 71.5 63.2 68.8 64.3 C61.8 67.5 45 67.5 35.5 64 C30.5 62 27 59 24.5 55.5 L21 52 Z";

  const headhighlight =
    `<path d="M38 27.5 Q53 22 67 26.5" fill="none" stroke="${p.furhighlight}" stroke-width="2.4" stroke-linecap="round" opacity="0.45" />` +
    `<ellipse cx="33" cy="48.5" rx="2.5" ry="1.35" transform="rotate(-18 33 48.5)" fill="${p.furhighlight}" opacity="0.35" />`;
  const catheadhighlight =
    `<path d="M35.5 28.5 Q42 24 48.5 24" fill="none" stroke="${p.furhighlight}" stroke-width="2.3" stroke-linecap="round" opacity="0.45" />` +
    `<ellipse cx="33" cy="48.5" rx="2.5" ry="1.35" transform="rotate(-18 33 48.5)" fill="${p.furhighlight}" opacity="0.35" />`;

  const parts: Record<PetKind, string> = {
    cat:
      `<path d="M61 23 C65 11 71 7 75.5 9.5 C79.5 12 79 23 77 32 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path d="M64.5 23 C67 16 71 13 74 14.2 C76.2 15.8 76 22 74.2 27 Z" fill="${p.earpink}" />` +
      `<path d="M64 19 Q67.5 12 72.5 11" fill="none" stroke="${p.furhighlight}" stroke-width="1.6" stroke-linecap="round" opacity="0.45" />` +
      `<path d="M30 33 C27 18 29 8.5 34.5 8 C40 7.5 46 16 49 23 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path d="M32.8 29 C31.5 19.5 32.8 13.5 35.8 13.2 C38.8 13 42.8 18 44.5 22.5 Z" fill="${p.earpink}" />` +
      `<path d="M31.5 24 Q32 14 35.5 11" fill="none" stroke="${p.furhighlight}" stroke-width="1.6" stroke-linecap="round" opacity="0.45" />` +
      `<path d="${mochihead}" fill="${p.fur}" />` +
      catheadhighlight +
      `<path d="M52 22.5 L51.5 28 M58 21.5 L58 28.5 M64 22.5 L63.5 27.5" fill="none" stroke="${p.furshade}" stroke-width="2.2" stroke-linecap="round" opacity="0.85" />` +
      `<path d="${mochihead}" fill="none" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      renderexpressions("cat", p),
    dog:
      // 오른쪽 쫑긋 귀 + 왼쪽 반접힘 귀(누룽이 감성 비대칭 실루엣)
      `<path d="M61 23 C65 11 72 7 76.5 11 C80 15 78 26 75 32 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path d="M64.5 23 C67.2 16 71.5 13 74.2 15 C76 17 75.5 23 73.5 27 Z" fill="${p.earpink}" />` +
      `<path d="M64.5 19 Q68 12.5 73 12" fill="none" stroke="${p.furhighlight}" stroke-width="1.6" stroke-linecap="round" opacity="0.45" />` +
      `<path d="${mochihead}" fill="${p.fur}" />` +
      headhighlight +
      `<path d="M51 51 C51 45 73 45 76 53 C77.5 59.5 69 64.5 59.5 63.5 C52 62.5 49.5 57 51 51 Z" fill="${p.cream}" />` +
      `<path d="${mochihead}" fill="none" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      renderexpressions("dog", p) +
      `<path d="M32 25 C22 21 13.5 27.5 15 38.5 C16 45.5 23 46.5 27.5 39.5 C30 35.5 31 30.5 32 25 Z" fill="${p.furshade}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path d="M26 30 C21.5 29.5 19.5 33 20.5 38" fill="none" stroke="${p.ink}" stroke-width="${p.swfine}" stroke-linecap="round" opacity="0.45" />`,
    rabbit:
      `<path d="M59 23 C58.5 9 63 1.5 68.5 2.5 C73.5 3.5 72.5 17 67 25 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path d="M61.8 22 C61.8 12 64.8 7 68 7.8 C70.2 8.8 69.5 16.8 66 23 Z" fill="${p.earpink}" />` +
      `<path d="M61.2 17 Q62.5 8 66.5 5.5" fill="none" stroke="${p.furhighlight}" stroke-width="1.5" stroke-linecap="round" opacity="0.45" />` +
      `<path d="M41 24 C35 11 26.5 3.5 22 7 C18 10.5 23.5 23 33 29 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path d="M38 24 C33.5 14.5 28.5 9.8 25.8 11.8 C23.8 13.8 27.5 21.8 34 26.5 Z" fill="${p.earpink}" />` +
      `<path d="M28 18 Q23 11.5 23.5 8.5" fill="none" stroke="${p.furhighlight}" stroke-width="1.5" stroke-linecap="round" opacity="0.45" />` +
      `<path d="${mochihead}" fill="${p.fur}" />` +
      headhighlight +
      `<path d="${mochihead}" fill="none" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      renderexpressions("rabbit", p),
    bear:
      `<path d="M62 23 C63.5 15 71 11.5 77 15.5 C81.5 19 80 27.5 76 31 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<circle cx="72" cy="22" r="4.5" fill="${p.furdeep}" />` +
      `<path d="M65.5 18.5 Q69.5 14.5 74.5 16.5" fill="none" stroke="${p.furhighlight}" stroke-width="1.5" stroke-linecap="round" opacity="0.45" />` +
      `<path d="M26 32 C20.5 24 24 13.5 32.5 13 C40 12.5 43.5 19.5 41 25 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<circle cx="32.5" cy="21.8" r="5" fill="${p.furdeep}" />` +
      `<path d="M27.5 20.5 Q30 15.5 35.5 15.8" fill="none" stroke="${p.furhighlight}" stroke-width="1.5" stroke-linecap="round" opacity="0.45" />` +
      `<path d="${mochihead}" fill="${p.fur}" />` +
      headhighlight +
      `<ellipse cx="61.5" cy="55.6" rx="11" ry="7.6" fill="${p.cream}" />` +
      `<path d="${mochihead}" fill="none" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      renderexpressions("bear", p),
    panda:
      // 귀 전체를 먹색으로
      `<path d="M62 23 C63.5 15 71 11.5 77 15.5 C81.5 19 80 27.5 76 31 Z" fill="${p.furdeep}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path d="M65.5 18.5 Q69.5 14.8 74.5 16.8" fill="none" stroke="#6E625D" stroke-width="1.5" stroke-linecap="round" opacity="0.45" />` +
      `<path d="M26 32 C20.5 24 24 13.5 32.5 13 C40 12.5 43.5 19.5 41 25 Z" fill="${p.furdeep}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path d="M27.5 20.5 Q30 15.8 35.5 16" fill="none" stroke="#6E625D" stroke-width="1.5" stroke-linecap="round" opacity="0.45" />` +
      `<path d="${mochihead}" fill="${p.fur}" />` +
      headhighlight +
      `<path d="${mochihead}" fill="none" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      renderexpressions("panda", p),
    fox:
      `<path d="M61 23 C65 11 72 4 77.5 6.5 C82 9 80 22 77 32 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path d="M64.5 23 C67.5 15 72 10.5 75.2 11.8 C77.5 13.5 77 21.5 74.5 27 Z" fill="${p.furdeep}" />` +
      `<path d="M69 24 Q71.5 19 74 22" fill="none" stroke="${p.cream}" stroke-width="${p.swmid}" stroke-linecap="round" />` +
      `<path d="M64 18 Q68 9.5 73.5 8.5" fill="none" stroke="${p.furhighlight}" stroke-width="1.6" stroke-linecap="round" opacity="0.45" />` +
      `<path d="M30 34 C26 17.5 28 5 34.5 4 C40.5 3.5 46.5 15 49 23 Z" fill="${p.fur}" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      `<path d="M32.5 29 C30.5 18 32 10.5 35.5 10 C39 9.5 43.2 16.5 44.8 22.5 Z" fill="${p.furdeep}" />` +
      `<path d="M35.5 25 Q37.5 20 40.5 23" fill="none" stroke="${p.cream}" stroke-width="${p.swmid}" stroke-linecap="round" />` +
      `<path d="M31.5 23 Q32 11 35.5 7.5" fill="none" stroke="${p.furhighlight}" stroke-width="1.6" stroke-linecap="round" opacity="0.45" />` +
      `<path d="${foxhead}" fill="${p.fur}" />` +
      `<path d="${foxmask}" fill="${p.cream}" />` +
      headhighlight +
      `<path d="${foxhead}" fill="none" stroke="${p.ink}" stroke-width="${p.sw}" stroke-linejoin="round" />` +
      renderexpressions("fox", p),
  };

  return parts[kind] ?? parts.cat;
}

/** 종별 액세서리 앵커 오프셋 테이블 */
interface AccessoryAnchor {
  glasses: { dx: number; dy: number };
  beret: { x: number; y: number; scale: number; rotate: number };
  muffler: { x: number; y: number; scale: number };
  headset: { bandDy: number; bandScale: number; earDy: number };
}

const ACCESSORY_ANCHORS: Record<PetKind, AccessoryAnchor> = {
  cat: {
    glasses: { dx: 0, dy: 0 },
    beret: { x: 52, y: 20, scale: 1, rotate: -10 },
    muffler: { x: 52, y: 64.5, scale: 1 },
    headset: { bandDy: 0, bandScale: 1, earDy: 0 },
  },
  dog: {
    glasses: { dx: 0, dy: 0 },
    beret: { x: 52, y: 20, scale: 1, rotate: -10 },
    muffler: { x: 52, y: 64.5, scale: 1 },
    headset: { bandDy: 0, bandScale: 1, earDy: 0.5 },
  },
  rabbit: {
    glasses: { dx: 0, dy: 0 },
    beret: { x: 51, y: 19.5, scale: 0.82, rotate: -6 },
    muffler: { x: 52, y: 64.5, scale: 1 },
    headset: { bandDy: -1.5, bandScale: 0.94, earDy: 0 },
  },
  bear: {
    glasses: { dx: 0, dy: 0.2 },
    beret: { x: 52, y: 19.5, scale: 1.04, rotate: -10 },
    muffler: { x: 52, y: 64.5, scale: 1.06 },
    headset: { bandDy: -0.5, bandScale: 1.02, earDy: 0 },
  },
  fox: {
    glasses: { dx: 0, dy: 0 },
    beret: { x: 52, y: 20, scale: 1, rotate: -10 },
    muffler: { x: 52, y: 64.5, scale: 1 },
    headset: { bandDy: 0, bandScale: 1, earDy: 0 },
  },
  panda: {
    glasses: { dx: 0, dy: 0.2 },
    beret: { x: 52, y: 19.5, scale: 1.04, rotate: -10 },
    muffler: { x: 52, y: 64.5, scale: 1.06 },
    headset: { bandDy: -0.5, bandScale: 1.02, earDy: 0 },
  },
};

/** 종별 머리/귀/목 앵커에 맞춘 액세서리 SVG 파츠를 만든다. */
export function renderaccessory(kind: PetKind, accessory: PetAccessory, palette: PetPalette): string {
  if (accessory === "none") return "";
  const a = ACCESSORY_ANCHORS[kind] ?? ACCESSORY_ANCHORS.cat;
  const p = palette;

  if (accessory === "glasses") {
    const { dx, dy } = a.glasses;
    const rim = "#6B4423";
    return (
      `<g class="pet-accessory pet-accessory-glasses" transform="translate(${dx} ${dy})">` +
      `<path d="M41.3 44.2 L28.5 41.2" fill="none" stroke="${rim}" stroke-width="${p.swmid}" stroke-linecap="round" />` +
      `<path d="M55.6 44.6 Q59.6 43.2 63.9 44.4" fill="none" stroke="${rim}" stroke-width="${p.swmid}" stroke-linecap="round" />` +
      `<circle cx="48.5" cy="45.2" r="7.2" fill="#FFFDF9" fill-opacity="0.2" stroke="${rim}" stroke-width="${p.swmid}" />` +
      `<circle cx="70.5" cy="44.9" r="6.6" fill="#FFFDF9" fill-opacity="0.2" stroke="${rim}" stroke-width="${p.swmid}" />` +
      `<g class="pet-glasses-glint">` +
      `<path d="M44.5 42.2 L47.2 39.8 M46.4 43.8 L48.2 42.2" fill="none" stroke="#FFFFFF" stroke-width="1.15" stroke-linecap="round" opacity="0.72" />` +
      `<path d="M67.2 42.0 L69.6 39.8" fill="none" stroke="#FFFFFF" stroke-width="1.15" stroke-linecap="round" opacity="0.72" />` +
      `</g>` +
      `</g>`
    );
  }

  if (accessory === "beret") {
    const { x, y, scale, rotate } = a.beret;
    return (
      `<g class="pet-accessory pet-accessory-beret" transform="translate(${x} ${y}) rotate(${rotate}) scale(${scale})">` +
      `<path d="M-15 3 C-17 -5 -9 -11 1 -11 C11 -11 17 -6 15 3 C10 5 -10 5 -15 3 Z" fill="#F28A12" stroke="${p.ink}" stroke-width="${p.swmid}" stroke-linejoin="round" />` +
      `<path d="M-8 -7.5 Q1 -9.5 9 -6.5" fill="none" stroke="#FFA53D" stroke-width="2.1" stroke-linecap="round" opacity="0.75" />` +
      `<path d="M-13.5 3 Q0 5.5 13.5 3" fill="none" stroke="#FFF4E3" stroke-width="2.2" stroke-linecap="round" />` +
      `<path d="M-1 -11 C-1 -13.8 1.8 -14.2 2.4 -11" fill="none" stroke="${p.ink}" stroke-width="${p.swmid}" stroke-linecap="round" />` +
      `</g>`
    );
  }

  if (accessory === "muffler") {
    const { x, y, scale } = a.muffler;
    return (
      `<g class="pet-accessory pet-accessory-muffler" transform="translate(${x} ${y}) scale(${scale})">` +
      `<g class="pet-muffler-tail">` +
      `<path d="M5 1.5 L12.5 12.5 Q10.5 15 6.5 14 L1 3.5 Z" fill="#E0760A" stroke="${p.ink}" stroke-width="${p.swmid}" stroke-linejoin="round" />` +
      `<path d="M6.8 9.2 L10.6 9.8" fill="none" stroke="#FFF4E3" stroke-width="1.6" stroke-linecap="round" />` +
      `</g>` +
      `<path d="M-17 -2.5 C-9 2.5 9 2.5 16.5 -2.5 C18 0.5 17 4.5 14 5.5 C5 8 -6 8 -14.5 5.5 C-17.5 4.2 -18 0.5 -17 -2.5 Z" fill="#F28A12" stroke="${p.ink}" stroke-width="${p.swmid}" stroke-linejoin="round" />` +
      `<path d="M-10 2.5 Q0 4.8 10 2.5" fill="none" stroke="#FFF4E3" stroke-width="1.5" stroke-linecap="round" opacity="0.9" />` +
      `</g>`
    );
  }

  // headset
  const { bandDy, bandScale, earDy } = a.headset;
  return (
    `<g class="pet-accessory pet-accessory-headset">` +
    `<g transform="translate(53 21) scale(${bandScale}) translate(-53 ${-21 + bandDy})">` +
    `<path d="M28.5 39 C29 15.5 76 15.5 77.5 38" fill="none" stroke="#3D312B" stroke-width="3.6" stroke-linecap="round" />` +
    `<path d="M40 20.5 Q53 16.5 66 20.5" fill="none" stroke="#F28A12" stroke-width="2" stroke-linecap="round" />` +
    `</g>` +
    `<g transform="translate(0 ${earDy})">` +
    `<ellipse cx="78" cy="43" rx="3.4" ry="5.4" fill="#3D312B" stroke="${p.ink}" stroke-width="${p.swfine}" />` +
    `<ellipse cx="78.6" cy="43" rx="1.6" ry="3.2" fill="#F28A12" />` +
    `<ellipse cx="28" cy="44" rx="5" ry="7" fill="#3D312B" stroke="${p.ink}" stroke-width="${p.swmid}" />` +
    `<ellipse cx="27.4" cy="44" rx="2.6" ry="4.4" fill="#F28A12" />` +
    `<path d="M28.5 49.5 Q34 57 46 56.2" fill="none" stroke="#3D312B" stroke-width="${p.swmid}" stroke-linecap="round" />` +
    `<circle cx="47" cy="56.2" r="2" fill="#F28A12" stroke="${p.ink}" stroke-width="${p.swfine}" />` +
    `</g>` +
    `</g>`
  );
}

/** 동물 얼굴 SVG를 만든다. (viewBox 중심에 맞춰 배치) */
export function renderanimal(kind: PetKind, color: string): string {
  return `<svg viewBox="0 0 100 100" overflow="visible"><g transform="translate(0 12)">${renderanimalparts(kind, color)}</g></svg>`;
}
