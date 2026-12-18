const SVG_NS = "http://www.w3.org/2000/svg";
const ALLOWED_INLINE_TAGS = new Set(["b", "strong", "code", "kbd"]);

/**
 * SVG 마크업 문자열을 DOMParser("image/svg+xml")로 안전하게 파싱해 container의 자식을 교체한다.
 * innerHTML을 사용하지 않아 스크립트/이벤트 주입을 방지한다.
 */
export function replaceWithSvg(container: Element, svgMarkup: string): boolean {
  const doc = new DOMParser().parseFromString(svgMarkup, "image/svg+xml");
  const root = doc.documentElement;
  if (!root || root.nodeName === "parsererror" || doc.querySelector("parsererror")) {
    container.replaceChildren();
    return false;
  }
  const imported = document.importNode(root, true);
  container.replaceChildren(imported);
  return true;
}

/**
 * SVG 네임스페이스 요소를 속성과 함께 생성한다.
 */
export function createSvgElement<K extends keyof SVGElementTagNameMap>(
  tag: K,
  attrs: Record<string, string>,
): SVGElementTagNameMap[K] {
  const el = document.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) {
    el.setAttribute(k, v);
  }
  return el;
}

/**
 * 화이트리스트 인라인 태그(<b>, <strong>, <code>, <kbd>, <br>)만 허용해 안전하게 DOM을 구성한다.
 * 모든 속성 및 미허용 태그는 평문 텍스트로 처리한다.
 */
export function renderSafeInlineRichText(container: Element, raw: string): void {
  const nodes: Node[] = [];
  const tokenRegex = /<(\/?)(b|strong|code|kbd|br)(?:\s[^>]*)?\/?>/gi;
  let lastIndex = 0;
  let activeTag: string | null = null;
  let activeEl: HTMLElement | null = null;

  const flushText = (text: string) => {
    if (!text) return;
    if (activeEl) {
      activeEl.append(document.createTextNode(text));
    } else {
      nodes.push(document.createTextNode(text));
    }
  };

  let match: RegExpExecArray | null;
  while ((match = tokenRegex.exec(raw)) !== null) {
    if (match.index > lastIndex) {
      flushText(raw.slice(lastIndex, match.index));
    }
    const isClose = match[1] === "/";
    const tag = match[2].toLowerCase();

    if (tag === "br") {
      if (!isClose) {
        const br = document.createElement("br");
        if (activeEl) {
          activeEl.append(br);
        } else {
          nodes.push(br);
        }
      }
    } else if (ALLOWED_INLINE_TAGS.has(tag)) {
      if (!isClose) {
        if (activeEl) {
          nodes.push(activeEl);
        }
        activeTag = tag;
        activeEl = document.createElement(tag);
      } else if (activeEl && activeTag === tag) {
        nodes.push(activeEl);
        activeTag = null;
        activeEl = null;
      } else {
        flushText(match[0]);
      }
    }
    lastIndex = tokenRegex.lastIndex;
  }

  if (lastIndex < raw.length) {
    flushText(raw.slice(lastIndex));
  }
  if (activeEl) {
    nodes.push(activeEl);
  }

  container.replaceChildren(...nodes);
}
