//! Modelo de dominio de ReviewLens.
//!
//! Este crate no depende de Tauri, del sistema de archivos ni de procesos externos.
//! Los tipos marcados con `#[ts(export)]` son el contrato con la UI: se exportan a
//! `apps/desktop/src/bindings` al correr `cargo test`.

pub mod agent;
pub mod analysis;
pub mod chat;
pub mod context;
pub mod delta;
pub mod diff;
pub mod error;
pub mod health;
pub mod inbox;
pub mod pr;
pub mod review;
pub mod stack;

pub use agent::AgentEvent;
pub use analysis::{
    Analysis, AnalysisActivity, AnalysisProgress, Block, Category, Confidence, Coverage, Evidence,
    EvidenceKind, Finding, Fragment, PrImage, Risk, Severity,
};
pub use analysis::{FindingReview, FindingState, Scope};
pub use chat::{
    ChatEvent, ChatMessage, ChatSession, MessageStatus, Reference, Role, Selection, SetupTurn,
};
pub use context::{CodeContext, ContextLine, Side, WorkspaceStatus, context_target};
pub use context::{CodeSymbol, CodeSymbolKind, SymbolContext};
pub use delta::{Checkpoint, DeltaMode, ReviewDelta};
pub use diff::{DiffLine, FileChange, FileStatus, Hunk, LineKind};
pub use error::{AppError, ErrorCode};
pub use health::{
    AgentInfo, AgentKind, GhAccount, HealthReport, RepoAccounts, SetupAction, ToolStatus,
};
pub use inbox::{Inbox, InboxEntry, InboxItem, InboxScope, LocalReviewState};
pub use pr::{PrRef, PullRequestMeta, Snapshot, SnapshotSummary};
pub use review::{
    BlockReview, BlockState, Draft, DraftInput, DraftStatus, Publication, PublicationStatus,
    RemoteReview, ReviewEvent, ReviewPreview,
};
pub use review::{
    CommentPreview, RemoteComment, RemoteThread, ThreadList, ThreadState, apply_thread_states,
    group_threads,
};
pub use stack::{ParentPr, StackInfo, StackStatus};
