// Navegacion de hallazgos de a uno: orden estable, progreso y teclas.
import type { Finding } from "../bindings/Finding";
import type { FindingState } from "../bindings/FindingState";

const RANK: Record<Finding["severity"], number> = { critical: 0, major: 1, minor: 2, info: 3 };

/** Mas graves primero. No depende del estado para que la tarjeta no salte al cambiarlo. */
export function stableOrder<T extends Pick<Finding, "severity">>(findings: T[]): T[] {
  return findings
    .map((f, i) => ({ f, i }))
    .sort((a, b) => RANK[a.f.severity] - RANK[b.f.severity] || a.i - b.i)
    .map(({ f }) => f);
}

/** Atendido: la persona ya decidio algo distinto de dejarlo como hipotesis. */
export function findingProgress(
  findings: Pick<Finding, "id">[],
  states: Record<string, FindingState>,
): { done: number; total: number } {
  const done = findings.filter((f) => (states[f.id] ?? "hypothesis") !== "hypothesis").length;
  return { done, total: findings.length };
}

/** Indice destino de una tecla; "nextBlock" al avanzar desde la ultima tarjeta. */
export function carouselKey(key: string, index: number, total: number): number | "nextBlock" | null {
  if (key === "ArrowRight") return index < total - 1 ? index + 1 : "nextBlock";
  if (key === "ArrowLeft") return index > 0 ? index - 1 : null;
  return null;
}
