import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { getsettings, type AppSettings } from "../shared/settings";

const spotwindow = getCurrentWebviewWindow();
const spotel = document.getElementById("spotlight")!;

/** 반지름·어둡기 설정을 CSS 변수로 반영한다. */
function applysettings(settings: AppSettings) {
  spotel.style.setProperty("--r", `${settings.spotlight_radius}px`);
  spotel.style.setProperty("--dim", String(settings.spotlight_dim));
}

getsettings().then(applysettings);
listen<AppSettings>("settings-changed", (event) => applysettings(event.payload));

// 커서 좌표(창 기준 CSS px)를 받아 밝은 원을 옮기고 표시
spotwindow.listen<{ x: number; y: number }>("spotlight-move", (event) => {
  spotel.style.setProperty("--x", `${event.payload.x}px`);
  spotel.style.setProperty("--y", `${event.payload.y}px`);
  spotel.classList.add("on");
});

spotwindow.listen("spotlight-hide", () => spotel.classList.remove("on"));
