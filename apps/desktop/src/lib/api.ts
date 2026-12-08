// Envoltorios tipados sobre el IPC de Tauri. Los tipos vienen de Rust (src/bindings).
import { invoke } from "@tauri-apps/api/core";
import type { AppError } from "../bindings/AppError";
import type { CodeContext } from "../bindings/CodeContext";
import type { HealthReport } from "../bindings/HealthReport";
import type { Side } from "../bindings/Side";
import type { Snapshot } from "../bindings/Snapshot";
import type { SnapshotSummary } from "../bindings/SnapshotSummary";
import type { WorkspaceStatus } from "../bindings/WorkspaceStatus";

export function isAppError(value: unknown): value is AppError {
  return typeof value === "object" && value !== null && "code" in value && "message" in value;
}

/** Normaliza cualquier rechazo del IPC a un AppError. */
export function toAppError(value: unknown): AppError {
  if (isAppError(value)) return value;
  return { code: "INTERNAL", message: String(value), retryable: false };
}

export const api = {
  getHealth: () => invoke<HealthReport>("get_health"),
  importPr: (url: string) => invoke<Snapshot>("import_pr", { url }),
  listRecent: () => invoke<SnapshotSummary[]>("list_recent"),
  openSnapshot: (id: string) => invoke<Snapshot>("open_snapshot", { id }),
  workspaceStatus: (id: string) => invoke<WorkspaceStatus>("workspace_status", { id }),
  linkRepo: (owner: string, repo: string, path: string) =>
    invoke<string>("link_repo", { owner, repo, path }),
  fetchObjects: (id: string) => invoke<Snapshot>("fetch_objects", { id }),
  getCodeContext: (id: string, fileIndex: number, side: Side, start: number, end: number) =>
    invoke<CodeContext>("get_code_context", { id, fileIndex, side, start, end }),
};
