import type { InboxEntry } from "../bindings/InboxEntry";

export type InboxTab = "all" | "toReview" | "mine" | "inProgress" | "reviewed" | "changed";

export type InboxFilters = {
  tab: InboxTab;
  /** "owner/repo" o vacio para todos. */
  repo: string;
  query: string;
  hideDrafts: boolean;
  hideBots: boolean;
};

export const TABS: { id: InboxTab; label: string; matches: (e: InboxEntry) => boolean }[] = [
  { id: "all", label: "Todos", matches: () => true },
  { id: "toReview", label: "Por revisar", matches: (e) => e.reasons.includes("reviewRequested") },
  { id: "mine", label: "Mis PRs", matches: (e) => e.reasons.includes("authored") },
  { id: "inProgress", label: "En progreso", matches: (e) => e.localState === "inProgress" },
  { id: "reviewed", label: "Revisados", matches: (e) => e.localState === "reviewed" },
  {
    id: "changed",
    label: "Cambiaron desde tu revision",
    matches: (e) => e.localState === "updatedSinceReview",
  },
];

export function repoKey(e: InboxEntry): string {
  return `${e.item.owner}/${e.item.repo}`.toLowerCase();
}

function matchesQuery(e: InboxEntry, raw: string): boolean {
  const query = raw.trim().toLowerCase();
  if (!query) return true;
  const number = query.replace(/^#/, "");
  if (/^\d+$/.test(number)) return e.item.number === Number(number);
  return [e.item.title, e.item.author, repoKey(e)].some((v) => v.toLowerCase().includes(query));
}

export function filterInbox(entries: InboxEntry[], f: InboxFilters): InboxEntry[] {
  const tab = TABS.find((t) => t.id === f.tab) ?? TABS[0];
  return entries.filter(
    (e) =>
      tab.matches(e) &&
      (!f.repo || repoKey(e) === f.repo.toLowerCase()) &&
      !(f.hideDrafts && e.item.isDraft) &&
      !(f.hideBots && e.item.authorIsBot) &&
      matchesQuery(e, f.query),
  );
}

export function repoOptions(entries: InboxEntry[]): string[] {
  return [...new Set(entries.map(repoKey))].sort();
}

export function tabCount(entries: InboxEntry[], tab: InboxTab): number {
  return entries.filter((TABS.find((t) => t.id === tab) ?? TABS[0]).matches).length;
}
