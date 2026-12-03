import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { getsettings, type AppSettings } from "../shared/settings";

const ripplewindow = getCurrentWebviewWindow();
const rippleel = document.getElementById("ripple")!;

/** 물결 색상 설정을 CSS 변수로 반영한다. */
function applysettings(settings: AppSettings) {
  rippleel.style.setProperty("--ripple-color", settings.ripple_color);
}

getsettings().then(applysettings);
listen<AppSettings>("settings-changed", (event) => applysettings(event.payload));

// 클릭마다 애니메이션을 처음부터 다시 재생 (reflow로 재시작)
ripplewindow.listen("ripple", () => {
  rippleel.classList.remove("play");
  void rippleel.offsetWidth;
  rippleel.classList.add("play");
});
