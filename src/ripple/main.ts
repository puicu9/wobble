import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { getruntimesettings, type AppSettings } from "../shared/settings";

interface RippleEvent {
  button: "left" | "right" | "middle";
  color: string;
}

const ripplewindow = getCurrentWebviewWindow();
const rippleel = document.getElementById("ripple")!;
let currentcolor = "#ff9800";

/** 런타임 물결 기본 색상을 반영한다. */
function applysettings(settings: AppSettings) {
  currentcolor = settings.ripple_color;
  rippleel.style.setProperty("--ripple-color", currentcolor);
}

const sync = () => void getruntimesettings().then(applysettings);
sync();
void listen("settings-changed", sync);
void listen("entitlement-changed", sync);

// 클릭마다 버튼별 색상 적용 후 애니메이션을 처음부터 다시 재생 (reflow로 재시작)
ripplewindow.listen<RippleEvent>("ripple", (event) => {
  const color = event.payload?.color || currentcolor;
  rippleel.style.setProperty("--ripple-color", color);
  rippleel.classList.remove("play");
  void rippleel.offsetWidth;
  rippleel.classList.add("play");
});
