import { opencutout, type CutoutTarget } from "./cutout/editor";

const IMAGE_EXTS = new Set(["png", "webp", "gif", "jpg", "jpeg"]);
const MAX_IMAGE_BYTES = 10 * 1024 * 1024;

/** 저장용 이미지 바이트와 확장자 */
export interface PickedImage {
  data: ArrayBuffer;
  ext: string;
}

/** 선택한 이미지 파일을 검증하고 저장용 바이트·확장자로 읽는다. (cutout이면 누끼 편집 후 PNG, 취소하면 null) — 커서·펫 공통 */
export async function readimagefile(
  file: File,
  cutout: boolean,
  target: CutoutTarget = "커서 이미지",
): Promise<PickedImage | null> {
  const dot = file.name.lastIndexOf(".");
  const ext = dot >= 0 ? file.name.slice(dot + 1).toLowerCase() : "";
  if (!IMAGE_EXTS.has(ext)) {
    throw new Error("PNG, WebP, GIF, JPG 이미지만 사용할 수 있습니다.");
  }
  // 누끼 편집은 결과 PNG를 512px로 축소하므로 10MB 초과 사진도 허용하고, 원본 저장만 10MB 제한을 확인
  if (file.size === 0 || (!cutout && file.size > MAX_IMAGE_BYTES)) {
    throw new Error("이미지는 10MB 이하여야 합니다.");
  }
  if (!cutout) return { data: await file.arrayBuffer(), ext };
  const blob = await opencutout(file, target);
  return blob ? { data: await blob.arrayBuffer(), ext: "png" } : null;
}
