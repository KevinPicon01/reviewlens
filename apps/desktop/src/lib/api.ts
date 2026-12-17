// Envoltorios tipados sobre el IPC de Tauri. Los tipos vienen de Rust (src/bindings).
import { Channel, invoke } from "@tauri-apps/api/core";
import type { Analysis } from "../bindings/Analysis";
import type { AnalysisActivity } from "../bindings/AnalysisActivity";
import type { PrImage } from "../bindings/PrImage";
import type { AnalysisProgress } from "../bindings/AnalysisProgress";
import { createRunStore } from "./analysisRun";
import type { SetupAction } from "../bindings/SetupAction";
import type { AgentKind } from "../bindings/AgentKind";
import type { AppError } from "../bindings/AppError";
import type { BlockReview } from "../bindings/BlockReview";
import type { BlockState } from "../bindings/BlockState";
import type { CommentPreview } from "../bindings/CommentPreview";
import type { Draft } from "../bindings/Draft";
import type { DraftInput } from "../bindings/DraftInput";
import type { Publication } from "../bindings/Publication";
import type { ReviewEvent } from "../bindings/ReviewEvent";
import type { ReviewPreview } from "../bindings/ReviewPreview";
import type { SetupTurn } from "../bindings/SetupTurn";
import type { ChatEvent } from "../bindings/ChatEvent";
import type { ChatMessage } from "../bindings/ChatMessage";
import type { ChatSession } from "../bindings/ChatSession";
import type { Selection } from "../bindings/Selection";
import type { CodeContext } from "../bindings/CodeContext";
import type { HealthReport } from "../bindings/HealthReport";
import type { Side } from "../bindings/Side";
import type { Snapshot } from "../bindings/Snapshot";
import type { Checkpoint } from "../bindings/Checkpoint";
import type { Inbox } from "../bindings/Inbox";
import type { FindingReview } from "../bindings/FindingReview";
import type { FindingState } from "../bindings/FindingState";
import type { CodeSymbolKind } from "../bindings/CodeSymbolKind";
import type { SymbolContext } from "../bindings/SymbolContext";
import type { StackInfo } from "../bindings/StackInfo";
import type { RemoteComment } from "../bindings/RemoteComment";
import type { ThreadList } from "../bindings/ThreadList";
import type { ThreadState } from "../bindings/ThreadState";
import type { RepoAccounts } from "../bindings/RepoAccounts";
import type { ReviewDelta } from "../bindings/ReviewDelta";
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
  prImages: (id: string, sources: string[]) => invoke<PrImage[]>("pr_images", { id, sources }),
  setAgent: (kind: AgentKind) => invoke<void>("set_agent", { kind }),
  openAgentLogin: (kind: AgentKind) => invoke<void>("open_agent_login", { kind }),
  openSetupTerminal: (action: SetupAction) => invoke<void>("open_setup_terminal", { action }),
  setupCommandText: (action: SetupAction) => invoke<string | null>("setup_command_text", { action }),
  importPr: (url: string) => invoke<Snapshot>("import_pr", { url }),
  listRecent: () => invoke<SnapshotSummary[]>("list_recent"),
  openSnapshot: (id: string) => invoke<Snapshot>("open_snapshot", { id }),
  workspaceStatus: (id: string) => invoke<WorkspaceStatus>("workspace_status", { id }),
  linkRepo: (owner: string, repo: string, path: string) =>
    invoke<string>("link_repo", { owner, repo, path }),
  fetchObjects: (id: string) => invoke<Snapshot>("fetch_objects", { id }),
  getCodeContext: (id: string, fileIndex: number, side: Side, start: number, end: number) =>
    invoke<CodeContext>("get_code_context", { id, fileIndex, side, start, end }),
  getSymbolContext: (id: string, fileIndex: number, side: Side, line: number, kind: CodeSymbolKind | null) =>
    invoke<SymbolContext>("get_symbol_context", { id, fileIndex, side, line, kind }),
};

export async function analyzeSnapshot(
  id: string,
  on: { progress: (p: AnalysisProgress) => void; activity: (a: AnalysisActivity) => void },
): Promise<Analysis> {
  const progress = new Channel<AnalysisProgress>();
  progress.onmessage = on.progress;
  const activity = new Channel<AnalysisActivity>();
  activity.onmessage = on.activity;
  return invoke<Analysis>("analyze_snapshot", { id, onProgress: progress, onActivity: activity });
}

/** Analisis en curso por snapshot; sobreviven a los cambios de pestana. */
export const analysisRuns = createRunStore<Analysis>(analyzeSnapshot);

export const analysisApi = {
  get: (id: string) => invoke<Analysis | null>("get_analysis", { id }),
  cancel: (id: string) => invoke<void>("cancel_analysis", { id }),
  running: (id: string) => invoke<boolean>("analysis_running", { id }),
  findingStates: (snapshotId: string) => invoke<FindingReview[]>("finding_states", { snapshotId }),
  setFindingState: (snapshotId: string, findingId: string, state: FindingState) =>
    invoke<void>("set_finding_state", { snapshotId, findingId, state }),
};

export async function sendMessage(
  sessionId: string,
  question: string,
  selection: Selection | null,
  findingId: string | null,
  onEvent: (e: ChatEvent) => void,
): Promise<ChatMessage> {
  const channel = new Channel<ChatEvent>();
  channel.onmessage = onEvent;
  return invoke<ChatMessage>("send_message", { sessionId, question, selection, findingId, onEvent: channel });
}

/** Ayuda para configurar un agente; el texto llega por partes en `onText`. */
export function agentSetupHelp(
  kind: AgentKind,
  history: SetupTurn[],
  question: string,
  onText: (text: string) => void,
): Promise<string> {
  const channel = new Channel<ChatEvent>();
  channel.onmessage = (e) => {
    if (e.type === "textDelta") onText(e.text);
  };
  return invoke<string>("agent_setup_help", { kind, history, question, onEvent: channel });
}

export const cancelAgentSetupHelp = () => invoke<void>("cancel_agent_setup_help");

export const chatApi = {
  open: (snapshotId: string, blockId: string | null) => invoke<ChatSession>("open_session", { snapshotId, blockId }),
  remove: (sessionId: string) => invoke<void>("delete_session", { sessionId }),
  cancel: (sessionId: string) => invoke<void>("cancel_chat", { sessionId }),
};

export const reviewApi = {
  drafts: (snapshotId: string) => invoke<Draft[]>("list_drafts", { snapshotId }),
  createDraft: (snapshotId: string, input: DraftInput) => invoke<Draft>("create_draft", { snapshotId, input }),
  updateDraft: (draftId: string, body: string, version: number) =>
    invoke<Draft>("update_draft", { draftId, body, version }),
  deleteDraft: (draftId: string) => invoke<void>("delete_draft", { draftId }),
  approveDraft: (draftId: string, version: number) => invoke<Draft>("approve_draft", { draftId, version }),
  discardDraft: (draftId: string, version: number) => invoke<Draft>("discard_draft", { draftId, version }),
  restoreDraft: (draftId: string, version: number) => invoke<Draft>("restore_draft", { draftId, version }),
  reanchorDraft: (draftId: string, version: number, anchor: DraftInput) =>
    invoke<Draft>("reanchor_draft", { draftId, version, anchor }),
  previewComment: (draftId: string) => invoke<CommentPreview>("preview_comment", { draftId }),
  publishComment: (draftId: string, confirmedHash: string) =>
    invoke<Draft>("publish_comment", { draftId, confirmedHash }),
  setBlockState: (snapshotId: string, blockId: string, state: BlockState) =>
    invoke<void>("set_block_state", { snapshotId, blockId, state }),
  blockStates: (snapshotId: string) => invoke<BlockReview[]>("block_states", { snapshotId }),
  preview: (snapshotId: string, event: ReviewEvent, body: string) =>
    invoke<ReviewPreview>("preview_review", { snapshotId, event, body }),
  publish: (snapshotId: string, event: ReviewEvent, body: string, payloadHash: string) =>
    invoke<Publication>("publish_review", { snapshotId, event, body, payloadHash }),
  publications: (snapshotId: string) => invoke<Publication[]>("publications", { snapshotId }),
};

export const deltaApi = {
  refresh: (snapshotId: string) => invoke<Snapshot>("refresh_pr", { snapshotId }),
  delta: (snapshotId: string) => invoke<ReviewDelta>("review_delta", { snapshotId }),
  markReviewed: (snapshotId: string) => invoke<Checkpoint>("mark_snapshot_reviewed", { snapshotId }),
};

export const accountApi = {
  list: (owner: string, repo: string) => invoke<RepoAccounts>("repo_accounts", { owner, repo }),
  set: (owner: string, repo: string, login: string | null) =>
    invoke<void>("set_repo_account", { owner, repo, login }),
};

export const prefsApi = {
  retentionDays: () => invoke<number>("get_retention_days"),
  setRetentionDays: (days: number) => invoke<void>("set_retention_days", { days }),
};

export const inboxApi = {
  get: () => invoke<Inbox>("get_inbox"),
  sync: () => invoke<Inbox>("sync_inbox"),
};

export const threadApi = {
  list: (snapshotId: string) => invoke<ThreadList>("list_threads", { snapshotId }),
  setResolved: (snapshotId: string, rootId: number, resolved: boolean) =>
    invoke<ThreadState>("set_thread_resolved", { snapshotId, rootId, resolved }),
  reply: (snapshotId: string, commentId: number, body: string) =>
    invoke<RemoteComment>("reply_thread", { snapshotId, commentId, body }),
};

export const stackApi = {
  get: (snapshotId: string) => invoke<StackInfo>("get_stack", { snapshotId }),
};
