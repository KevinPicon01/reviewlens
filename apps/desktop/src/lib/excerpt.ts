// Recorte de las lineas que cita un hallazgo, para revisarlas y comentarlas en su lugar.
import type { DiffLine } from "../bindings/DiffLine";
import type { Draft } from "../bindings/Draft";
import type { Evidence } from "../bindings/Evidence";
import type { FileChange } from "../bindings/FileChange";
import type { Finding } from "../bindings/Finding";
import type { FindingState } from "../bindings/FindingState";
import type { Side } from "../bindings/Side";
import { isActive } from "./drafts";

export type ExcerptLine = { line: DiffLine; highlighted: boolean };

/** Lineas comentables en GitHub: dentro de un mismo hunk del lado indicado. */
export type Anchor = { path: string; side: Side; line: number; startLine: number | null };

export type Excerpt = {
  /** Indice del archivo en el snapshot; `null` si la ruta no esta en el PR. */
  fileIndex: number | null;
  /** Alguna linea citada aparece en el diff. */
  inDiff: boolean;
  lines: ExcerptLine[];
  /** Donde anclar un comentario sobre las lineas citadas; `null` si no estan en el diff. */
  anchor: Anchor | null;
  /** El rango cruza hunks: el recorte y el ancla cubren solo el hunk donde empieza. */
  partial: boolean;
  truncated: boolean;
};

export const numberOn = (line: DiffLine, side: Side) => (side === "LEFT" ? line.oldLine : line.newLine);
export const pathOn = (file: FileChange, side: Side) => (side === "LEFT" ? file.oldPath : file.newPath);

/** Lineas citadas por la evidencia, con `context` lineas del mismo lado alrededor. */
export function evidenceExcerpt(files: FileChange[], evidence: Evidence, context = 3, maxLines = 40): Excerpt {
  const { side, path } = evidence;
  const start = Math.min(evidence.startLine, evidence.endLine);
  const end = Math.max(evidence.startLine, evidence.endLine);
  const fileIndex = files.findIndex((f) => pathOn(f, side) === path);
  const empty: Excerpt = {
    fileIndex: fileIndex < 0 ? null : fileIndex,
    inDiff: false,
    lines: [],
    anchor: null,
    partial: false,
    truncated: false,
  };
  if (fileIndex < 0) return empty;

  const inRange = (l: DiffLine) => {
    const n = numberOn(l, side);
    return n !== null && n >= start && n <= end;
  };
  const hunk = files[fileIndex].hunks.find((h) => h.lines.some(inRange));
  if (!hunk) return empty;

  const lines = hunk.lines;
  const first = lines.findIndex(inRange);
  let last = first;
  lines.forEach((l, i) => {
    if (inRange(l)) last = i;
  });

  const widen = (from: number, step: number) => {
    let i = from;
    let counted = 0;
    while (counted < context && i + step >= 0 && i + step < lines.length) {
      i += step;
      if (numberOn(lines[i], side) !== null) counted++;
    }
    return i;
  };
  const from = widen(first, -1);
  const to = widen(last, 1);

  const window = lines.slice(from, to + 1).map((line, k) => {
    const i = from + k;
    return { line, highlighted: i >= first && i <= last && (inRange(line) || numberOn(line, side) === null) };
  });
  const firstNumber = numberOn(lines[first], side) as number;
  const lastNumber = numberOn(lines[last], side) as number;
  const coveredAll = firstNumber === start && lastNumber === end;
  return {
    fileIndex,
    inDiff: true,
    lines: window.slice(0, maxLines),
    anchor: {
      path,
      side,
      line: lastNumber,
      startLine: firstNumber < lastNumber ? firstNumber : null,
    },
    partial: !coveredAll && files[fileIndex].hunks.filter((h) => h.lines.some(inRange)).length > 1,
    truncated: window.length > maxLines,
  };
}

/** Texto de un comentario general que no se puede anclar: lleva la referencia a las lineas. */
export function generalBody(text: string, evidence: Evidence): string {
  const range =
    evidence.startLine === evidence.endLine ? `${evidence.startLine}` : `${evidence.startLine}-${evidence.endLine}`;
  return `${text}\n\n(\`${evidence.path}:${range}\`)`;
}

/** Borradores vigentes anclados a lineas que se cruzan con la evidencia. */
export function draftsInRange(drafts: Draft[], evidence: Evidence): Draft[] {
  const start = Math.min(evidence.startLine, evidence.endLine);
  const end = Math.max(evidence.startLine, evidence.endLine);
  return drafts.filter((d) => {
    if (!isActive(d.status) || d.path !== evidence.path || d.side !== evidence.side || d.line === null) return false;
    const dStart = d.startLine ?? d.line;
    return dStart <= end && d.line >= start;
  });
}

const SEVERITY_RANK: Record<Finding["severity"], number> = { critical: 0, major: 1, minor: 2, info: 3 };

/** Mas graves primero; los descartados por la persona al final. */
export function sortFindings<T extends Pick<Finding, "id" | "severity">>(
  findings: T[],
  states: Record<string, FindingState>,
): T[] {
  const discarded = (f: T) => (states[f.id] === "discarded" ? 1 : 0);
  return [...findings].sort(
    (a, b) => discarded(a) - discarded(b) || SEVERITY_RANK[a.severity] - SEVERITY_RANK[b.severity],
  );
}
