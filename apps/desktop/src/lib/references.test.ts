import { describe, expect, it } from "vitest";
import type { Reference } from "../bindings/Reference";
import { splitByReferences } from "./references";

const ref = (raw: string, valid: boolean): Reference => ({
  raw,
  path: "a.rs",
  side: "RIGHT",
  startLine: 1,
  endLine: 2,
  sha: null,
  valid,
});

describe("splitByReferences", () => {
  it("separa texto y referencias validas; las invalidas quedan como texto", () => {
    const good = ref("[ref:a.rs#L1-L2]", true);
    const bad = ref("[ref:x.rs#L1-L2]", false);
    const parts = splitByReferences("Mira [ref:a.rs#L1-L2] y [ref:x.rs#L1-L2] y otra vez [ref:a.rs#L1-L2].", [good, bad]);
    expect(parts).toEqual([
      { text: "Mira " },
      { text: "[ref:a.rs#L1-L2]", reference: good },
      { text: " y [ref:x.rs#L1-L2] y otra vez " },
      { text: "[ref:a.rs#L1-L2]", reference: good },
      { text: "." },
    ]);
  });

  it("sin referencias devuelve el texto completo", () => {
    expect(splitByReferences("hola", [])).toEqual([{ text: "hola" }]);
  });
});
