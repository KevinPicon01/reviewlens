// Estado de los analisis en curso, fuera de los componentes: cambiar de pestana o plegar el
// panel no pierde el progreso ni el resultado.
import type { Analysis } from "../bindings/Analysis";
import type { AnalysisActivity } from "../bindings/AnalysisActivity";
import type { AnalysisProgress } from "../bindings/AnalysisProgress";
import type { AppError } from "../bindings/AppError";

const MAX_ACTIVITIES = 4;

export type RunStatus = "running" | "done" | "failed";

export type Run = {
  status: RunStatus;
  startedAt: number;
  progress: AnalysisProgress | null;
  /** Bloques de los lotes terminados, mientras siguen los demas. */
  partial: Analysis | null;
  /** Ultimas acciones del agente, la mas reciente al final. */
  activities: string[];
  /** Acciones del agente en total. */
  steps: number;
  error: AppError | null;
  /** Lo inicio otra vista o una sesion anterior; solo se sabe que sigue corriendo. */
  adopted: boolean;
};

export type RunEvent =
  | { kind: "progress"; progress: AnalysisProgress }
  | { kind: "activity"; activity: AnalysisActivity }
  | { kind: "done" }
  | { kind: "failed"; error: AppError };

export function initialRun(now: number, adopted = false): Run {
  return { status: "running", startedAt: now, progress: null, partial: null, activities: [], steps: 0, error: null, adopted };
}

export function activityLabel({ tool, detail, denied }: AnalysisActivity): string {
  if (denied) return `Bloqueado: ${tool}`;
  const verb: Record<string, string> = {
    Read: "Leyendo",
    Grep: "Buscando",
    Glob: "Buscando archivos",
    Comando: "Ejecutando",
  };
  if (tool === "LS") return "Listando carpetas";
  const base = verb[tool];
  if (!base) return tool;
  return detail ? `${base} ${detail}` : base;
}

export function formatElapsed(ms: number): string {
  const total = Math.floor(ms / 1000);
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, "0")}`;
}

export function reduceRun(run: Run, event: RunEvent): Run {
  switch (event.kind) {
    case "progress":
      return { ...run, progress: event.progress, partial: event.progress.partial ?? run.partial };
    case "activity": {
      const label = activityLabel(event.activity);
      const activities =
        run.activities[run.activities.length - 1] === label
          ? run.activities
          : [...run.activities, label].slice(-MAX_ACTIVITIES);
      return { ...run, activities, steps: run.steps + 1 };
    }
    case "done":
      return { ...run, status: "done" };
    case "failed":
      return { ...run, status: "failed", error: event.error };
  }
}

export type AnalyzeFn<T> = (
  snapshotId: string,
  on: { progress: (p: AnalysisProgress) => void; activity: (a: AnalysisActivity) => void },
) => Promise<T>;

export function createRunStore<T>(analyze: AnalyzeFn<T>, now: () => number = Date.now) {
  const runs = new Map<string, Run>();
  const results = new Map<string, T>();
  const listeners = new Set<() => void>();
  const notify = () => listeners.forEach((l) => l());
  const apply = (id: string, event: RunEvent) => {
    const run = runs.get(id);
    if (!run) return;
    runs.set(id, reduceRun(run, event));
    notify();
  };

  return {
    get: (id: string): Run | undefined => runs.get(id),
    subscribe(listener: () => void): () => void {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    start(id: string) {
      if (runs.get(id)?.status === "running") return;
      runs.set(id, initialRun(now()));
      notify();
      analyze(id, {
        progress: (progress) => apply(id, { kind: "progress", progress }),
        activity: (activity) => apply(id, { kind: "activity", activity }),
      }).then(
        (result) => {
          results.set(id, result);
          apply(id, { kind: "done" });
        },
        (e) => apply(id, { kind: "failed", error: e as AppError }),
      );
    },
    /** Registra un analisis que el backend reporta en curso sin que esta vista lo iniciara. */
    adopt(id: string) {
      if (runs.get(id)?.status === "running") return;
      runs.set(id, initialRun(now(), true));
      notify();
    },
    finishAdopted(id: string) {
      apply(id, { kind: "done" });
    },
    /** Entrega el resultado una sola vez, a quien lo muestre. */
    takeResult(id: string): T | undefined {
      const result = results.get(id);
      results.delete(id);
      return result;
    },
  };
}
