import { describe, expect, it } from "vitest";
import type { Analysis } from "../bindings/Analysis";
import type { Block } from "../bindings/Block";
import { blockLines, categoryDistribution, riskCounts } from "./analysis";

const block = (id: string, fragmentIds: string[], over: Partial<Block> = {}): Block => ({
  id,
  title: id,
  intent: "",
  category: "feature",
  risk: "low",
  riskReasons: [],
  fragmentIds,
  evidence: [],
  questions: [],
  findings: [],
  unclassified: false,
  scope: null,
  scopeReason: "",
  ...over,
});

const analysis: Analysis = {
  snapshotId: "s",
  adapter: "fake",
  promptVersion: "v1",
  createdAt: "",
  fragments: [
    { id: "f0h0", fileIndex: 0, hunkIndex: 0, path: "a", additions: 3, deletions: 1 },
    { id: "f1m", fileIndex: 1, hunkIndex: null, path: "b", additions: 0, deletions: 0 },
    { id: "f2h0", fileIndex: 2, hunkIndex: 0, path: "c", additions: 2, deletions: 0 },
  ],
  blocks: [
    block("b1", ["f0h0", "f1m"]),
    block("b2", ["f2h0"], { category: "tests", risk: "high" }),
  ],
  coverage: { totalLines: 7, coveredLines: 7, unclassifiedLines: 0 },
  warnings: [],
};

describe("analysis helpers", () => {
  it("cuenta lineas por bloque con peso minimo 1 en fragmentos meta", () => {
    expect(blockLines(analysis, analysis.blocks[0])).toBe(5);
    expect(blockLines(analysis, analysis.blocks[1])).toBe(2);
  });

  it("distribuye lineas por categoria y cuenta riesgos", () => {
    expect(categoryDistribution(analysis)).toEqual([
      { category: "feature", lines: 5, blocks: 1 },
      { category: "tests", lines: 2, blocks: 1 },
    ]);
    expect(riskCounts(analysis)).toEqual({ high: 1, medium: 0, low: 1, unknown: 0 });
  });
});
