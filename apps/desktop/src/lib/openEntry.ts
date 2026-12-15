import type { InboxEntry } from "../bindings/InboxEntry";
import type { Snapshot } from "../bindings/Snapshot";
import { api } from "./api";

/** Importa la version actual del PR; sin red, abre la ultima guardada si existe. */
export async function openInboxEntry(entry: InboxEntry): Promise<Snapshot> {
  try {
    return await api.importPr(entry.item.url);
  } catch (e) {
    if (entry.snapshotId) return api.openSnapshot(entry.snapshotId);
    throw e;
  }
}
