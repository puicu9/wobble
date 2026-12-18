import { t } from "../shared/i18n";
import {
  respondMcpBatchApproval,
  type AiToolBatchApprovalRequiredPayload,
  type McpBatchApprovalDecision,
  type McpBatchApprovalItem,
} from "../shared/settings";

export interface McpBatchCallbacks {
  onSubmitted: (approvedCount: number, totalCount: number) => void;
  onRejectedAll: () => void;
  onError: (msg: string) => void;
}

/** V17 MCP 2.0 병렬 묶음 승인 카드 컨트롤러 (안전 포커스 · 위험도 배지 · 로컬 읽기전용 세션 허용) */
export class McpBatchApprovalController {
  private card: HTMLElement | null;
  private headingEl: HTMLElement | null;
  private modeEl: HTMLElement | null;
  private roundEl: HTMLElement | null;
  private injectWarnEl: HTMLElement | null;
  private listEl: HTMLUListElement | null;
  private btnApprove: HTMLButtonElement | null;
  private btnReject: HTMLButtonElement | null;
  private escHintEl: HTMLElement | null;

  private currentPayload: AiToolBatchApprovalRequiredPayload | null = null;
  private selectedIds = new Set<string>();
  private sessionAllowIds = new Set<string>();
  private submitting = false;
  private callbacks: McpBatchCallbacks;

  constructor(callbacks: McpBatchCallbacks) {
    this.callbacks = callbacks;
    this.card = document.getElementById("mcp-batch-approval-card");
    this.headingEl = document.getElementById("mcp-batch-heading");
    this.modeEl = document.getElementById("mcp-batch-mode");
    this.roundEl = document.getElementById("mcp-batch-round");
    this.injectWarnEl = document.getElementById("mcp-injection-warn");
    this.listEl = document.getElementById("mcp-batch-list") as HTMLUListElement | null;
    this.btnApprove = document.getElementById("btn-mcp-batch-approve") as HTMLButtonElement | null;
    this.btnReject = document.getElementById("btn-mcp-batch-reject") as HTMLButtonElement | null;
    this.escHintEl = this.card?.querySelector(".mcp-hil-esc-hint") ?? null;

    this.bindEvents();
  }

  private bindEvents(): void {
    this.btnApprove?.addEventListener("click", () => {
      void this.submitApproval();
    });
    this.btnReject?.addEventListener("click", () => {
      void this.rejectAll();
    });
  }

  isOpen(): boolean {
    return Boolean(this.currentPayload && this.card && !this.card.hidden);
  }

  open(payload: AiToolBatchApprovalRequiredPayload): void {
    if (!this.card || !this.listEl) return;
    this.currentPayload = payload;
    this.submitting = false;
    this.selectedIds = new Set(payload.calls.map((c) => c.call_id));
    this.sessionAllowIds.clear();

    if (this.headingEl) {
      this.headingEl.textContent = t("mcp_batch_heading", { count: payload.calls.length });
    }
    if (this.modeEl) {
      this.modeEl.textContent =
        payload.mode === "native" ? t("mcp_batch_mode_native") : t("mcp_batch_mode_bridge");
    }
    if (this.roundEl) {
      this.roundEl.textContent = t("mcp_hil_round", {
        round: payload.round,
        max: payload.max_rounds,
      });
    }
    if (this.injectWarnEl) {
      this.injectWarnEl.hidden = !payload.from_tool_output;
      this.injectWarnEl.textContent = payload.from_tool_output ? t("mcp_batch_inject_warn") : "";
    }
    if (this.escHintEl) {
      this.escHintEl.textContent = t("mcp_hil_esc_hint");
    }
    if (this.btnReject) {
      this.btnReject.disabled = false;
      this.btnReject.textContent = t("mcp_batch_reject");
    }

    this.renderItems(payload.calls);
    this.updateApproveButton();

    this.card.hidden = false;
    // 안전 포커스: Primary 실행 버튼이 아닌 카드 컨테이너에 포커스
    this.card.focus();
  }

  hide(): void {
    this.currentPayload = null;
    this.submitting = false;
    if (this.card) this.card.hidden = true;
    this.listEl?.replaceChildren();
  }

  private renderItems(calls: McpBatchApprovalItem[]): void {
    if (!this.listEl) return;
    this.listEl.replaceChildren();

    for (const item of calls) {
      const li = document.createElement("li");
      li.className = "mcp-batch-item";
      li.dataset.callId = item.call_id;
      li.dataset.transport = item.transport;
      li.dataset.risk = item.risk;

      const topRow = document.createElement("div");
      topRow.className = "mcp-batch-item-top";

      const check = document.createElement("input");
      check.type = "checkbox";
      check.className = "mcp-item-check";
      check.checked = true;
      check.setAttribute("aria-label", `${item.server_name} ${item.tool_name}`);
      check.addEventListener("change", () => {
        if (check.checked) {
          this.selectedIds.add(item.call_id);
        } else {
          this.selectedIds.delete(item.call_id);
        }
        this.updateApproveButton();
      });

      const meta = document.createElement("div");
      meta.className = "mcp-item-meta";

      const srv = document.createElement("span");
      srv.className = "mcp-hil-server";
      srv.textContent = item.server_name;

      const trTag = document.createElement("span");
      trTag.className = "mcp-transport-tag";
      trTag.textContent =
        item.transport === "http" ? t("mcp_transport_http") : t("mcp_transport_stdio");

      const tool = document.createElement("code");
      tool.className = "mcp-hil-tool mono";
      tool.textContent = item.tool_name;

      const riskBadge = document.createElement("span");
      riskBadge.className = "mcp-risk-badge";
      riskBadge.dataset.risk = item.risk;
      riskBadge.textContent = this.riskLabel(item.risk);

      meta.append(srv, trTag, tool, riskBadge);
      topRow.append(check, meta);

      const pre = document.createElement("pre");
      pre.className = "mcp-hil-json mono";
      pre.textContent = item.arguments_json || "{}";

      const sessionRow = document.createElement("div");
      sessionRow.className = "mcp-session-allow-row";
      if (item.allow_session_eligible) {
        const label = document.createElement("label");
        label.className = "mcp-session-allow-label";
        const sCheck = document.createElement("input");
        sCheck.type = "checkbox";
        sCheck.addEventListener("change", () => {
          if (sCheck.checked) {
            this.sessionAllowIds.add(item.call_id);
          } else {
            this.sessionAllowIds.delete(item.call_id);
          }
        });
        const span = document.createElement("span");
        span.textContent = t("mcp_session_allow_check");
        label.append(sCheck, span);
        sessionRow.append(label);
      } else {
        const lockSpan = document.createElement("span");
        lockSpan.className = "mcp-session-locked";
        lockSpan.textContent = t("mcp_session_locked");
        sessionRow.append(lockSpan);
      }

      li.append(topRow, pre, sessionRow);
      this.listEl.append(li);
    }
  }

  private riskLabel(risk: McpBatchApprovalItem["risk"]): string {
    switch (risk) {
      case "readonly":
        return t("mcp_risk_readonly");
      case "destructive":
        return t("mcp_risk_destructive");
      case "remote":
        return t("mcp_risk_remote");
      default:
        return t("mcp_risk_default");
    }
  }

  private updateApproveButton(): void {
    if (!this.btnApprove || !this.currentPayload) return;
    const total = this.currentPayload.calls.length;
    const selected = this.selectedIds.size;
    this.btnApprove.disabled = selected === 0 || this.submitting;
    this.btnApprove.textContent = t("mcp_batch_approve", { selected, total });
  }

  async submitApproval(): Promise<void> {
    if (!this.currentPayload || this.submitting || this.selectedIds.size === 0) return;
    this.submitting = true;
    const payload = this.currentPayload;
    if (this.btnApprove) this.btnApprove.disabled = true;
    if (this.btnReject) this.btnReject.disabled = true;

    const decisions: McpBatchApprovalDecision[] = payload.calls.map((c) => {
      const approved = this.selectedIds.has(c.call_id);
      return {
        call_id: c.call_id,
        approved,
        allow_for_session:
          approved && c.allow_session_eligible && this.sessionAllowIds.has(c.call_id),
      };
    });

    try {
      await respondMcpBatchApproval(payload.request_id, decisions);
      const approvedCount = decisions.filter((d) => d.approved).length;
      this.hide();
      this.callbacks.onSubmitted(approvedCount, payload.calls.length);
    } catch (err) {
      this.submitting = false;
      this.updateApproveButton();
      if (this.btnReject) this.btnReject.disabled = false;
      this.callbacks.onError(String(err));
    }
  }

  async rejectAll(): Promise<void> {
    if (!this.currentPayload || this.submitting) return;
    this.submitting = true;
    const payload = this.currentPayload;
    if (this.btnApprove) this.btnApprove.disabled = true;
    if (this.btnReject) this.btnReject.disabled = true;

    const decisions: McpBatchApprovalDecision[] = payload.calls.map((c) => ({
      call_id: c.call_id,
      approved: false,
      allow_for_session: false,
    }));

    try {
      await respondMcpBatchApproval(payload.request_id, decisions);
      this.hide();
      this.callbacks.onRejectedAll();
    } catch (err) {
      this.submitting = false;
      this.updateApproveButton();
      if (this.btnReject) this.btnReject.disabled = false;
      this.callbacks.onError(String(err));
    }
  }
}
