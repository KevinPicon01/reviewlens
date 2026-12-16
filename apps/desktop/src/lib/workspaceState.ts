import type { Selection } from "../bindings/Selection";

/** Donde quedo la persona en un snapshot, para retomar la revision. */
export type WorkspaceState = {
  tab: "blocks" | "files" | "delta";
  filePath: string | null;
  blockId: string | null;
  aside: "chat" | "drafts" | "threads";
  scrollTop: number;
  selection: Selection | null;
  savedAt: number;
};

/** Lo que se usa de `localStorage`; facilita probarlo. */
export type KeyValueStore = Pick<Storage, "getItem" | "setItem" | "removeItem" | "key" | "length">;

const PREFIX = "reviewlens:workspace:";
const MAX_ENTRIES = 50;
const TABS = ["blocks", "files", "delta"];
const ASIDES = ["chat", "drafts", "threads"];

function valid(v: unknown): v is WorkspaceState {
  if (typeof v !== "object" || v === null) return false;
  const s = v as Record<string, unknown>;
  return (
    TABS.includes(s.tab as string) &&
    ASIDES.includes(s.aside as string) &&
    typeof s.scrollTop === "number" &&
    typeof s.savedAt === "number"
  );
}

export function loadState(storage: KeyValueStore, snapshotId: string): WorkspaceState | null {
  try {
    const parsed: unknown = JSON.parse(storage.getItem(PREFIX + snapshotId) ?? "null");
    return valid(parsed) ? parsed : null;
  } catch {
    return null;
  }
}

/** Guarda el estado y descarta los mas antiguos para no crecer sin limite. */
export function saveState(storage: KeyValueStore, snapshotId: string, state: WorkspaceState): void {
  try {
    storage.setItem(PREFIX + snapshotId, JSON.stringify(state));
    const entries: [string, number][] = [];
    for (let i = 0; i < storage.length; i++) {
      const key = storage.key(i);
      if (!key?.startsWith(PREFIX)) continue;
      const saved = loadState(storage, key.slice(PREFIX.length));
      entries.push([key, saved?.savedAt ?? 0]);
    }
    entries
      .sort((a, b) => b[1] - a[1])
      .slice(MAX_ENTRIES)
      .forEach(([key]) => storage.removeItem(key));
  } catch {
    // Sin almacenamiento disponible: se pierde solo la comodidad de retomar.
  }
}
