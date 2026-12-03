import * as ort from "onnxruntime-web/wasm";
// wasm 바이너리 위치 (개발: node_modules에서 제공, 빌드: 자산으로 자동 복사)
import wasmurl from "onnxruntime-web/ort-wasm-simd-threaded.wasm?url";

const MODEL_URL = "/models/u2netp.onnx";
/** 모델 입력·출력 해상도 */
export const MASK_SIZE = 320;
const MEAN = [0.485, 0.456, 0.406];
const STD = [0.229, 0.224, 0.225];

// wasm 파일만 지정 (JS 글루 코드는 번들에 포함됨), 교차 출처 격리가 없으므로 단일 스레드로 실행
ort.env.wasm.wasmPaths = { wasm: wasmurl };
ort.env.wasm.numThreads = 1;

let session: Promise<ort.InferenceSession> | undefined;

/** 모델 세션은 최초 1회만 생성 */
function getsession(): Promise<ort.InferenceSession> {
  if (!session) session = ort.InferenceSession.create(MODEL_URL, { executionProviders: ["wasm"] });
  return session;
}

/**
 * 이미지에서 전경(피사체) 마스크를 추출한다.
 * 반환값은 MASK_SIZE x MASK_SIZE 크기의 0~1 전경 확률 배열.
 */
export async function predictmask(source: CanvasImageSource): Promise<Float32Array> {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = MASK_SIZE;
  const ctx = canvas.getContext("2d")!;
  ctx.drawImage(source, 0, 0, MASK_SIZE, MASK_SIZE);
  const { data } = ctx.getImageData(0, 0, MASK_SIZE, MASK_SIZE);
  const pixels = MASK_SIZE * MASK_SIZE;

  // rembg와 동일한 전처리: 최대값으로 나눈 뒤 채널별 정규화 (RGB 평면 순서)
  let max = 1;
  for (let i = 0; i < data.length; i += 4) {
    max = Math.max(max, data[i], data[i + 1], data[i + 2]);
  }
  const input = new Float32Array(3 * pixels);
  for (let p = 0; p < pixels; p++) {
    for (let c = 0; c < 3; c++) {
      input[c * pixels + p] = (data[p * 4 + c] / max - MEAN[c]) / STD[c];
    }
  }

  const model = await getsession();
  const outputs = await model.run({
    [model.inputNames[0]]: new ort.Tensor("float32", input, [1, 3, MASK_SIZE, MASK_SIZE]),
  });
  const raw = (outputs[model.outputNames[0]].data as Float32Array).subarray(0, pixels);

  // 최소~최대 정규화로 0~1 범위로 변환
  let lo = Infinity;
  let hi = -Infinity;
  for (const v of raw) {
    lo = Math.min(lo, v);
    hi = Math.max(hi, v);
  }
  const range = hi - lo || 1;
  return Float32Array.from(raw, (v) => (v - lo) / range);
}
