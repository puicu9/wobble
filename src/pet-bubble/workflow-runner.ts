import { t } from "../shared/i18n";
import {
  appendnotetofile,
  extractactionitems,
  gettodos,
  savetodos,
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
}

/** 다단계 AX 워크플로우(2~3단계)를 순차 실행한다. */
export async function executeAxWorkflow(
  workflow: AxWorkflow,
  initialInput: string,
  hooks: WorkflowRunHooks,
): Promise<WorkflowRunResult> {
  const steps = workflow.steps.slice(0, 3);
  if (steps.length < 2) {
    throw new Error("E29:WORKFLOW_MIN_STEPS");
  }

  let currentInput = initialInput;
  let completedSteps = 0;
  const stepSummaries: string[] = [];

  for (let i = 0; i < steps.length; i++) {
    if (hooks.isAborted()) {
      return {
        completedSteps,
        totalSteps: steps.length,
        aborted: true,
        finalOutput: currentInput,
        stepSummaries,
      };
    }

    const step = steps[i];
    hooks.onStepStart(i, steps.length, step);

    if (step.kind === "ai_prompt") {
      const tpl = (step.prompt_template ?? "{{input}}").trim() || "{{input}}";
      const rawPrompt = tpl.includes("{{input}}")
        ? tpl.split("{{input}}").join(currentInput)
        : `${tpl}\n\n${currentInput}`.trim();

      const guarded = await hooks.guardRemoteText(rawPrompt);
      if (guarded === null || hooks.isAborted()) {
        return {
          completedSteps,
          totalSteps: steps.length,
          aborted: true,
          finalOutput: currentInput,
          stepSummaries,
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
        };
      }
      currentInput = res.text;
      const summary = `${step.label}: ${t("wf_result_done")}`;
      stepSummaries.push(summary);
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
      const summary = `${step.label}: ${t("wf_result_todos_added", { count: additions.length })}`;
      stepSummaries.push(summary);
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
      const summary = `${step.label}: ${t("wf_result_note_saved")}`;
      stepSummaries.push(summary);
      completedSteps++;
      hooks.onStepDone(i, steps.length, summary);
      continue;
    }

    if (step.kind === "send_webhook") {
      if (!hooks.isPro()) {
        throw new Error("E10:PRO_REQUIRED");
      }
      const guarded = await hooks.guardRemoteText(currentInput);
      if (guarded === null || hooks.isAborted()) {
        return {
          completedSteps,
          totalSteps: steps.length,
          aborted: true,
          finalOutput: currentInput,
          stepSummaries,
        };
      }
      await sendnotetowebhook({
        title: workflow.name,
        content: guarded,
      });
      const summary = `${step.label}: ${t("wf_result_webhook_sent")}`;
      stepSummaries.push(summary);
      completedSteps++;
      hooks.onStepDone(i, steps.length, summary);
      continue;
    }

    if (step.kind === "copy_clipboard") {
      await setclipboardtext(currentInput);
      const summary = `${step.label}: ${t("wf_result_copied")}`;
      stepSummaries.push(summary);
      completedSteps++;
      hooks.onStepDone(i, steps.length, summary);
      continue;
    }

    throw new Error(`E29:UNKNOWN_STEP_${step.kind}`);
  }

  return {
    completedSteps,
    totalSteps: steps.length,
    aborted: false,
    finalOutput: currentInput,
    stepSummaries,
  };
}
