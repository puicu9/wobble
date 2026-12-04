import { clearbanner, notify, svgicon } from "../../shared/feedback";
import { MASK_SIZE, predictmask } from "./model";

/** 누끼 편집 대상 표시용 꼬리표 */
export type CutoutTarget = "커서 이미지" | "펫 이미지";

const WORK_MAX = 1024; // 편집 작업 해상도 (긴 변 기준)
const OUTPUT_MAX = 512; // 저장 이미지 최대 크기
const ALPHA_THRESHOLD = 10; // 잘라낼 때 남은 영역으로 볼 최소 알파값
const HISTORY_LIMIT = 20; // 되돌리기 최대 단계 (1단계 = 마스크 1장, 최대 약 4MB)
const EMPTY_MASK_MESSAGE = "남은 영역이 없습니다. 복원 브러시로 되살려 주세요.";

const dialog = document.getElementById("cutout-dialog") as HTMLDialogElement;
const targetel = document.getElementById("cutout-target") as HTMLElement;
const stageel = document.getElementById("cutout-stage") as HTMLElement;
const loadingel = document.getElementById("cutout-loading") as HTMLElement;
const brushringel = document.getElementById("cutout-brush-ring") as HTMLElement;
const viewcanvas = document.getElementById("cutout-canvas") as HTMLCanvasElement;
const statusel = document.getElementById("cutout-status") as HTMLElement;
const brushsizeinput = document.getElementById("cutout-brush-size") as HTMLInputElement;
const brushvalueel = document.getElementById("cutout-brush-value") as HTMLOutputElement;
const retrybutton = document.getElementById("cutout-retry") as HTMLButtonElement;
const cancelbutton = document.getElementById("cutout-cancel") as HTMLButtonElement;
const applybutton = document.getElementById("cutout-apply") as HTMLButtonElement;
const undobutton = document.getElementById("cutout-undo") as HTMLButtonElement;
const redobutton = document.getElementById("cutout-redo") as HTMLButtonElement;
const toolinputs = dialog.querySelectorAll<HTMLInputElement>('input[name="cutout-tool"]');

const sourcecanvas = document.createElement("canvas"); // 원본 사진 (작업 해상도)
const maskcanvas = document.createElement("canvas"); // 마스크 (알파 = 남길 영역)
// 되돌리기 스냅샷을 자주 읽으므로 읽기 최적화 옵션으로 생성
const maskctx = maskcanvas.getContext("2d", { willReadFrequently: true })!;
let drawing = false;
let isloading = false;
let sessionseq = 0;
let lastpoint = { x: 0, y: 0 };
let undostack: ImageData[] = [];
let redostack: ImageData[] = [];

/** 되돌리기/다시 실행 버튼 활성 상태 갱신 */
function updatehistorybuttons() {
  undobutton.disabled = undostack.length === 0;
  redobutton.disabled = redostack.length === 0;
}

/** 현재 마스크를 되돌리기 기록에 저장한다. (새 편집 시작 직전에 호출) */
function pushhistory() {
  undostack.push(maskctx.getImageData(0, 0, maskcanvas.width, maskcanvas.height));
  if (undostack.length > HISTORY_LIMIT) undostack.shift();
  redostack = [];
  updatehistorybuttons();
}

/** 한쪽 기록에서 꺼낸 스냅샷으로 복원하고, 현재 상태는 반대쪽 기록에 저장한다. */
function stephistory(from: ImageData[], to: ImageData[]) {
  const snapshot = from.pop();
  if (!snapshot) return;
  to.push(maskctx.getImageData(0, 0, maskcanvas.width, maskcanvas.height));
  maskctx.putImageData(snapshot, 0, 0);
  clearbanner("cutout");
  redraw();
  updatehistorybuttons();
}

const undo = () => stephistory(undostack, redostack);
const redo = () => stephistory(redostack, undostack);

/** 누끼 대화상자 상태 문구와 아이콘을 갱신한다. */
function setstatus(tone: "" | "warning", message: string) {
  if (tone) statusel.dataset.tone = tone;
  else delete statusel.dataset.tone;
  statusel.replaceChildren(svgicon(tone === "warning" ? "warning" : "info"), document.createTextNode(message));
}

/** 모델 불러오기 중 상태에 맞춰 취소 외 도구·버튼을 비활성화한다. */
function setloading(loading: boolean) {
  isloading = loading;
  loadingel.hidden = !loading;
  if (loading) brushringel.hidden = true;
  brushsizeinput.disabled = loading;
  toolinputs.forEach((input) => (input.disabled = loading));
  applybutton.disabled = loading;
  retrybutton.disabled = loading;
  if (loading) {
    undobutton.disabled = true;
    redobutton.disabled = true;
  } else {
    updatehistorybuttons();
  }
}

/** 캔버스 위 포인터 위치에 브러시 크기 원을 맞춰 표시한다. */
function updatebrushring(event?: PointerEvent) {
  const size = Number(brushsizeinput.value);
  brushringel.style.width = `${size}px`;
  brushringel.style.height = `${size}px`;
  brushringel.style.margin = `${-size / 2}px 0 0 ${-size / 2}px`;
  if (!event || isloading) return;
  const rect = stageel.getBoundingClientRect();
  brushringel.style.left = `${event.clientX - rect.left}px`;
  brushringel.style.top = `${event.clientY - rect.top}px`;
  brushringel.hidden = false;
}

/** 원본에 마스크를 적용해 화면에 그린다. */
function redraw() {
  const ctx = viewcanvas.getContext("2d")!;
  ctx.globalCompositeOperation = "source-over";
  ctx.clearRect(0, 0, viewcanvas.width, viewcanvas.height);
  ctx.drawImage(maskcanvas, 0, 0);
  ctx.globalCompositeOperation = "source-in";
  ctx.drawImage(sourcecanvas, 0, 0);
  ctx.globalCompositeOperation = "source-over";
}

/** 모델로 마스크를 새로 만든다. (자동 누끼, record가 true면 이전 상태를 되돌리기 기록에 저장) */
async function automask(record: boolean) {
  const seq = sessionseq;
  if (record) pushhistory();
  clearbanner("cutout");
  setstatus("", "배경을 지우는 중입니다… (처음에는 모델을 불러오느라 몇 초 걸립니다)");
  setloading(true);
  // 상태 문구와 진행 막대가 먼저 화면에 그려지도록 한 프레임 양보
  await new Promise((resolve) => requestAnimationFrame(() => setTimeout(resolve)));
  if (seq !== sessionseq) return;

  maskctx.globalCompositeOperation = "source-over";
  maskctx.clearRect(0, 0, maskcanvas.width, maskcanvas.height);
  try {
    const mask = await predictmask(sourcecanvas);
    if (seq !== sessionseq) return;
    const small = document.createElement("canvas");
    small.width = small.height = MASK_SIZE;
    const sctx = small.getContext("2d")!;
    const imagedata = sctx.createImageData(MASK_SIZE, MASK_SIZE);
    for (let i = 0; i < mask.length; i++) {
      imagedata.data[i * 4] = 255;
      imagedata.data[i * 4 + 1] = 255;
      imagedata.data[i * 4 + 2] = 255;
      imagedata.data[i * 4 + 3] = Math.round(mask[i] * 255);
    }
    sctx.putImageData(imagedata, 0, 0);
    // 모델 해상도 마스크를 작업 해상도로 부드럽게 확대
    maskctx.drawImage(small, 0, 0, maskcanvas.width, maskcanvas.height);
    setstatus("", "지우개·복원 브러시로 가장자리를 다듬은 뒤 적용을 누르세요.");
  } catch (error) {
    if (seq !== sessionseq) return;
    // 실패 시 전체를 남기고 수동 편집만 가능하게 함 (오류 원문은 개발 로그로만 기록)
    console.error("자동 누끼 실패:", error);
    maskctx.fillStyle = "#fff";
    maskctx.fillRect(0, 0, maskcanvas.width, maskcanvas.height);
    setstatus("warning", "자동 누끼에 실패했습니다. 브러시로 직접 지워 주세요.");
  }
  setloading(false);
  redraw();
}

/** 화면 좌표를 작업 해상도 좌표로 변환 */
function topoint(event: PointerEvent) {
  const rect = viewcanvas.getBoundingClientRect();
  return {
    x: ((event.clientX - rect.left) * viewcanvas.width) / rect.width,
    y: ((event.clientY - rect.top) * viewcanvas.height) / rect.height,
  };
}

/** 두 점 사이를 브러시로 칠한다. (지우개: 마스크 제거 / 복원: 마스크 추가) */
function paint(from: { x: number; y: number }, to: { x: number; y: number }) {
  const tool = dialog.querySelector<HTMLInputElement>('input[name="cutout-tool"]:checked')?.value;
  if (tool === "restore") clearbanner("cutout");
  const ctx = maskctx;
  // 브러시 크기는 화면 픽셀 기준이므로 작업 해상도로 환산
  const scale = viewcanvas.width / viewcanvas.getBoundingClientRect().width;
  ctx.globalCompositeOperation = tool === "restore" ? "source-over" : "destination-out";
  ctx.strokeStyle = "#fff";
  ctx.lineWidth = Number(brushsizeinput.value) * scale;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  ctx.beginPath();
  ctx.moveTo(from.x, from.y);
  ctx.lineTo(to.x, to.y);
  ctx.stroke();
  redraw();
}

/** 남은 영역에 맞춰 자르고 정사각형 PNG로 변환한다. */
function exportpng(): Promise<Blob> {
  redraw();
  const { width, height } = viewcanvas;
  const { data } = viewcanvas.getContext("2d")!.getImageData(0, 0, width, height);
  let minx = width;
  let miny = height;
  let maxx = -1;
  let maxy = -1;
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      if (data[(y * width + x) * 4 + 3] > ALPHA_THRESHOLD) {
        minx = Math.min(minx, x);
        miny = Math.min(miny, y);
        maxx = Math.max(maxx, x);
        maxy = Math.max(maxy, y);
      }
    }
  }
  if (maxx < 0) return Promise.reject(new Error(EMPTY_MASK_MESSAGE));

  const cropw = maxx - minx + 1;
  const croph = maxy - miny + 1;
  const side = Math.max(cropw, croph);
  const scale = Math.min(1, OUTPUT_MAX / side);
  const out = document.createElement("canvas");
  out.width = out.height = Math.round(side * scale);
  // 정사각형 가운데에 배치
  out.getContext("2d")!.drawImage(
    viewcanvas, minx, miny, cropw, croph,
    ((side - cropw) / 2) * scale, ((side - croph) / 2) * scale, cropw * scale, croph * scale,
  );
  return new Promise((resolve, reject) =>
    out.toBlob((blob) => (blob ? resolve(blob) : reject(new Error("PNG 변환에 실패했습니다."))), "image/png"),
  );
}

viewcanvas.addEventListener("pointerdown", (event) => {
  if (isloading) return;
  // 한 번의 드래그(획) 단위로 되돌리기 기록
  pushhistory();
  drawing = true;
  viewcanvas.setPointerCapture(event.pointerId);
  lastpoint = topoint(event);
  updatebrushring(event);
  paint(lastpoint, lastpoint);
});
viewcanvas.addEventListener("pointermove", (event) => {
  updatebrushring(event);
  if (!drawing) return;
  const point = topoint(event);
  paint(lastpoint, point);
  lastpoint = point;
});
viewcanvas.addEventListener("pointerleave", () => (brushringel.hidden = true));
viewcanvas.addEventListener("pointerup", () => (drawing = false));
viewcanvas.addEventListener("pointercancel", () => (drawing = false));
brushsizeinput.addEventListener("input", () => {
  brushvalueel.textContent = brushsizeinput.value;
  updatebrushring();
});
retrybutton.addEventListener("click", () => automask(true));
cancelbutton.addEventListener("click", () => dialog.close());
undobutton.addEventListener("click", undo);
redobutton.addEventListener("click", redo);

// 단축키: Ctrl+Z 되돌리기, Ctrl+Shift+Z / Ctrl+Y 다시 실행 (macOS는 Cmd)
dialog.addEventListener("keydown", (event) => {
  if (isloading) return;
  if (!(event.ctrlKey || event.metaKey)) return;
  const key = event.key.toLowerCase();
  if (key === "z" && !event.shiftKey) undo();
  else if ((key === "z" && event.shiftKey) || key === "y") redo();
  else return;
  event.preventDefault();
});

/** 사진으로 누끼 편집 창을 연다. 적용하면 PNG Blob, 취소하면 null을 반환한다. */
export async function opencutout(file: File, target: CutoutTarget = "커서 이미지"): Promise<Blob | null> {
  let bitmap: ImageBitmap;
  try {
    bitmap = await createImageBitmap(file);
  } catch (error) {
    console.error("누끼 이미지 열기 실패:", error);
    throw new Error("이미지 파일이 손상되었거나 형식이 맞지 않습니다.");
  }
  const scale = Math.min(1, WORK_MAX / Math.max(bitmap.width, bitmap.height));
  const width = Math.round(bitmap.width * scale);
  const height = Math.round(bitmap.height * scale);
  for (const canvas of [sourcecanvas, maskcanvas, viewcanvas]) {
    canvas.width = width;
    canvas.height = height;
  }
  sourcecanvas.getContext("2d")!.drawImage(bitmap, 0, 0, width, height);
  bitmap.close();
  // 불러오는 동안 원본 사진이 뒤에서 보이도록 먼저 채움
  maskctx.globalCompositeOperation = "source-over";
  maskctx.fillStyle = "#fff";
  maskctx.fillRect(0, 0, width, height);
  redraw();

  // 새 사진이므로 이전 편집 기록·배너·꼬리표 초기화
  sessionseq++;
  undostack = [];
  redostack = [];
  updatehistorybuttons();
  clearbanner("cutout");
  targetel.textContent = target;

  dialog.showModal();
  void automask(false);

  return new Promise((resolve) => {
    applybutton.onclick = async () => {
      try {
        resolve(await exportpng());
        dialog.close();
      } catch (error) {
        if (error instanceof Error && error.message === EMPTY_MASK_MESSAGE) {
          notify("cutout", "danger", EMPTY_MASK_MESSAGE);
        } else {
          console.error("누끼 PNG 변환 실패:", error);
          notify(
            "cutout",
            "danger",
            "이미지를 만들지 못했습니다.",
            "다시 적용을 눌러 보세요. 계속되면 다른 사진으로 시도해 주세요.",
          );
        }
      }
    };
    // 취소 버튼, Esc 키로 닫힌 경우 (적용 후 닫힘은 이미 resolve되어 무시됨)
    dialog.onclose = () => {
      sessionseq++;
      drawing = false;
      brushringel.hidden = true;
      setloading(false);
      clearbanner("cutout");
      resolve(null);
    };
  });
}
