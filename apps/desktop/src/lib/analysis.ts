// Derivados de un analisis para la UI. Sin estado ni efectos.
import type { Analysis } from "../bindings/Analysis";
import type { Block } from "../bindings/Block";
import type { Category } from "../bindings/Category";
import type { Risk } from "../bindings/Risk";

export const RISK_LABEL: Record<Risk, string> = {
  high: "Riesgo alto",
  medium: "Riesgo medio",
  low: "Riesgo bajo",
  unknown: "Riesgo desconocido",
};

export const RISK_TONE: Record<Risk, string> = {
  high: "border-red-700 text-red-300",
  medium: "border-amber-700 text-amber-300",
  low: "border-emerald-800 text-emerald-300",
  unknown: "border-zinc-600 text-zinc-300",
};

export const CATEGORY_LABEL: Record<Category, string> = {
  feature: "Funcionalidad",
  fix: "Correccion",
  refactor: "Refactor",
  tests: "Tests",
  config: "Configuracion",
  docs: "Documentacion",
  dependencies: "Dependencias",
  migration: "Migracion",
  security: "Seguridad",
  style: "Formato",
  other: "Otro",
};

const weight = (f: { additions: number; deletions: number }) => Math.max(1, f.additions + f.deletions);

export function blockLines(analysis: Analysis, block: Block): number {
  const byId = new Map(analysis.fragments.map((f) => [f.id, f]));
  return block.fragmentIds.reduce((sum, id) => {
    const f = byId.get(id);
    return sum + (f ? weight(f) : 0);
  }, 0);
}

export function categoryDistribution(analysis: Analysis): { category: Category; lines: number; blocks: number }[] {
  const acc = new Map<Category, { lines: number; blocks: number }>();
  for (const block of analysis.blocks) {
    const entry = acc.get(block.category) ?? { lines: 0, blocks: 0 };
    entry.lines += blockLines(analysis, block);
    entry.blocks += 1;
    acc.set(block.category, entry);
  }
  return [...acc.entries()]
    .map(([category, v]) => ({ category, ...v }))
    .sort((a, b) => b.lines - a.lines);
}

export function riskCounts(analysis: Analysis): Record<Risk, number> {
  const counts: Record<Risk, number> = { high: 0, medium: 0, low: 0, unknown: 0 };
  for (const block of analysis.blocks) counts[block.risk] += 1;
  return counts;
}
