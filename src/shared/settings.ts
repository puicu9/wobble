import { invoke } from "@tauri-apps/api/core";

/** 펫 동물 종류 */
export type PetKind = "cat" | "dog" | "rabbit" | "bear" | "fox" | "panda";

/** 앱 설정값 (Rust AppSettings와 동일 구조) */
export interface AppSettings {
  cursor_mode: "shape" | "emoji" | "image";
  cursor_shape: "ring" | "target" | "crosshair" | "arrow";
  cursor_size: number;
  fill_color: string;
  fill_opacity: number;
  stroke_color: string;
  stroke_width: number;
  emoji_style: "single" | "cycle";
  emoji: string;
  image_file: string;
  character_order: "sequence" | "random";
  character_cycle: "shake" | "timer";
  character_interval_ms: number;
  hotspot: "center" | "top-left";
  sensitivity: number;
  hold_ms: number;
  real_cursor: "hide" | "show";
  spotlight_shortcut: string;
  spotlight_radius: number;
  spotlight_dim: number;
  click_ripple: "on" | "off";
  ripple_color: string;
}

/** 데스크톱 펫 설정값 (Rust PetSettings와 동일 구조, 커서 설정과 별도 저장) */
export interface PetSettings {
  pet_enabled: boolean;
  pet_kind: PetKind | "image";
  pet_color: string;
  pet_size: number;
  pet_speed: number;
  pet_follow_shake: boolean;
  pet_image_file: string;
  pet_hide_fullscreen: boolean;
}

/** 앱 아이콘 종류 (Rust app_icon::ICONS와 동일) */
export type AppIcon = "n2" | "n2a" | "n2b" | "n2c";

/** 현재 설정 조회 */
export function getsettings(): Promise<AppSettings> {
  return invoke("get_settings");
}

/** 설정 저장 (Rust가 보정한 최종값 반환) */
export function savesettings(settings: AppSettings): Promise<AppSettings> {
  return invoke("save_settings", { settings });
}

/** 현재 펫 설정 조회 */
export function getpetsettings(): Promise<PetSettings> {
  return invoke("get_pet_settings");
}

/** 펫 설정 저장 (Rust가 보정한 최종값 반환) */
export function savepetsettings(pet: PetSettings): Promise<PetSettings> {
  return invoke("save_pet_settings", { pet });
}

/** 커서 이미지 저장 (원본 바이트 전송, 저장된 파일명 반환) */
export function savecursorimage(data: ArrayBuffer, ext: string): Promise<string> {
  return invoke("save_cursor_image", data, { headers: { "x-file-ext": ext } });
}

/** 펫 이미지 저장 (원본 바이트 전송, 저장된 파일명 반환) */
export function savepetimage(data: ArrayBuffer, ext: string): Promise<string> {
  return invoke("save_pet_image", data, { headers: { "x-file-ext": ext } });
}

/** 현재 앱 아이콘 조회 */
export function getappicon(): Promise<AppIcon> {
  return invoke("get_app_icon");
}

/** 앱 아이콘 변경 (트레이·설정 창 아이콘에 즉시 반영) */
export function setappicon(icon_key: AppIcon): Promise<AppIcon> {
  return invoke("set_app_icon", { icon_key });
}

/** 현재 커서 설정을 프리셋 파일(.json)로 내보내기 */
export function exportpreset(path: string): Promise<void> {
  return invoke("export_preset", { path });
}

/** 프리셋 파일을 가져와 적용 (적용된 최종 설정 반환) */
export function importpreset(path: string): Promise<AppSettings> {
  return invoke("import_preset", { path });
}

/** 첫 실행 자동 열기 안내 배너 표시 여부를 1회 조회·소비한다. */
export function takefirstrunbanner(): Promise<boolean> {
  return invoke("take_first_run_banner");
}

const OUTPUT_FORMATS: Partial<Record<string, (value: number) => string>> = {
  px: (value) => `${value}px`,
  pct: (value) => `${Math.round(value * 100)}%`,
  sec: (value) => `${(value / 1000).toFixed(1)}초`,
};

/** 폼 내 output[data-for] 요소의 값을 단위(px·%·초·hex)에 맞춰 표시한다. */
export function formatoutputs(form: HTMLFormElement, values: object): void {
  const record = values as Record<string, unknown>;
  form.querySelectorAll<HTMLOutputElement>("output[data-for]").forEach((outputel) => {
    const raw = record[outputel.dataset.for ?? ""];
    const formatter = OUTPUT_FORMATS[outputel.dataset.format ?? ""];
    outputel.textContent = formatter && typeof raw === "number" ? formatter(raw) : String(raw ?? "");
  });
}
