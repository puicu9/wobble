import type { AppSettings } from "./settings";

/** 순환 캐릭터 목록 (public/characters, Microsoft Fluent Emoji 3D, MIT) */
export const CHARACTERS = [
  { id: "cat", name: "고양이" },
  { id: "dog", name: "강아지" },
  { id: "rabbit", name: "토끼" },
  { id: "bear", name: "곰" },
  { id: "panda", name: "판다" },
  { id: "fox", name: "여우" },
  { id: "hamster", name: "햄스터" },
  { id: "koala", name: "코알라" },
  { id: "tiger", name: "호랑이" },
  { id: "frog", name: "개구리" },
  { id: "penguin", name: "펭귄" },
  { id: "chick", name: "병아리" },
  { id: "pig", name: "돼지" },
  { id: "unicorn", name: "유니콘" },
  { id: "otter", name: "수달" },
] as const;

/** 캐릭터 순환 표시 중인지 (이모지 모드 + 순환 방식) */
export function iscycling(s: AppSettings): boolean {
  return s.cursor_mode === "emoji" && s.emoji_style === "cycle";
}

/** 캐릭터 이미지 URL */
export function characterurl(id: string): string {
  return `/characters/${id}.png`;
}

/** 다음 캐릭터 순번 (무작위는 직전과 다른 캐릭터를 고른다) */
export function nextcharacter(index: number, order: AppSettings["character_order"]): number {
  const count = CHARACTERS.length;
  if (order === "sequence") return (index + 1) % count;
  const pick = Math.floor(Math.random() * (count - 1));
  return index >= 0 && pick >= index ? pick + 1 : pick;
}
