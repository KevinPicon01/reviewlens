import { describe, expect, it } from "vitest";
import type { RemoteThread } from "../bindings/RemoteThread";
import { resolveAction, threadCounts } from "./threads";

function thread(over: Partial<RemoteThread>): RemoteThread {
  return {
    rootId: 1,
    path: "a.rs",
    side: "RIGHT",
    line: 1,
    startLine: null,
    outdated: false,
    comments: [],
    nodeId: "PRRT_1",
    resolved: false,
    resolvedBy: null,
    canResolve: true,
    canUnresolve: false,
    ...over,
  };
}

describe("resolveAction", () => {
  it("ofrece resolver un hilo abierto si la cuenta puede", () => {
    expect(resolveAction(thread({}))).toEqual({ resolve: true, label: "Resolver", allowed: true, reason: null });
  });

  it("ofrece reabrir un hilo resuelto si la cuenta puede", () => {
    const a = resolveAction(thread({ resolved: true, canResolve: false, canUnresolve: true }));
    expect(a).toEqual({ resolve: false, label: "Reabrir", allowed: true, reason: null });
  });

  it("explica la falta de permiso", () => {
    const a = resolveAction(thread({ canResolve: false }));
    expect(a.allowed).toBe(false);
    expect(a.reason).toMatch(/permiso/);
  });

  it("sin estado no permite la accion y lo explica", () => {
    const a = resolveAction(thread({ nodeId: null, canResolve: false }));
    expect(a.allowed).toBe(false);
    expect(a.reason).toMatch(/estado/);
  });
});

describe("threadCounts", () => {
  it("cuenta abiertos y resueltos", () => {
    expect(threadCounts([thread({}), thread({ resolved: true }), thread({ outdated: true })])).toEqual({
      open: 2,
      resolved: 1,
    });
  });
});
