// Envoltorios tipados sobre el IPC de Tauri. Los tipos vienen de Rust (src/bindings).
import { Channel, invoke } from "@tauri-apps/api/core";
import type { Analysis } from "../bindings/Analysis";
import type { AnalysisProgress } from "../bindings/AnalysisProgress";
import type { AgentKind } from "../bindings/AgentKind";
import type { AppError } from "../bindings/AppError";
import type { ChatEvent } from "../bindings/ChatEvent";
import type { ChatMessage } from "../bindings/ChatMessage";
import type { ChatSession } from "../bindings/ChatSession";
import type { Selection } from "../bindings/Selection";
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
  setAgent: (kind: AgentKind) => invoke<void>("set_agent", { kind }),
  openAgentLogin: (kind: AgentKind) => invoke<void>("open_agent_login", { kind }),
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

export async function analyzeSnapshot(id: string, onProgress: (p: AnalysisProgress) => void): Promise<Analysis> {
  const channel = new Channel<AnalysisProgress>();
  channel.onmessage = onProgress;
  return invoke<Analysis>("analyze_snapshot", { id, onProgress: channel });
}

export const analysisApi = {
  get: (id: string) => invoke<Analysis | null>("get_analysis", { id }),
  cancel: (id: string) => invoke<void>("cancel_analysis", { id }),
};

export async function sendMessage(
  sessionId: string,
  question: string,
  selection: Selection | null,
  onEvent: (e: ChatEvent) => void,
): Promise<ChatMessage> {
  const channel = new Channel<ChatEvent>();
  channel.onmessage = onEvent;
  return invoke<ChatMessage>("send_message", { sessionId, question, selection, onEvent: channel });
}

export const chatApi = {
  open: (snapshotId: string, blockId: string | null) => invoke<ChatSession>("open_session", { snapshotId, blockId }),
  remove: (sessionId: string) => invoke<void>("delete_session", { sessionId }),
  cancel: (sessionId: string) => invoke<void>("cancel_chat", { sessionId }),
};
