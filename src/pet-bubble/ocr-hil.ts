import { t } from "../shared/i18n";
import {
  checkLocalOcrLanguages,
  runLocalOcrOnFile,
  type OcrExtractResult,
} from "../shared/settings";

export interface OcrHilState {
  active: boolean;
  running: boolean;
  filePath: string;
  fileName: string;
  totalPages: number;
}

export interface OcrHilCallbacks {
  isPro: () => boolean;
  onSuccess: (result: OcrExtractResult) => void;
  onCaptureFallback: () => void;
  onError: (code: string, message: string) => void;
  onCancel: () => void;
}

/** V16 스캔 PDF OS 내장 로컬 OCR HIL 카드 컨트롤러 */
export class OcrHilController {
  private card: HTMLElement | null;
  private headingEl: HTMLElement | null;
  private localTagEl: HTMLElement | null;
  private descEl: HTMLElement | null;
  private btnApprove: HTMLButtonElement | null;
  private btnCaptureFallback: HTMLButtonElement | null;
  private btnCancel: HTMLButtonElement | null;
  private errorBanner: HTMLElement | null;

  private state: OcrHilState = {
    active: false,
    running: false,
    filePath: "",
    fileName: "",
    totalPages: 0,
  };
  private callbacks: OcrHilCallbacks;

  constructor(callbacks: OcrHilCallbacks) {
    this.callbacks = callbacks;
    this.card = document.getElementById("ocr-hil-card");
    this.headingEl = document.getElementById("ocr-hil-heading");
    this.localTagEl = this.card?.querySelector(".ocr-local-tag") ?? null;
    this.descEl = document.getElementById("ocr-hil-desc");
    this.btnApprove = document.getElementById("btn-ocr-approve") as HTMLButtonElement | null;
    this.btnCaptureFallback = document.getElementById("btn-ocr-capture-fallback") as HTMLButtonElement | null;
    this.btnCancel = document.getElementById("btn-ocr-cancel") as HTMLButtonElement | null;
    this.errorBanner = document.getElementById("ocr-error-banner");

    this.bindEvents();
  }

  private bindEvents(): void {
    this.btnApprove?.addEventListener("click", () => {
      void this.approve();
    });
    this.btnCaptureFallback?.addEventListener("click", () => {
      this.hide();
      this.callbacks.onCaptureFallback();
    });
    this.btnCancel?.addEventListener("click", () => {
      this.cancel();
    });
  }

  isActive(): boolean {
    return this.state.active;
  }

  isRunning(): boolean {
    return this.state.running;
  }

  open(filePath: string, fileName: string, totalPages = 0): void {
    if (!this.card) return;
    this.hideError();
    this.state = {
      active: true,
      running: false,
      filePath,
      fileName,
      totalPages,
    };

    if (this.headingEl) this.headingEl.textContent = t("ocr_hil_heading");
    if (this.localTagEl) this.localTagEl.textContent = t("ocr_hil_local_tag");
    if (this.descEl) {
      const meta = totalPages > 0 ? `${t("ocr_hil_meta", { name: fileName, pages: totalPages })} — ` : `${fileName} — `;
      const limitNote = this.callbacks.isPro() ? "" : ` ${t("ocr_hil_free_limit")}`;
      this.descEl.textContent = `${meta}${t("ocr_hil_desc")}${limitNote}`;
    }
    if (this.btnApprove) {
      this.btnApprove.disabled = false;
      this.btnApprove.textContent = t("ocr_hil_approve");
    }
    if (this.btnCaptureFallback) {
      this.btnCaptureFallback.disabled = false;
      this.btnCaptureFallback.textContent = t("ocr_hil_capture_fallback");
    }
    if (this.btnCancel) {
      this.btnCancel.textContent = t("ocr_hil_cancel");
    }

    this.card.hidden = false;
    // 안전 포커스: Primary 승인 버튼이 아닌 카드 컨테이너에 포커스
    this.card.focus();
  }

  hide(): void {
    this.state.active = false;
    this.state.running = false;
    if (this.card) this.card.hidden = true;
  }

  cancel(): void {
    this.hide();
    this.callbacks.onCancel();
  }

  showError(message: string): void {
    if (!this.errorBanner) return;
    this.errorBanner.replaceChildren();
    const strong = document.createElement("strong");
    strong.textContent = message;
    const guide = document.createElement("p");
    guide.className = "office-warn-desc";
    guide.textContent = t("ocr_lang_guide_msg");
    const actions = document.createElement("div");
    actions.className = "office-warn-actions";
    const capBtn = document.createElement("button");
    capBtn.type = "button";
    capBtn.className = "office-warn-cta";
    capBtn.textContent = t("ocr_hil_capture_fallback");
    capBtn.addEventListener("click", () => {
      this.hideError();
      this.callbacks.onCaptureFallback();
    });
    const closeBtn = document.createElement("button");
    closeBtn.type = "button";
    closeBtn.className = "office-warn-close";
    closeBtn.textContent = t("office_warn_close");
    closeBtn.addEventListener("click", () => this.hideError());
    actions.append(capBtn, closeBtn);
    this.errorBanner.append(strong, guide, actions);
    this.errorBanner.hidden = false;
  }

  hideError(): void {
    if (this.errorBanner) {
      this.errorBanner.hidden = true;
      this.errorBanner.replaceChildren();
    }
  }

  async approve(): Promise<void> {
    if (!this.state.active || this.state.running) return;
    this.state.running = true;
    if (this.btnApprove) {
      this.btnApprove.disabled = true;
      this.btnApprove.textContent = t("ocr_hil_running");
    }
    if (this.btnCaptureFallback) {
      this.btnCaptureFallback.disabled = true;
    }

    try {
      const langStatus = await checkLocalOcrLanguages();
      if (!langStatus.available) {
        this.hide();
        this.showError(t("err_e31_ocr_lang"));
        this.callbacks.onError("E31", t("err_e31_ocr_lang"));
        return;
      }
      const maxPages = this.callbacks.isPro() ? undefined : 5;
      const res = await runLocalOcrOnFile(this.state.filePath, maxPages);
      this.hide();
      this.callbacks.onSuccess(res);
    } catch (err) {
      const msg = String(err);
      this.hide();
      if (msg.includes("E31")) {
        this.showError(t("err_e31_ocr_lang"));
        this.callbacks.onError("E31", t("err_e31_ocr_lang"));
      } else {
        this.callbacks.onError("E25", msg);
      }
    } finally {
      this.state.running = false;
    }
  }
}
