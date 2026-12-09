import { describe, expect, it } from "vitest";
import type { DraftStatus } from "../bindings/DraftStatus";
import { draftActions, isActive } from "./drafts";

describe("draftActions", () => {
  const cases: [DraftStatus, string[]][] = [
    ["pending", ["edit", "approve", "publish", "discard", "delete"]],
    ["approved", ["edit", "publish", "discard"]],
    ["obsolete", ["reanchor", "edit", "discard", "delete"]],
    ["unconfirmed", ["publish"]],
    ["discarded", ["restore", "delete"]],
    ["published", []],
  ];
  it.each(cases)("%s", (status, actions) => {
    expect(draftActions(status, true)).toEqual(actions);
  });
  it("publicar ahora solo con anclaje", () => {
    expect(draftActions("pending", false)).not.toContain("publish");
  });
  it("activos: lo que sigue en juego", () => {
    expect((["pending", "approved", "obsolete", "unconfirmed", "discarded", "published"] as const).filter(isActive)).toEqual([
      "pending",
      "approved",
      "obsolete",
      "unconfirmed",
    ]);
  });
});
