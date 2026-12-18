import { t } from "../shared/i18n";
import {
  appendnotetofile,
  extractactionitems,
  getclipboardtext,
  gettodos,
  savetodos,
  searchKnowledgeIndex,
  sendnotetowebhook,
  setclipboardtext,
  type AxWorkflow,
  type AxWorkflowStep,
  type TodoItem,
} from "../shared/settings";

export interface BuiltinAxWorkflow extends AxWorkflow {
  isPro: boolean;
}

/** v0.6 내장 3종 AX 워크플로우 (1번은 Free 체험 가능, 2~3번은 Pro) */
export function getBuiltinWorkflows(): BuiltinAxWorkflow[] {
  return [
    {
      id: "builtin_wf_summarize_note",
      name: t("wf_builtin_1_name"),
      description: t("wf_builtin_1_desc"),
      isPro: false,
      steps: [
        {
          kind: "ai_prompt",
          label: t("wf_step_ai_prompt"),
          prompt_template:
            "Summarize the following content into concise key bullet points:\n\n{{input}}",
        },
        {
          kind: "save_note",
          label: t("wf_step_save_note"),
        },
      ],
    },
    {
      id: "builtin_wf_meeting_todo_note",
      name: t("wf_builtin_2_name"),
      description: t("wf_builtin_2_desc"),
      isPro: true,
      steps: [
        {
          kind: "ai_prompt",
          label: t("wf_step_ai_prompt"),
          prompt_template:
            "Organize these meeting/memo notes cleanly with decisions and action items:\n\n{{input}}",
        },
        {
          kind: "extract_todos",
          label: t("wf_step_extract_todos"),
        },
        {
          kind: "save_note",
          label: t("wf_step_save_note"),
        },
      ],
    },
    {
      id: "builtin_wf_error_checklist_copy",
      name: t("wf_builtin_3_name"),
      description: t("wf_builtin_3_desc"),
      isPro: true,
      steps: [
        {
          kind: "ai_prompt",
          label: t("wf_step_ai_prompt"),
          prompt_template:
            "Analyze the root cause of this error log concisely:\n\n{{input}}",
        },
        {
          kind: "ai_prompt",
          label: t("wf_step_ai_prompt"),
          prompt_template:
            "Turn the following root cause analysis into a practical step-by-step fix checklist:\n\n{{input}}",
        },
        {
          kind: "copy_clipboard",
          label: t("wf_step_copy_clipboard"),
        },
      ],
    },
  ];
}

export interface WorkflowRunHooks {
  isPro: () => boolean;
  /** 원격 전송(ai_prompt / send_webhook) 전 E24 시크릿 검사. null 반환 시 중단. */
  guardRemoteText: (text: string) => Promise<string | null>;
  /** ai_prompt 단계 실행 (기존 스트리밍 루프 재사용) */
  runAiPrompt: (prompt: string, stepIndex: number) => Promise<{ text: string; aborted: boolean }>;
  /** {{screen}} 변수 평가 시 화면 캡처 (선택) */
  captureScreenContext?: () => Promise<string>;
  /** {{file}} 변수용 현재 첨부 파일 경로/내용 */
  getAttachedFileContext?: () => { path: string; text: string } | null;
  /** mcp_tool 단계 실행 (HIL 승인 필수) */
  runMcpTool?: (step: AxWorkflowStep, argsJson: string, stepIndex: number) => Promise<string>;
  /** ocr_file 단계 실행 (HIL + E24 필수) */
  runOcrFile?: (filePath: string, stepIndex: number) => Promise<string>;
  onVariablesResolved?: (vars: string[]) => void;
  onStepStart: (stepIndex: number, total: number, step: AxWorkflowStep) => void;
  onStepDone: (stepIndex: number, total: number, summary: string) => void;
  isAborted: () => boolean;
}

export interface WorkflowRunResult {
  completedSteps: number;
  totalSteps: number;
  aborted: boolean;
  finalOutput: string;
  stepSummaries: string[];
  stepOutputs: string[];
  failedStepIndex?: number;
  errorMessage?: string;
}

function localDateIso(): string {
  const d = new Date();
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${y}-${m}-${day}`;
}

async function resolveVariables(
  template: string,
  currentInput: string,
  stepOutputs: string[],
  hooks: WorkflowRunHooks,
): Promise<string> {
  let out = template;
  const usedVars: string[] = [];

  if (out.includes("{{input}}")) {
    usedVars.push("{{input}}");
    out = out.split("{{input}}").join(currentInput);
  }
  if (out.includes("{{date}}")) {
    usedVars.push("{{date}}");
    out = out.split("{{date}}").join(localDateIso());
  }
  if (out.includes("{{clipboard}}")) {
    usedVars.push("{{clipboard}}");
    const clip = await getclipboardtext().catch(() => "");
    out = out.split("{{clipboard}}").join(clip);
  }
  for (let k = 1; k <= 5; k++) {
    const token = `{{prev[${k}]}}`;
    if (out.includes(token)) {
      usedVars.push(token);
      out = out.split(token).join(stepOutputs[k - 1] ?? "");
    }
  }
  if (out.includes("{{screen}}")) {
    usedVars.push("{{screen}}");
    const screenCtx = hooks.captureScreenContext ? await hooks.captureScreenContext() : "";
    out = out.split("{{screen}}").join(screenCtx);
  }
  if (out.includes("{{file}}")) {
    usedVars.push("{{file}}");
    const fileCtx = hooks.getAttachedFileContext?.();
    const val = fileCtx ? fileCtx.text || fileCtx.path : "";
    out = out.split("{{file}}").join(val);
  }

  if (usedVars.length > 0) {
    hooks.onVariablesResolved?.(usedVars);
  }
  return out;
}

/** 다단계 AX 워크플로우(2~5단계)를 순차 실행한다. startIndex 지정 시 이전 출력 재사용 재개. */
export async function executeAxWorkflow(
  workflow: AxWorkflow,
  initialInput: string,
  hooks: WorkflowRunHooks,
  resumeState?: { startIndex: number; stepOutputs: string[]; stepSummaries: string[] },
): Promise<WorkflowRunResult> {
  const maxSteps = hooks.isPro() ? 5 : 3;
  if (!hooks.isPro() && workflow.steps.length > 3) {
    throw new Error("E10:PRO_REQUIRED");
  }
  const steps = workflow.steps.slice(0, maxSteps);
  if (steps.length < 2) {
    throw new Error("E29:WORKFLOW_MIN_STEPS");
  }

  const startIndex = resumeState?.startIndex ?? 0;
  const stepOutputs = resumeState ? [...resumeState.stepOutputs] : [];
  const stepSummaries = resumeState ? [...resumeState.stepSummaries] : [];
  let currentInput =
    startIndex > 0 && stepOutputs[startIndex - 1] !== undefined
      ? stepOutputs[startIndex - 1]
      : initialInput;
  let completedSteps = startIndex;

  for (let i = startIndex; i < steps.length; i++) {
    if (hooks.isAborted()) {
      return {
        completedSteps,
        totalSteps: steps.length,
        aborted: true,
        finalOutput: currentInput,
        stepSummaries,
        stepOutputs,
      };
    }

    const step = steps[i];
    hooks.onStepStart(i, steps.length, step);

    try {
      if (step.kind === "ai_prompt") {
        const tpl = (step.prompt_template ?? "{{input}}").trim() || "{{input}}";
        const rawPrompt = tpl.includes("{{")
          ? await resolveVariables(tpl, currentInput, stepOutputs, hooks)
          : `${tpl}\n\n${currentInput}`.trim();

        const guarded = await hooks.guardRemoteText(rawPrompt);
        if (guarded === null || hooks.isAborted()) {
          return {
            completedSteps,
            totalSteps: steps.length,
            aborted: true,
            finalOutput: currentInput,
            stepSummaries,
            stepOutputs,
            failedStepIndex: i,
          };
        }

        const res = await hooks.runAiPrompt(guarded, i);
        if (res.aborted || hooks.isAborted()) {
          return {
            completedSteps,
            totalSteps: steps.length,
            aborted: true,
            finalOutput: res.text || currentInput,
            stepSummaries,
            stepOutputs,
            failedStepIndex: i,
          };
        }
        currentInput = res.text;
        stepOutputs[i] = currentInput;
        const summary = `${step.label}: ${t("wf_result_done")}`;
        stepSummaries[i] = summary;
        completedSteps++;
        hooks.onStepDone(i, steps.length, summary);
        continue;
      }

      if (step.kind === "knowledge_search") {
        if (!hooks.isPro()) throw new Error("E10:PRO_REQUIRED");
        const qTpl = (step.knowledge_query ?? "{{input}}").trim() || "{{input}}";
        const query = await resolveVariables(qTpl, currentInput, stepOutputs, hooks);
        const hits = await searchKnowledgeIndex(query, 5);
        const formatted = hits
          .map(
            (h, idx) =>
              `[${idx + 1}] ${h.file_name}${h.page_or_sheet ? ` (${h.page_or_sheet})` : ""}\n${h.snippet}`,
          )
          .join("\n\n");
        currentInput = formatted || currentInput;
        stepOutputs[i] = currentInput;
        const summary = `${step.label}: ${hits.length}건`;
        stepSummaries[i] = summary;
        completedSteps++;
        hooks.onStepDone(i, steps.length, summary);
        continue;
      }

      if (step.kind === "mcp_tool") {
        if (!hooks.isPro()) throw new Error("E10:PRO_REQUIRED");
        if (step.disabled_by_import) {
          throw new Error(`E29:${t("wf_disabled_by_import_err")}`);
        }
        const argsTpl = (step.mcp_args_template ?? "{}").trim() || "{}";
        const resolvedArgs = await resolveVariables(argsTpl, currentInput, stepOutputs, hooks);
        if (!hooks.runMcpTool) {
          throw new Error("E29:MCP_RUNNER_UNAVAILABLE");
        }
        currentInput = await hooks.runMcpTool(step, resolvedArgs, i);
        stepOutputs[i] = currentInput;
        const summary = `${step.label}: ${t("wf_result_done")}`;
        stepSummaries[i] = summary;
        completedSteps++;
        hooks.onStepDone(i, steps.length, summary);
        continue;
      }

      if (step.kind === "ocr_file") {
        if (!hooks.isPro()) throw new Error("E10:PRO_REQUIRED");
        const pathTpl = (step.ocr_file_path ?? "{{file}}").trim() || "{{file}}";
        const filePath = await resolveVariables(pathTpl, currentInput, stepOutputs, hooks);
        if (!hooks.runOcrFile) {
          throw new Error("E29:OCR_RUNNER_UNAVAILABLE");
        }
        currentInput = await hooks.runOcrFile(filePath, i);
        stepOutputs[i] = currentInput;
        const summary = `${step.label}: ${t("wf_result_done")}`;
        stepSummaries[i] = summary;
        completedSteps++;
        hooks.onStepDone(i, steps.length, summary);
        continue;
      }

      if (step.kind === "extract_todos") {
        const items = await extractactionitems(currentInput);
        const existing = await gettodos();
        const existingSet = new Set(existing.map((x) => x.text.trim().toLowerCase()));
        const additions: TodoItem[] = [];
        const now = Date.now();
        for (const line of items) {
          const clean = line.trim();
          if (!clean || existingSet.has(clean.toLowerCase())) continue;
          existingSet.add(clean.toLowerCase());
          additions.push({
            id: `wf_${now}_${additions.length}`,
            text: clean.slice(0, 120),
            done: false,
            created_at: now,
          });
        }
        if (additions.length > 0) {
          const merged = [...additions, ...existing].slice(0, 30);
          await savetodos(merged);
        }
        stepOutputs[i] = currentInput;
        const summary = `${step.label}: ${t("wf_result_todos_added", { count: additions.length })}`;
        stepSummaries[i] = summary;
        completedSteps++;
        hooks.onStepDone(i, steps.length, summary);
        continue;
      }

      if (step.kind === "save_note") {
        await appendnotetofile({
          title: workflow.name,
          content: currentInput,
          profile: step.note_profile || undefined,
        });
        stepOutputs[i] = currentInput;
        const summary = `${step.label}: ${t("wf_result_note_saved")}`;
        stepSummaries[i] = summary;
        completedSteps++;
        hooks.onStepDone(i, steps.length, summary);
        continue;
      }

      if (step.kind === "send_webhook") {
        if (!hooks.isPro()) {
          throw new Error("E10:PRO_REQUIRED");
        }
        if (step.disabled_by_import) {
          throw new Error(`E29:${t("wf_disabled_by_import_err")}`);
        }
        const guarded = await hooks.guardRemoteText(currentInput);
        if (guarded === null || hooks.isAborted()) {
          return {
            completedSteps,
            totalSteps: steps.length,
            aborted: true,
            finalOutput: currentInput,
            stepSummaries,
            stepOutputs,
            failedStepIndex: i,
          };
        }
        await sendnotetowebhook({
          title: workflow.name,
          content: guarded,
        });
        stepOutputs[i] = guarded;
        const summary = `${step.label}: ${t("wf_result_webhook_sent")}`;
        stepSummaries[i] = summary;
        completedSteps++;
        hooks.onStepDone(i, steps.length, summary);
        continue;
      }

      if (step.kind === "copy_clipboard") {
        await setclipboardtext(currentInput);
        stepOutputs[i] = currentInput;
        const summary = `${step.label}: ${t("wf_result_copied")}`;
        stepSummaries[i] = summary;
        completedSteps++;
        hooks.onStepDone(i, steps.length, summary);
        continue;
      }

      throw new Error(`E29:UNKNOWN_STEP_${step.kind}`);
    } catch (err) {
      return {
        completedSteps,
        totalSteps: steps.length,
        aborted: true,
        finalOutput: currentInput,
        stepSummaries,
        stepOutputs,
        failedStepIndex: i,
        errorMessage: String(err),
      };
    }
  }

  return {
    completedSteps,
    totalSteps: steps.length,
    aborted: false,
    finalOutput: currentInput,
    stepSummaries,
    stepOutputs,
  };
}
