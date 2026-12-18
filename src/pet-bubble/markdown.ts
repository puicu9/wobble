import { t } from "../shared/i18n";
import { setclipboardtext } from "../shared/settings";

/**
 * XSS-safe 경량 Markdown 렌더러.
 * innerHTML을 전혀 사용하지 않고 DOM API(createElement + textContent)만으로
 * 펜스드 코드블록(복사 버튼 포함), 제목, 구분선, 인용구, 표, 목록/체크리스트, 굵게, 인라인 코드를 렌더링한다.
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

    // 3. 구분선 (---, ***, ___)
    if (/^\s*([-*_])(?:\s*\1){2,}\s*$/.test(line)) {
      const hr = document.createElement("hr");
      hr.className = "md-hr";
      container.append(hr);
      idx += 1;
      continue;
    }

    // 4. 제목 (# ~ ###)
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

    // 5. 인용구 (> ...)
    if (/^\s*>\s?/.test(line)) {
      const bq = document.createElement("blockquote");
      bq.className = "md-blockquote";
      const quotelines: string[] = [];
      while (idx < lines.length && /^\s*>\s?/.test(lines[idx])) {
        quotelines.push(lines[idx].replace(/^\s*>\s?/, ""));
        idx += 1;
      }
      quotelines.forEach((qline, qIdx) => {
        if (qIdx > 0) bq.append(document.createElement("br"));
        appendinlinenodes(bq, qline);
      });
      container.append(bq);
      continue;
    }

    // 6. GFM 표 (| col1 | col2 | + 구분선 | --- | --- |)
    if (
      idx + 1 < lines.length &&
      lines[idx].includes("|") &&
      istableseparator(lines[idx + 1])
    ) {
      const headerCells = splitrowcells(lines[idx]);
      idx += 2; // 헤더와 구분선 소비
      const bodyRows: string[][] = [];
      while (
        idx < lines.length &&
        lines[idx].trim() !== "" &&
        lines[idx].includes("|") &&
        !lines[idx].trimStart().startsWith("```")
      ) {
        bodyRows.push(splitrowcells(lines[idx]));
        idx += 1;
      }
      container.append(buildtable(headerCells, bodyRows));
      continue;
    }

    // 7. 순서 없는 목록 / 체크리스트 (- , * , - [ ] , - [x] )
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

    // 8. 순서 있는 목록 (1. )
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

    // 9. 일반 문단 (연속된 비어 있지 않은 평문 줄 묶기)
    const p = document.createElement("p");
    p.className = "md-para";
    const paralines: string[] = [];
    while (
      idx < lines.length &&
      lines[idx].trim() !== "" &&
      !lines[idx].trimStart().startsWith("```") &&
      !/^\s*([-*_])(?:\s*\1){2,}\s*$/.test(lines[idx]) &&
      !/^(#{1,3})\s+/.test(lines[idx].trim()) &&
      !/^\s*>\s?/.test(lines[idx]) &&
      !(idx + 1 < lines.length && lines[idx].includes("|") && istableseparator(lines[idx + 1])) &&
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

/** Markdown 표 구분선(| --- | :---: |) 여부 확인 */
function istableseparator(line: string): boolean {
  const trimmed = line.trim();
  if (!trimmed.includes("|")) return false;
  const cells = splitrowcells(trimmed);
  return cells.length > 0 && cells.every((c) => /^:?-{2,}:?$/.test(c));
}

/** 파이프 구분 표 행을 셀 배열로 분리 */
function splitrowcells(line: string): string[] {
  let s = line.trim();
  if (s.startsWith("|")) s = s.slice(1);
  if (s.endsWith("|")) s = s.slice(0, -1);
  return s.split("|").map((cell) => cell.trim());
}

/** XSS-safe 표 DOM 생성 */
function buildtable(headers: string[], rows: string[][]): HTMLElement {
  const wrap = document.createElement("div");
  wrap.className = "md-table-wrap";

  const table = document.createElement("table");
  table.className = "md-table";

  const thead = document.createElement("thead");
  const headTr = document.createElement("tr");
  for (const cell of headers) {
    const th = document.createElement("th");
    appendinlinenodes(th, cell);
    headTr.append(th);
  }
  thead.append(headTr);
  table.append(thead);

  if (rows.length > 0) {
    const tbody = document.createElement("tbody");
    for (const row of rows) {
      const tr = document.createElement("tr");
      for (let i = 0; i < headers.length; i += 1) {
        const td = document.createElement("td");
        appendinlinenodes(td, row[i] ?? "");
        tr.append(td);
      }
      tbody.append(tr);
    }
    table.append(tbody);
  }

  wrap.append(table);
  return wrap;
}
