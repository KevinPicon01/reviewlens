import { describe, expect, it } from "vitest";
import { blockToMarkAfterComment } from "./autoReview";

describe("blockToMarkAfterComment", () => {
  it("marca el bloque abierto si aun no esta revisado", () => {
    expect(blockToMarkAfterComment("b1", new Set())).toBe("b1");
  });
  it("no hace nada si ya esta revisado", () => {
    expect(blockToMarkAfterComment("b1", new Set(["b1"]))).toBeNull();
  });
  it("no hace nada sin un bloque abierto", () => {
    expect(blockToMarkAfterComment(null, new Set())).toBeNull();
  });
});
