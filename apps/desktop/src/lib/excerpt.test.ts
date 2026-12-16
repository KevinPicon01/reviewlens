import { describe, expect, it } from "vitest";
import type { DiffLine } from "../bindings/DiffLine";
import type { Draft } from "../bindings/Draft";
import type { Evidence } from "../bindings/Evidence";
import type { FileChange } from "../bindings/FileChange";
import { draftsInRange, evidenceExcerpt, generalBody, sortFindings } from "./excerpt";

let seq = 0;
const ctx = (o: number, n: number, content = `l${n}`): DiffLine => ({
  id: `c${seq++}`,
  kind: "CONTEXT",
  oldLine: o,
  newLine: n,
  content,
  noNewlineAtEof: false,
});
const add = (n: number, content = `+${n}`): DiffLine => ({
  id: `a${seq++}`,
  kind: "ADD",
  oldLine: null,
  newLine: n,
  content,
  noNewlineAtEof: false,
});
const del = (o: number): DiffLine => ({
  id: `d${seq++}`,
  kind: "DELETE",
  oldLine: o,
  newLine: null,
  content: `-${o}`,
  noNewlineAtEof: false,
});

// a.rb: hunk 0 nuevas 1-10 (lineas 4 y 5 agregadas, 3 borrada en la vieja), hunk 1 nuevas 40-42.
const file: FileChange = {
  oldPath: "a.rb",
  newPath: "a.rb",
  status: "modified",
  binary: false,
  modeChange: null,
  additions: 3,
  deletions: 1,
  hunks: [
    {
      oldStart: 1,
      oldLines: 9,
      newStart: 1,
      newLines: 10,
      section: "",
      lines: [ctx(1, 1), ctx(2, 2), del(3), ctx(4, 3), add(4), add(5), ctx(5, 6), ctx(6, 7), ctx(7, 8), ctx(8, 9), ctx(9, 10)],
    },
    { oldStart: 39, oldLines: 2, newStart: 40, newLines: 3, section: "", lines: [ctx(39, 40), add(41), ctx(40, 42)] },
  ],
};
const other: FileChange = { ...file, oldPath: "b.rb", newPath: "b.rb", hunks: [] };

const ev = (over: Partial<Evidence>): Evidence => ({
  path: "a.rb",
  side: "RIGHT",
  startLine: 4,
  endLine: 5,
  kind: "observation",
  note: "",
  ...over,
});

describe("evidenceExcerpt", () => {
  it("recorta las lineas citadas con contexto y las marca", () => {
    const x = evidenceExcerpt([other, file], ev({}), 2);
    expect(x.fileIndex).toBe(1);
    expect(x.inDiff).toBe(true);
    // Contexto: nuevas 2..7, mas el borrado que queda dentro de la ventana.
    expect(x.lines.map((l) => l.line.content)).toEqual(["l2", "-3", "l3", "+4", "+5", "l6", "l7"]);
    expect(x.lines.filter((l) => l.highlighted).map((l) => l.line.content)).toEqual(["+4", "+5"]);
    expect(x.anchor).toEqual({ path: "a.rb", side: "RIGHT", line: 5, startLine: 4 });
  });

  it("una sola linea ancla sin rango", () => {
    expect(evidenceExcerpt([file], ev({ startLine: 41, endLine: 41 }), 1).anchor).toEqual({
      path: "a.rb",
      side: "RIGHT",
      line: 41,
      startLine: null,
    });
  });

  it("lado izquierdo usa la numeracion vieja", () => {
    const x = evidenceExcerpt([file], ev({ side: "LEFT", startLine: 3, endLine: 3 }), 0);
    expect(x.lines.map((l) => l.line.content)).toEqual(["-3"]);
    expect(x.anchor).toEqual({ path: "a.rb", side: "LEFT", line: 3, startLine: null });
  });

  it("un rango que cruza hunks se recorta al hunk donde empieza", () => {
    const x = evidenceExcerpt([file], ev({ startLine: 9, endLine: 41 }), 0);
    expect(x.lines.map((l) => l.line.content)).toEqual(["l9", "l10"]);
    expect(x.anchor).toEqual({ path: "a.rb", side: "RIGHT", line: 10, startLine: 9 });
    expect(x.partial).toBe(true);
  });

  it("lineas fuera del diff no tienen ancla ni lineas", () => {
    const x = evidenceExcerpt([file], ev({ startLine: 20, endLine: 22 }), 2);
    expect(x.inDiff).toBe(false);
    expect(x.lines).toEqual([]);
    expect(x.anchor).toBeNull();
    expect(x.fileIndex).toBe(0);
  });

  it("archivo que no esta en el PR", () => {
    const x = evidenceExcerpt([file], ev({ path: "zz.rb" }), 2);
    expect(x.fileIndex).toBeNull();
    expect(x.inDiff).toBe(false);
  });

  it("limita la cantidad de lineas", () => {
    const x = evidenceExcerpt([file], ev({ startLine: 1, endLine: 10 }), 0, 4);
    expect(x.lines).toHaveLength(4);
    expect(x.truncated).toBe(true);
  });
});

describe("generalBody", () => {
  it("agrega la referencia cuando no hay ancla", () => {
    expect(generalBody("Por que?", ev({ startLine: 20, endLine: 22 }))).toBe("Por que?\n\n(`a.rb:20-22`)");
    expect(generalBody("Por que?", ev({ startLine: 20, endLine: 20 }))).toBe("Por que?\n\n(`a.rb:20`)");
  });
});

describe("draftsInRange", () => {
  const draft = (over: Partial<Draft>): Draft =>
    ({ id: "d", path: "a.rb", side: "RIGHT", line: 5, startLine: 4, body: "x", status: "pending", ...over }) as Draft;

  it("devuelve borradores activos que se cruzan con el rango", () => {
    const drafts = [
      draft({ id: "1" }),
      draft({ id: "2", line: 9, startLine: null }),
      draft({ id: "3", status: "discarded" }),
      draft({ id: "4", side: "LEFT" }),
      draft({ id: "5", path: null, line: null, startLine: null }),
      draft({ id: "6", line: 6, startLine: 5 }),
    ];
    expect(draftsInRange(drafts, ev({})).map((d) => d.id)).toEqual(["1", "6"]);
  });
});

describe("sortFindings", () => {
  it("ordena por severidad y deja los descartados al final", () => {
    const f = (id: string, severity: "info" | "minor" | "major" | "critical") =>
      ({ id, severity }) as Parameters<typeof sortFindings>[0][number];
    const sorted = sortFindings([f("a", "info"), f("b", "critical"), f("c", "minor"), f("d", "major")], { b: "discarded" });
    expect(sorted.map((x) => x.id)).toEqual(["d", "c", "a", "b"]);
  });
});
