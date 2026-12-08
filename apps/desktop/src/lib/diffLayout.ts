// Calculos puros para presentar el diff: huecos expandibles y filas lado a lado.
import type { DiffLine } from "../bindings/DiffLine";
import type { Hunk } from "../bindings/Hunk";

/**
 * Tramo de lineas sin cambios (numeracion nueva) que no muestra el diff.
 * `index` i es el hueco antes del hunk i; el ultimo (`end` null) va despues del ultimo hunk.
 * `anchor` indica hacia que hunk crece la expansion.
 */
export type Gap = { index: number; start: number; end: number | null; anchor: "above" | "below" };
export type SplitRow = { left: DiffLine | null; right: DiffLine | null };

// En un hunk de largo 0, `start` es la linea anterior al cambio.
const first = (start: number, count: number) => (count > 0 ? start : start + 1);
const last = (start: number, count: number) => (count > 0 ? start + count - 1 : start);

export function gaps(hunks: Hunk[]): Gap[] {
  const result: Gap[] = [];
  let prevLast = 0;
  hunks.forEach((hunk, index) => {
    const end = first(hunk.newStart, hunk.newLines) - 1;
    if (end >= prevLast + 1) result.push({ index, start: prevLast + 1, end, anchor: "below" });
    prevLast = last(hunk.newStart, hunk.newLines);
  });
  if (hunks.length > 0) result.push({ index: hunks.length, start: prevLast + 1, end: null, anchor: "above" });
  return result;
}

/** Numero de linea vieja de una linea de contexto del hueco `gapIndex`. */
export function oldLineFor(hunks: Hunk[], gapIndex: number, newLine: number): number {
  if (gapIndex < hunks.length) {
    const h = hunks[gapIndex];
    return newLine - (first(h.newStart, h.newLines) - first(h.oldStart, h.oldLines));
  }
  const h = hunks[hunks.length - 1];
  return newLine - (last(h.newStart, h.newLines) - last(h.oldStart, h.oldLines));
}

/** Empareja cada tramo de borrados con los agregados que lo siguen. */
export function splitRows(lines: DiffLine[]): SplitRow[] {
  const rows: SplitRow[] = [];
  let deletes: DiffLine[] = [];
  let adds: DiffLine[] = [];
  const flush = () => {
    for (let i = 0; i < Math.max(deletes.length, adds.length); i++) {
      rows.push({ left: deletes[i] ?? null, right: adds[i] ?? null });
    }
    deletes = [];
    adds = [];
  };
  for (const line of lines) {
    if (line.kind === "CONTEXT") {
      flush();
      rows.push({ left: line, right: line });
    } else if (line.kind === "DELETE") {
      if (adds.length > 0) flush();
      deletes.push(line);
    } else {
      adds.push(line);
    }
  }
  flush();
  return rows;
}
