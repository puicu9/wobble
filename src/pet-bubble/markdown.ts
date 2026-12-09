import { t } from "../shared/i18n";
import { setclipboardtext } from "../shared/settings";

/**
 * XSS-safe 경량 Markdown 렌더러.
 * innerHTML을 전혀 사용하지 않고 DOM API(createElement + textContent)만으로
 * 펜스드 코드블록(복사 버튼 포함), 제목, 목록/체크리스트, 굵게, 인라인 코드를 렌더링한다.
 */
export function rendersafemarkdown(container: HTMLElement, raw: string): void {
  container.replaceChildren();
  container.classList.add("md-body");

  const lines = raw.replace(/\r\n/g, "\n").split("\n");
  let idx = 0;

  while (idx < lines.length) {
    const line = lines[idx];

    // 1. 펜스드 코드블록 (```lang ... ```)
    if (line.trimStart().startsWith("```")) {
      const lang = line.trimStart().slice(3).trim();
      const codelines: string[] = [];
      idx += 1;
      while (idx < lines.length && !lines[idx].trimStart().startsWith("```")) {
        codelines.push(lines[idx]);
        idx += 1;
      }
      if (idx < lines.length) idx += 1; // 닫는 ``` 소비
      container.append(buildcodeblock(lang, codelines.join("\n")));
      continue;
    }

    // 2. 빈 줄 건너뛰기
    if (line.trim() === "") {
      idx += 1;
      continue;
    }

    // 3. 제목 (# ~ ###)
    const headingMatch = /^(#{1,3})\s+(.+)$/.exec(line.trim());
    if (headingMatch) {
      const level = headingMatch[1].length;
      const h = document.createElement(level === 1 ? "h3" : "h4");
      h.className = "md-heading";
      appendinlinenodes(h, headingMatch[2]);
      container.append(h);
      idx += 1;
      continue;
    }

    // 4. 순서 없는 목록 / 체크리스트 (- , * , - [ ] , - [x] )
    if (/^\s*[-*]\s+/.test(line)) {
      const ul = document.createElement("ul");
      ul.className = "md-list";
      while (idx < lines.length && /^\s*[-*]\s+/.test(lines[idx])) {
        const content = lines[idx].replace(/^\s*[-*]\s+/, "");
        const li = document.createElement("li");
        const checkMatch = /^\[( |x|X)\]\s+(.*)$/.exec(content);
        if (checkMatch) {
          const mark = document.createElement("span");
          mark.className = "md-check";
          mark.textContent = checkMatch[1].toLowerCase() === "x" ? "☑ " : "☐ ";
          li.append(mark);
          appendinlinenodes(li, checkMatch[2]);
        } else {
          appendinlinenodes(li, content);
        }
        ul.append(li);
        idx += 1;
      }
      container.append(ul);
      continue;
    }

    // 5. 순서 있는 목록 (1. )
    if (/^\s*\d+\.\s+/.test(line)) {
      const ol = document.createElement("ol");
      ol.className = "md-list";
      while (idx < lines.length && /^\s*\d+\.\s+/.test(lines[idx])) {
        const content = lines[idx].replace(/^\s*\d+\.\s+/, "");
        const li = document.createElement("li");
        appendinlinenodes(li, content);
        ol.append(li);
        idx += 1;
      }
      container.append(ol);
      continue;
    }

    // 6. 일반 문단 (연속된 비어 있지 않은 평문 줄 묶기)
    const p = document.createElement("p");
    p.className = "md-para";
    const paralines: string[] = [];
    while (
      idx < lines.length &&
      lines[idx].trim() !== "" &&
      !lines[idx].trimStart().startsWith("```") &&
      !/^(#{1,3})\s+/.test(lines[idx].trim()) &&
      !/^\s*[-*]\s+/.test(lines[idx]) &&
      !/^\s*\d+\.\s+/.test(lines[idx])
    ) {
      paralines.push(lines[idx]);
      idx += 1;
    }
    paralines.forEach((pline, pIdx) => {
      if (pIdx > 0) p.append(document.createElement("br"));
      appendinlinenodes(p, pline);
    });
    container.append(p);
  }
}

/** 코드블록 래퍼(.md-code-block) + 복사 버튼 생성 */
function buildcodeblock(lang: string, code: string): HTMLElement {
  const wrapper = document.createElement("div");
  wrapper.className = "md-code-block";

  const head = document.createElement("div");
  head.className = "md-code-head";

  const langel = document.createElement("span");
  langel.className = "md-code-lang mono";
  langel.textContent = lang || "text";

  const copybtn = document.createElement("button");
  copybtn.type = "button";
  copybtn.className = "md-code-copy-btn";
  copybtn.textContent = t("bubble_btn_copy");
  copybtn.setAttribute("aria-label", t("bubble_code_copy_aria"));
  copybtn.addEventListener("click", () => {
    void setclipboardtext(code).then(() => {
      copybtn.textContent = t("bubble_code_copied");
      window.setTimeout(() => {
        copybtn.textContent = t("bubble_btn_copy");
      }, 1500);
    });
  });

  head.append(langel, copybtn);

  const pre = document.createElement("pre");
  const codeel = document.createElement("code");
  codeel.textContent = code;
  pre.append(codeel);

  wrapper.append(head, pre);
  return wrapper;
}

/** 인라인 코드(`...`)와 굵게(**...**)를 안전하게 파싱해 부모 요소에 추가한다. */
function appendinlinenodes(parent: HTMLElement, text: string): void {
  const tokenre = /(`[^`]+`|\*\*[^*]+\*\*)/g;
  let lastidx = 0;
  let match: RegExpExecArray | null;

  while ((match = tokenre.exec(text)) !== null) {
    if (match.index > lastidx) {
      parent.append(document.createTextNode(text.slice(lastidx, match.index)));
    }
    const token = match[0];
    if (token.startsWith("`") && token.endsWith("`") && token.length >= 2) {
      const code = document.createElement("code");
      code.className = "md-inline-code";
      code.textContent = token.slice(1, -1);
      parent.append(code);
    } else if (token.startsWith("**") && token.endsWith("**") && token.length >= 4) {
      const strong = document.createElement("strong");
      strong.textContent = token.slice(2, -2);
      parent.append(strong);
    } else {
      parent.append(document.createTextNode(token));
    }
    lastidx = tokenre.lastIndex;
  }

  if (lastidx < text.length) {
    parent.append(document.createTextNode(text.slice(lastidx)));
  }
}
