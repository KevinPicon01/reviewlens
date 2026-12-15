import { describe, expect, it } from "vitest";
import type { InboxEntry } from "../bindings/InboxEntry";
import { type InboxFilters, TABS, filterInbox, nextToReview, repoOptions } from "./inbox";

function entry(partial: Partial<InboxEntry["item"]>, extra: Partial<InboxEntry> = {}): InboxEntry {
  return {
    item: {
      owner: "octo",
      repo: "demo",
      number: 1,
      title: "Agrega login",
      author: "ana",
      authorIsBot: false,
      isDraft: false,
      state: "open",
      updatedAt: "2026-12-01T00:00:00Z",
      headSha: null,
      url: "https://github.com/octo/demo/pull/1",
      ...partial,
    },
    reasons: ["reviewRequested"],
    account: "trabajo",
    localState: "new",
    snapshotId: null,
    ...extra,
  };
}

const none: InboxFilters = { tab: "all", repo: "", query: "", hideDrafts: false, hideBots: false };

describe("filterInbox", () => {
  const entries = [
    entry({ number: 1 }),
    entry({ number: 2, title: "Bump x", author: "dependabot[bot]", authorIsBot: true }, { reasons: ["authored"] }),
    entry({ number: 3, repo: "lib", isDraft: true }, { localState: "inProgress" }),
    entry({ number: 4 }, { reasons: ["reviewedBy"], localState: "updatedSinceReview" }),
    entry({ number: 5 }, { reasons: ["reviewRequested"], localState: "reviewed" }),
  ];
  const numbers = (f: Partial<InboxFilters>) => filterInbox(entries, { ...none, ...f }).map((e) => e.item.number);

  it("pestanas por motivo y estado local", () => {
    expect(numbers({ tab: "all" })).toEqual([1, 2, 3, 4, 5]);
    expect(numbers({ tab: "toReview" })).toEqual([1, 3]);
    expect(numbers({ tab: "mine" })).toEqual([2]);
    expect(numbers({ tab: "inProgress" })).toEqual([3]);
    expect(numbers({ tab: "reviewed" })).toEqual([5]);
    expect(numbers({ tab: "changed" })).toEqual([4]);
    expect(TABS.map((t) => t.id)).toEqual(["all", "toReview", "mine", "inProgress", "reviewed", "changed"]);
  });

  it("filtros reversibles por repo, draft y bots", () => {
    expect(numbers({ repo: "octo/lib" })).toEqual([3]);
    expect(numbers({ hideDrafts: true })).toEqual([1, 2, 4, 5]);
    expect(numbers({ hideBots: true })).toEqual([1, 3, 4, 5]);
  });

  it("busqueda por titulo, numero o repo", () => {
    expect(numbers({ query: "bump" })).toEqual([2]);
    expect(numbers({ query: "#3" })).toEqual([3]);
    expect(numbers({ query: "4" })).toEqual([4]);
    expect(numbers({ query: "lib" })).toEqual([3]);
  });

  it("opciones de repositorio unicas y ordenadas", () => {
    expect(repoOptions(entries)).toEqual(["octo/demo", "octo/lib"]);
  });
});

describe("por revisar", () => {
  const tab = TABS.find((t) => t.id === "toReview")!;
  it("excluye los que ya revisaste y siguen en el mismo commit", () => {
    expect(tab.matches(entry({}, { localState: "reviewed" }))).toBe(false);
    expect(tab.matches(entry({}, { localState: "updatedSinceReview" }))).toBe(true);
    expect(tab.matches(entry({}, { localState: "inProgress" }))).toBe(true);
    expect(tab.matches(entry({}, { localState: "new" }))).toBe(true);
  });
});

describe("nextToReview", () => {
  const list = [
    entry({ number: 1 }),
    entry({ number: 2 }, { localState: "reviewed" }),
    entry({ number: 3, isDraft: true }),
    entry({ number: 4 }),
    entry({ number: 5 }, { reasons: ["authored"] }),
  ];
  const pr = (number: number) => ({ owner: "octo", repo: "demo", number });

  it("pasa al siguiente pendiente, saltando revisados", () => {
    expect(nextToReview(list, pr(1), { hideDrafts: false, hideBots: false })?.item.number).toBe(3);
  });
  it("respeta ocultar drafts", () => {
    expect(nextToReview(list, pr(1), { hideDrafts: true, hideBots: false })?.item.number).toBe(4);
  });
  it("vuelve al primero si el actual es el ultimo, sin repetir el actual", () => {
    expect(nextToReview(list, pr(4), { hideDrafts: true, hideBots: false })?.item.number).toBe(1);
  });
  it("si el actual no esta en la lista, ofrece el primero", () => {
    expect(nextToReview(list, pr(9), { hideDrafts: true, hideBots: false })?.item.number).toBe(1);
  });
  it("sin otro pendiente no hay siguiente", () => {
    expect(nextToReview([entry({ number: 1 })], pr(1), { hideDrafts: false, hideBots: false })).toBeNull();
  });
});
