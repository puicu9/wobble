import { getresolvedlang, t } from "../shared/i18n";
import type { AxWorkflow, CustomSkill } from "../shared/settings";
import { getBuiltinWorkflows } from "./workflow-runner";

/** 슬래시(/) 명령 항목 (F41, F45 /wf) */
export interface SlashCommandItem {
  id: string;
  cmd: string;
  alias: string;
  description: string;
  isPro: boolean;
  mode?: string;
  useClipboard?: boolean;
  includeScreen?: boolean;
  isBriefing?: boolean;
  isCompare?: boolean;
  customPrompt?: string;
  workflow?: AxWorkflow;
  stepCount?: number;
}

/** 내장 7종 + 커스텀 스킬 + /wf AX 워크플로우 기반 슬래시 명령 목록을 반환한다. */
export function buildslashcommands(
  customSkills: CustomSkill[],
  customWorkflows: AxWorkflow[] = [],
): SlashCommandItem[] {
  const builtins: SlashCommandItem[] = [
    {
      id: "builtin_translate",
      cmd: "/번역",
      alias: "/translate",
      description: t("slash_desc_translate"),
      isPro: false,
      mode: "translate",
      useClipboard: true,
    },
    {
      id: "builtin_summarize",
      cmd: "/요약",
      alias: "/summarize",
      description: t("slash_desc_summarize"),
      isPro: false,
      mode: "summarize",
      useClipboard: true,
    },
    {
      id: "builtin_error",
      cmd: "/에러",
      alias: "/error",
      description: t("slash_desc_error"),
      isPro: false,
      mode: "explain_error",
      useClipboard: true,
    },
    {
      id: "builtin_polish",
      cmd: "/다듬기",
      alias: "/polish",
      description: t("slash_desc_polish"),
      isPro: false,
      mode: "polish",
      useClipboard: true,
    },
    {
      id: "builtin_organize",
      cmd: "/정리",
      alias: "/organize",
      description: t("slash_desc_organize"),
      isPro: false,
      mode: "organize",
      includeScreen: true,
    },
    {
      id: "builtin_screen",
      cmd: "/화면",
      alias: "/screen",
      description: t("slash_desc_screen"),
      isPro: false,
      mode: "screen_analyze",
      includeScreen: true,
    },
    {
      id: "builtin_briefing",
      cmd: "/브리핑",
      alias: "/briefing",
      description: t("slash_desc_briefing"),
      isPro: false,
      isBriefing: true,
    },
    {
      id: "builtin_compare",
      cmd: "/비교",
      alias: "/compare",
      description: t("btn_compare_run"),
      isPro: true,
      mode: "screen_analyze",
      isCompare: true,
    },
  ];

  // en 모드에서는 영문 명령을 주 표기로, 한글 명령을 보조(alias)로 바꿔 한국어 누출을 막는다 (V35)
  if (getresolvedlang() === "en") {
    for (const item of builtins) {
      [item.cmd, item.alias] = [item.alias, item.cmd];
    }
  }

  const customs: SlashCommandItem[] = customSkills.slice(0, 12).map((skill, idx) => {
    const slug = skill.label.trim().replace(/\s+/g, "-");
    const cat = skill.category?.trim() ? `[${skill.category.trim()}] ` : "";
    return {
      id: `custom_${skill.id || idx}`,
      cmd: `/${slug}`,
      alias: skill.label.trim(),
      description: `${cat}${t("slash_custom_desc", { prompt: skill.prompt.slice(0, 48) })}`,
      isPro: true,
      mode: "chat",
      customPrompt: skill.prompt,
    };
  });

  const wfIcons = (wf: AxWorkflow): string => {
    const icons: string[] = [];
    if (wf.steps.some((s) => s.kind === "knowledge_search")) icons.push("📚");
    if (wf.steps.some((s) => s.kind === "mcp_tool")) icons.push("🧰");
    if (wf.steps.some((s) => s.kind === "ocr_file")) icons.push("🔍");
    return icons.length > 0 ? ` ${icons.join("")}` : "";
  };

  const builtinsWf: SlashCommandItem[] = getBuiltinWorkflows().map((wf, idx) => ({
    id: `wf_${wf.id}`,
    cmd: `/wf-${idx + 1}`,
    alias: `/워크플로우 ${wf.name}`,
    description: `${wf.name} (${t("slash_wf_steps_badge", { count: wf.steps.length })})${wfIcons(wf)}`,
    isPro: wf.isPro,
    workflow: wf,
    stepCount: wf.steps.length,
  }));

  const customsWf: SlashCommandItem[] = customWorkflows.slice(0, 12).map((wf, idx) => {
    const sc = wf.shortcut?.trim() ? ` [${wf.shortcut.trim()}]` : "";
    return {
      id: `wf_custom_${wf.id || idx}`,
      cmd: `/wf-${wf.name.trim().replace(/\s+/g, "-") || idx + 1}`,
      alias: `/워크플로우 ${wf.name}`,
      description: `${wf.name} (${t("slash_wf_steps_badge", { count: wf.steps.length })})${sc}${wfIcons(wf)}`,
      isPro: true,
      workflow: wf,
      stepCount: wf.steps.length,
    };
  });

  return [...builtins, ...customs, ...builtinsWf, ...customsWf];
}

/** 선두 '/' 검색어로 명령 목록을 필터링한다. */
export function filterslashcommands(
  items: SlashCommandItem[],
  rawInput: string,
): SlashCommandItem[] {
  const trimmed = rawInput.trimStart();
  if (!trimmed.startsWith("/")) return [];
  const token = trimmed.split(/\s+/)[0].toLowerCase();
  if (token === "/") return items;
  const query = token.slice(1);
  return items.filter(
    (item) =>
      item.cmd.toLowerCase().includes(query) ||
      item.alias.toLowerCase().includes(query) ||
      item.description.toLowerCase().includes(query),
  );
}
