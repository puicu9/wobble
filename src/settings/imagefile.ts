import { opencutout } from "./cutout/editor";

/** 저장용 이미지 바이트와 확장자 */
export interface PickedImage {
  data: ArrayBuffer;
  ext: string;
}

/** 선택한 이미지 파일을 저장용 바이트·확장자로 읽는다. (cutout이면 누끼 편집 후 PNG, 취소하면 null) — 커서·펫 공통 */
export async function readimagefile(file: File, cutout: boolean): Promise<PickedImage | null> {
  if (!cutout) return { data: await file.arrayBuffer(), ext: file.name.split(".").pop() ?? "" };
  const blob = await opencutout(file);
  return blob ? { data: await blob.arrayBuffer(), ext: "png" } : null;
}
