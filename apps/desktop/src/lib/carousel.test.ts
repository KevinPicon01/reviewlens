import { describe, expect, it } from "vitest";
import { carouselKey, findingProgress, stableOrder } from "./carousel";

const f = (id: string, severity: "info" | "minor" | "major" | "critical") => ({ id, severity });

describe("stableOrder", () => {
  it("ordena por severidad sin depender del estado", () => {
    expect(stableOrder([f("a", "info"), f("b", "critical"), f("c", "minor"), f("d", "major")]).map((x) => x.id)).toEqual([
      "b",
      "d",
      "c",
      "a",
    ]);
  });

  it("es estable entre iguales", () => {
    expect(stableOrder([f("x", "minor"), f("y", "minor")]).map((x) => x.id)).toEqual(["x", "y"]);
  });
});

describe("findingProgress", () => {
  it("cuenta como atendido todo lo que no sigue en hipotesis", () => {
    const findings = [f("a", "info"), f("b", "minor"), f("c", "major"), f("d", "major")];
    expect(findingProgress(findings, { a: "staticallyVerified", b: "discarded", c: "hypothesis" })).toEqual({
      done: 2,
      total: 4,
    });
  });
});

describe("carouselKey", () => {
  const cases: [string, number, number, number | "nextBlock" | null][] = [
    ["ArrowRight", 0, 3, 1],
    ["ArrowLeft", 1, 3, 0],
    ["ArrowLeft", 0, 3, null],
    ["ArrowRight", 2, 3, "nextBlock"],
    ["Enter", 1, 3, null],
  ];
  it.each(cases)("%s desde %i de %i", (key, index, total, expected) => {
    expect(carouselKey(key, index, total)).toBe(expected);
  });
});
