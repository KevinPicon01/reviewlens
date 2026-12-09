import { describe, expect, it } from "vitest";
import type { InboxEntry } from "../bindings/InboxEntry";
import { type InboxFilters, TABS, filterInbox, repoOptions } from "./inbox";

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
    expect(numbers({ tab: "toReview" })).toEqual([1, 3, 5]);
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
