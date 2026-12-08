import { describe, expect, it } from "vitest";
import type { DiffLine } from "../bindings/DiffLine";
import type { Hunk } from "../bindings/Hunk";
import { gaps, oldLineFor, splitRows } from "./diffLayout";

const hunk = (oldStart: number, oldLines: number, newStart: number, newLines: number, lines: DiffLine[] = []): Hunk => ({
  oldStart,
  oldLines,
  newStart,
  newLines,
  section: "",
  lines,
});

const line = (id: string, kind: DiffLine["kind"]): DiffLine => ({
  id,
  kind,
  oldLine: kind === "ADD" ? null : 1,
  newLine: kind === "DELETE" ? null : 1,
  content: id,
  noNewlineAtEof: false,
});

describe("gaps", () => {
  it("caso 24: antes, entre y despues de los hunks", () => {
    const result = gaps([hunk(10, 5, 10, 6), hunk(40, 3, 41, 3)]);
    expect(result).toEqual([
      { index: 0, start: 1, end: 9, anchor: "below" },
      { index: 1, start: 16, end: 40, anchor: "below" },
      { index: 2, start: 44, end: null, anchor: "above" },
    ]);
  });

  it("caso 25: hunk de solo borrado", () => {
    // @@ -5,2 +4,0 @@: se borran las lineas viejas 5-6; la nueva 4 es la anterior al borrado.
    const result = gaps([hunk(5, 2, 4, 0), hunk(20, 1, 18, 1)]);
    expect(result[0]).toEqual({ index: 0, start: 1, end: 4, anchor: "below" });
    expect(result[1]).toEqual({ index: 1, start: 5, end: 17, anchor: "below" });
  });

  it("caso 27: hunk desde la linea 1 no deja hueco inicial", () => {
    const result = gaps([hunk(1, 3, 1, 4)]);
    expect(result).toEqual([{ index: 1, start: 5, end: null, anchor: "above" }]);
  });
});

describe("oldLineFor", () => {
  it("caso 26: desfase del hunk adyacente", () => {
    const hunks = [hunk(10, 5, 10, 6), hunk(40, 3, 41, 3)];
    expect(oldLineFor(hunks, 0, 9)).toBe(9);
    expect(oldLineFor(hunks, 1, 40)).toBe(39);
    expect(oldLineFor(hunks, 2, 50)).toBe(49);
  });
});

describe("splitRows", () => {
  it("caso 28: empareja borrados con agregados", () => {
    const rows = splitRows([
      line("c1", "CONTEXT"),
      line("d1", "DELETE"),
      line("d2", "DELETE"),
      line("a1", "ADD"),
      line("c2", "CONTEXT"),
      line("a2", "ADD"),
    ]);
    const ids = rows.map((r) => [r.left?.id ?? null, r.right?.id ?? null]);
    expect(ids).toEqual([
      ["c1", "c1"],
      ["d1", "a1"],
      ["d2", null],
      ["c2", "c2"],
      [null, "a2"],
    ]);
  });
});
