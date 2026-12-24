import { describe, expect, it } from "vitest";
import type { DiffLine } from "../bindings/DiffLine";
import type { FileChange } from "../bindings/FileChange";
import { commentTarget } from "./selectionAnchor";

const line = (id: string, kind: DiffLine["kind"], oldLine: number | null, newLine: number | null): DiffLine => ({
  id,
  kind,
  oldLine,
  newLine,
  content: id,
  noNewlineAtEof: false,
});
const hunk = (lines: DiffLine[]) => ({ oldStart: 1, oldLines: 1, newStart: 1, newLines: 1, section: "", lines });

const file: FileChange = {
  oldPath: "viejo.rb",
  newPath: "nuevo.rb",
  status: "renamed",
  binary: false,
  modeChange: null,
  additions: 2,
  deletions: 2,
  hunks: [
    hunk([
      line("c1", "CONTEXT", 1, 1),
      line("d1", "DELETE", 2, null),
      line("d2", "DELETE", 3, null),
      line("a1", "ADD", null, 2),
      line("a2", "ADD", null, 3),
    ]),
    hunk([line("c2", "CONTEXT", 20, 20)]),
  ],
};
const target = (ids: string[], side: "LEFT" | "RIGHT" | null = null) => commentTarget(file, new Set(ids), side);

describe("commentTarget", () => {
  it("una linea no lleva inicio de rango", () => {
    expect(target(["a1"])).toEqual({
      anchor: { path: "nuevo.rb", side: "RIGHT", line: 2, startLine: null },
      lastId: "a1",
    });
  });

  it("solo borrados: version anterior y su ruta", () => {
    expect(target(["d1", "d2"])).toEqual({
      anchor: { path: "viejo.rb", side: "LEFT", line: 3, startLine: 2 },
      lastId: "d2",
    });
  });

  it("borrados y agregados: version nueva", () => {
    expect(target(["c1", "d1", "d2", "a1", "a2"])?.anchor).toEqual({
      path: "nuevo.rb",
      side: "RIGHT",
      line: 3,
      startLine: 1,
    });
    // El formulario va bajo la ultima linea del rango, no bajo el borrado que le sigue.
    expect(target(["c1", "d1"])).toMatchObject({ anchor: { line: 1, startLine: null }, lastId: "c1" });
  });

  it("lado a lado respeta la columna donde empezo la seleccion", () => {
    expect(target(["c1", "d1"], "LEFT")?.anchor).toMatchObject({ side: "LEFT", startLine: 1, line: 2 });
    expect(target(["d1"], "RIGHT")).toBeNull();
  });

  it("se recorta al primer hunk", () => {
    expect(target(["a2", "c2"])?.anchor).toMatchObject({ line: 3, startLine: null });
  });

  it("sin lineas del diff no hay donde comentar", () => {
    expect(target([])).toBeNull();
  });
});
