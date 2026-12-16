import { describe, expect, it } from "vitest";
import type { DraftStatus } from "../bindings/DraftStatus";
import { draftActions, finishPlan, isActive } from "./drafts";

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

describe("finishPlan", () => {
  const d = (id: string, status: DraftStatus) => ({ id, status });
  const drafts = [d("a", "pending"), d("b", "approved"), d("c", "discarded"), d("e", "obsolete"), d("f", "published")];

  it("lista lo que puede ir en la revision y aprueba los pendientes elegidos", () => {
    const plan = finishPlan(drafts, new Set());
    expect(plan.candidates.map((x) => x.id)).toEqual(["a", "b"]);
    expect(plan.toApprove.map((x) => x.id)).toEqual(["a"]);
    expect(plan.blocked.map((x) => x.id)).toEqual(["e"]);
  });

  it("no aprueba los pendientes que se desmarcan", () => {
    expect(finishPlan(drafts, new Set(["a"])).toApprove).toEqual([]);
  });
});
