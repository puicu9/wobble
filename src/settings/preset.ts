import { open, save } from "@tauri-apps/plugin-dialog";
import { exportpreset, importpreset, type AppSettings } from "../shared/settings";

const PRESET_FILTERS = [{ name: "Wobble 프리셋", extensions: ["json"] }];

/** 커서 프리셋 내보내기/가져오기 버튼을 연결한다. 가져오기에 성공하면 onimported로 적용된 설정을 전달한다. */
export function initpreset(onimported: (settings: AppSettings) => void) {
  document.getElementById("preset-export")!.addEventListener("click", async () => {
    try {
      const path = await save({ defaultPath: "wobble-preset.json", filters: PRESET_FILTERS });
      if (!path) return;
      await exportpreset(path);
    } catch (error) {
      window.alert(String(error));
    }
  });

  document.getElementById("preset-import")!.addEventListener("click", async () => {
    try {
      const path = await open({ multiple: false, directory: false, filters: PRESET_FILTERS });
      if (typeof path !== "string") return;
      onimported(await importpreset(path));
    } catch (error) {
      window.alert(String(error));
    }
  });
}
