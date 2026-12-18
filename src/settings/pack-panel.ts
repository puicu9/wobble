import { open, save } from "@tauri-apps/plugin-dialog";
import { t } from "../shared/i18n";
import {
  applyWobblePackImport,
  exportWobblePack,
  previewClaudeDesktopConfig,
  previewWobblePack,
  type AiSettingsView,
  type ClaudeImportPreviewResult,
  type McpServerConfigInput,
  type WobblePackImportPreview,
} from "../shared/settings";

export interface PackPanelCallbacks {
  isPro: () => boolean;
  getAiSettings: () => AiSettingsView | null;
  onRequirePro: () => void;
  onToast: (msg: string) => void;
  onError: (msg: string) => void;
  onPackImported: () => Promise<void>;
  onClaudeServersRegistered: (servers: McpServerConfigInput[]) => Promise<void>;
}

/** V20 .wobblepack v2 내보내기/가져오기 & claude_desktop_config.json 가져오기 컨트롤러 */
export class PackAndClaudePanelController {
  private callbacks: PackPanelCallbacks;
  private pendingPackPreview: WobblePackImportPreview | null = null;
  private pendingClaudePreview: ClaudeImportPreviewResult | null = null;
  private selectedClaudeNames = new Set<string>();

  constructor(callbacks: PackPanelCallbacks) {
    this.callbacks = callbacks;
    this.bindEvents();
  }

  private bindEvents(): void {
    document.getElementById("btn-pack-export")?.addEventListener("click", () => {
      void this.handleExportPack();
    });
    document.getElementById("btn-pack-import")?.addEventListener("click", () => {
      void this.handleImportPackPick();
    });
    document.getElementById("btn-pack-cancel-import")?.addEventListener("click", () => {
      this.closePackReview();
    });
    document.getElementById("btn-pack-confirm-import")?.addEventListener("click", () => {
      void this.handleConfirmPackImport();
    });

    document.getElementById("btn-mcp-import-claude")?.addEventListener("click", () => {
      void this.handleClaudeImportPick();
    });
    document.getElementById("btn-claude-import-cancel")?.addEventListener("click", () => {
      this.closeClaudePreview();
    });
    document.getElementById("btn-claude-import-apply")?.addEventListener("click", () => {
      void this.handleApplyClaudeImport();
    });
  }

  private async handleExportPack(): Promise<void> {
    if (!this.callbacks.isPro()) {
      this.callbacks.onRequirePro();
      return;
    }
    const ai = this.callbacks.getAiSettings();
    if (!ai) return;

    const targetPath = await save({
      defaultPath: "my-skills.wobblepack",
      filters: [{ name: "Wobble Pack", extensions: ["wobblepack", "json"] }],
    });
    if (!targetPath) return;

    try {
      await exportWobblePack({
        targetPath,
        skillIds: (ai.custom_skills ?? []).map((s) => s.id),
        workflowIds: (ai.ax_workflows ?? []).map((w) => w.id),
        appProfileIds: (ai.app_context?.custom_profiles ?? []).map((p) => p.id),
        packName: "Wobble Custom Pack",
        author: "User",
        description: "Exported skills, workflows, and app profiles",
      });
      this.callbacks.onToast(t("ai_pack_export"));
    } catch (err) {
      this.callbacks.onError(String(err));
    }
  }

  private async handleImportPackPick(): Promise<void> {
    const filePath = await open({
      multiple: false,
      filters: [{ name: "Wobble Pack", extensions: ["wobblepack", "json"] }],
    });
    if (!filePath || typeof filePath !== "string") return;

    const errEl = document.getElementById("pack-import-error");
    if (errEl) {
      errEl.hidden = true;
      errEl.textContent = "";
    }

    try {
      const preview = await previewWobblePack(filePath);
      this.pendingPackPreview = preview;
      this.renderPackReview(preview);
    } catch (err) {
      const msg = String(err);
      if (errEl) {
        errEl.textContent = msg.includes("E33") ? t("err_e33_invalid_pack") : msg;
        errEl.hidden = false;
      }
      this.closePackReview();
    }
  }

  private renderPackReview(preview: WobblePackImportPreview): void {
    const card = document.getElementById("pack-import-review");
    const sigBadge = document.getElementById("pack-sig-badge");
    const metaEl = document.getElementById("pack-review-meta");
    const permBox = document.getElementById("pack-perm-disabled-box");
    if (!card || !sigBadge || !metaEl || !permBox) return;

    sigBadge.dataset.verified = String(preview.verified_official);
    sigBadge.textContent = preview.verified_official
      ? t("ai_pack_verified")
      : t("ai_pack_unverified");

    metaEl.textContent = `${preview.meta.name} (${preview.meta.version}) — Skills: ${preview.skills.length}, Workflows: ${preview.workflows.length}, Profiles: ${preview.app_profiles.length}`;

    permBox.replaceChildren();
    const msgP = document.createElement("p");
    msgP.textContent = t("ai_pack_perm_disabled_msg");
    permBox.append(msgP);

    if (preview.disabled_webhook_count > 0 || preview.disabled_mcp_ref_count > 0) {
      const counts = document.createElement("p");
      counts.className = "form-note mono";
      counts.textContent = `Webhooks (OFF): ${preview.disabled_webhook_count} · MCP refs (OFF): ${preview.disabled_mcp_ref_count}`;
      permBox.append(counts);
    }
    for (const w of preview.permission_warnings) {
      const wp = document.createElement("p");
      wp.className = "form-note";
      wp.textContent = `• ${w}`;
      permBox.append(wp);
    }

    card.hidden = false;
    // 안전 포커스: 가져오기 확인 버튼이 아닌 컨테이너에 포커스
    card.focus();
  }

  private closePackReview(): void {
    this.pendingPackPreview = null;
    const card = document.getElementById("pack-import-review");
    if (card) card.hidden = true;
  }

  private async handleConfirmPackImport(): Promise<void> {
    if (!this.pendingPackPreview) return;
    const preview = this.pendingPackPreview;
    try {
      await applyWobblePackImport({
        filePath: preview.file_path,
        selectedSkillIds: preview.skills.map((s) => s.id),
        selectedWorkflowIds: preview.workflows.map((w) => w.id),
        selectedProfileIds: preview.app_profiles.map((p) => p.id),
      });
      this.closePackReview();
      this.callbacks.onToast(t("status_s20_pack_imported"));
      await this.callbacks.onPackImported();
    } catch (err) {
      this.callbacks.onError(String(err));
    }
  }

  private async handleClaudeImportPick(): Promise<void> {
    const filePath = await open({
      multiple: false,
      filters: [{ name: "Claude Desktop Config", extensions: ["json"] }],
    });
    if (!filePath || typeof filePath !== "string") return;

    try {
      const preview = await previewClaudeDesktopConfig(filePath);
      this.pendingClaudePreview = preview;
      this.selectedClaudeNames = new Set(preview.servers.map((s) => s.name));
      this.renderClaudePreview(preview);
    } catch (err) {
      this.callbacks.onError(String(err));
    }
  }

  private renderClaudePreview(preview: ClaudeImportPreviewResult): void {
    const panel = document.getElementById("claude-import-preview");
    const pathEl = document.getElementById("claude-import-path");
    const listEl = document.getElementById("claude-import-list");
    const applyBtn = document.getElementById("btn-claude-import-apply") as HTMLButtonElement | null;
    if (!panel || !listEl) return;

    if (pathEl) pathEl.textContent = preview.file_path;
    listEl.replaceChildren();

    if (preview.servers.length === 0) {
      const empty = document.createElement("p");
      empty.className = "form-note";
      empty.textContent = t("ai_claude_preview_empty");
      listEl.append(empty);
      if (applyBtn) applyBtn.disabled = true;
    } else {
      if (applyBtn) applyBtn.disabled = false;
      for (const srv of preview.servers) {
        const row = document.createElement("div");
        row.className = "claude-import-row";

        const label = document.createElement("label");
        label.className = "claude-import-head";
        const check = document.createElement("input");
        check.type = "checkbox";
        check.checked = true;
        check.addEventListener("change", () => {
          if (check.checked) this.selectedClaudeNames.add(srv.name);
          else this.selectedClaudeNames.delete(srv.name);
          if (applyBtn) applyBtn.disabled = this.selectedClaudeNames.size === 0;
        });
        const nameStrong = document.createElement("strong");
        nameStrong.textContent = srv.name;
        const cmdCode = document.createElement("code");
        cmdCode.className = "mono";
        cmdCode.textContent = `${srv.command} ${srv.args.join(" ")}`.trim();
        label.append(check, nameStrong, cmdCode);
        row.append(label);

        if (srv.env.length > 0) {
          const envList = document.createElement("div");
          envList.className = "claude-import-envs";
          for (const ev of srv.env) {
            const envItem = document.createElement("div");
            envItem.className = "claude-import-env-item";
            const kSpan = document.createElement("code");
            kSpan.className = "mono";
            kSpan.textContent = `${ev.key}=${ev.value_masked}`;
            envItem.append(kSpan);
            if (ev.is_secret_suggested) {
              const secTag = document.createElement("span");
              secTag.className = "claude-secret-tag";
              secTag.textContent = t("ai_claude_secret_tag");
              envItem.append(secTag);
            }
            envList.append(envItem);
          }
          row.append(envList);
        }

        listEl.append(row);
      }
    }

    panel.hidden = false;
    // 안전 포커스: 등록 버튼이 아닌 미리보기 컨테이너에 포커스
    panel.focus();
  }

  private closeClaudePreview(): void {
    this.pendingClaudePreview = null;
    const panel = document.getElementById("claude-import-preview");
    if (panel) panel.hidden = true;
  }

  private async handleApplyClaudeImport(): Promise<void> {
    if (!this.pendingClaudePreview) return;
    const chosen = this.pendingClaudePreview.servers.filter((s) =>
      this.selectedClaudeNames.has(s.name),
    );
    if (chosen.length === 0) return;

    const inputs: McpServerConfigInput[] = chosen.map((srv, idx) => ({
      id: `claude_${srv.name.replace(/[^a-zA-Z0-9_-]/g, "_")}_${Date.now()}_${idx}`,
      name: srv.name,
      enabled: true,
      transport: "stdio",
      command: srv.command,
      args: srv.args,
      cwd: null,
      env: srv.env.map((ev) => ({
        key: ev.key,
        is_secret: ev.is_secret_suggested,
        value_update: ev.raw_value,
      })),
    }));

    this.closeClaudePreview();
    await this.callbacks.onClaudeServersRegistered(inputs);
    this.callbacks.onToast(t("status_s19_claude_imported", { count: inputs.length }));
  }
}
