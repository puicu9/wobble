import { open, save } from "@tauri-apps/plugin-dialog";
import { clearbanner, notify, toast } from "../shared/feedback";
import { t } from "../shared/i18n";
import { exportpreset, importpreset, type AppSettings } from "../shared/settings";

export interface PresetOptions {
  ispro: () => boolean;
  onprorequired: () => void;
  onimported: (settings: AppSettings) => void;
}

/** 커서 프리셋 내보내기/가져오기 버튼을 연결한다. (`window.alert` 미사용, `feedback.ts` 배너/토스트 사용) */
export function initpreset(options: PresetOptions) {
  const exportbtn = document.getElementById("preset-export-btn");
  const importbtn = document.getElementById("preset-import-btn");

  exportbtn?.addEventListener("click", async () => {
    if (!options.ispro()) {
      options.onprorequired();
      return;
    }
    try {
      const path = await save({
        defaultPath: "wobble-preset.json",
        filters: [{ name: t("preset_filter_name"), extensions: ["json"] }],
      });
      if (!path) return;
      await exportpreset(path);
      clearbanner("preset");
      toast("success", t("s3_exported"));
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      if (msg.startsWith("PRO_REQUIRED:")) {
        options.onprorequired();
        return;
      }
      console.error("프리셋 내보내기 실패:", error);
      notify("preset", "danger", t("e12_export_title"), t("e12_desc"));
    }
  });

  importbtn?.addEventListener("click", async () => {
    if (!options.ispro()) {
      options.onprorequired();
      return;
    }
    try {
      const path = await open({
        multiple: false,
        directory: false,
        filters: [{ name: t("preset_filter_name"), extensions: ["json"] }],
      });
      if (typeof path !== "string") return;
      const imported = await importpreset(path);
      clearbanner("preset");
      options.onimported(imported);
      toast("success", t("s3_imported"));
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      if (msg.startsWith("PRO_REQUIRED:")) {
        options.onprorequired();
        return;
      }
      console.error("프리셋 가져오기 실패:", error);
      notify("preset", "danger", t("e12_import_title"), t("e12_desc"));
    }
  });
}
