import { listen } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { CHARACTERS, characterurl, iscycling, nextcharacter } from "../shared/characters";
import { applycursor } from "../shared/cursor";
import { getruntimesettings, type AppSettings } from "../shared/settings";

const overlaywindow = getCurrentWebviewWindow();
const cursorel = document.getElementById("cursor")!;
let current: AppSettings | undefined;
let characterindex = CHARACTERS.length - 1; // 첫 흔들기에서 0번(첫 캐릭터)이 나오도록 마지막 순번에서 시작
let cycletimer: number | undefined;

/** 현재 런타임 설정과 캐릭터 순번으로 커서를 다시 그린다. */
function render() {
  if (current) void applycursor(cursorel, current, CHARACTERS[characterindex].id);
}

/** 다음 캐릭터로 넘기고 다시 그린다. */
function advancecharacter() {
  if (!current) return;
  characterindex = nextcharacter(characterindex, current.character_order);
  render();
}

/** 흔드는 동안 교체 타이머를 멈춘다. */
function stopcycle() {
  window.clearInterval(cycletimer);
  cycletimer = undefined;
}

/** 표시 중이고 timer 방식이면 설정 간격으로 교체 타이머를 (다시) 시작한다. */
function startcycle() {
  stopcycle();
  if (!current || !iscycling(current) || current.character_cycle !== "timer") return;
  if (!cursorel.classList.contains("active")) return;
  cycletimer = window.setInterval(advancecharacter, current.character_interval_ms);
}

/** 엔타이틀먼트가 투영된 런타임 설정을 동기화한다. (V19) */
function syncsettings() {
  void getruntimesettings().then((settings) => {
    current = settings;
    render();
    startcycle();
  });
}

// 흔들 때 처음 나타나는 이미지가 늦게 뜨지 않도록 미리 불러 둔다
CHARACTERS.forEach(({ id }) => (new Image().src = characterurl(id)));

syncsettings();
void listen("settings-changed", syncsettings);
void listen("entitlement-changed", syncsettings);

// 흔들기 감지 시 확대 (새로 나타날 때만 순환 모드 캐릭터를 다음으로 교체하고, timer 방식이면 교체 타이머 시작)
overlaywindow.listen("shake-detected", () => {
  if (cursorel.classList.contains("active")) return;
  if (current && iscycling(current)) advancecharacter();
  cursorel.classList.add("active");
  startcycle();
});
// 흔들기 종료 시 교체 타이머 정지 후 축소 (창 숨김은 Rust에서 HIDE_DELAY 뒤 처리)
overlaywindow.listen("shake-ended", () => {
  stopcycle();
  cursorel.classList.remove("active");
});
