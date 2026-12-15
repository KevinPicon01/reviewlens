import { useCallback, useEffect, useState } from "react";
import type { RemoteThread } from "../bindings/RemoteThread";
import type { Side } from "../bindings/Side";
import { threadApi, toAppError } from "../lib/api";
import { avatar } from "../lib/avatar";
import { inlineParts, parseComment } from "../lib/commentFormat";
import { resolveAction, threadCounts } from "../lib/threads";

type Props = {
  snapshotId: string;
  /** Cuenta con la que se publicaria, para mostrarla antes de confirmar. */
  account: string | null;
  onGoTo: (path: string, side: Side, startLine: number, endLine: number) => void;
};

/** Conversaciones existentes del PR en GitHub, con respuesta confirmada. */
export function ThreadsPanel({ snapshotId, account, onGoTo }: Props) {
  const [threads, setThreads] = useState<RemoteThread[] | null>(null);
  const [warning, setWarning] = useState<string | null>(null);
  const [showResolved, setShowResolved] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await threadApi.list(snapshotId);
      setThreads(list.threads);
      setWarning(list.warning);
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setLoading(false);
    }
  }, [snapshotId]);

  useEffect(() => {
    load();
  }, [load]);

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center gap-2 border-b border-zinc-800 px-3 py-2 text-xs text-zinc-400">
        <span className="font-medium text-zinc-300">{threads ? countsLabel(threads) : "Hilos en GitHub"}</span>
        {threads && threadCounts(threads).resolved > 0 && (
          <button
            type="button"
            aria-pressed={showResolved}
            onClick={() => setShowResolved((v) => !v)}
            className={`rounded-full border px-2 py-0.5 ${showResolved ? "border-sky-700 bg-sky-950/60 text-sky-200" : "border-zinc-700 hover:bg-zinc-800"}`}
          >
            {showResolved ? "Ocultar resueltos" : "Ver resueltos"}
          </button>
        )}
        <button
          type="button"
          onClick={load}
          disabled={loading}
          title="Recargar desde GitHub"
          className="ml-auto rounded-md px-2 py-0.5 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-200 disabled:opacity-50"
        >
          {loading ? "Cargando..." : "Recargar"}
        </button>
      </div>
      {error && (
        <p role="alert" className="px-3 py-2 text-xs text-red-400">
          {error}
        </p>
      )}
      {warning && <p className="px-3 py-2 text-xs text-amber-300">{warning}</p>}
      <div className="min-h-0 flex-1 space-y-2.5 overflow-y-auto p-3">
        {threads?.length === 0 && <p className="py-6 text-center text-xs text-zinc-500">Este PR no tiene comentarios de revision.</p>}
        {threads?.filter((t) => showResolved || !t.resolved).map((t) => (
          <Thread key={t.rootId} thread={t} snapshotId={snapshotId} account={account} onGoTo={onGoTo} onSent={load} />
        ))}
      </div>
    </div>
  );
}

function countsLabel(threads: RemoteThread[]): string {
  const { open, resolved } = threadCounts(threads);
  return resolved > 0 ? `${open} abiertos, ${resolved} resueltos` : `${open} hilos en GitHub`;
}

function Thread({
  thread,
  snapshotId,
  account,
  onGoTo,
  onSent,
}: {
  thread: RemoteThread;
  snapshotId: string;
  account: string | null;
  onGoTo: Props["onGoTo"];
  onSent: () => void;
}) {
  const [reply, setReply] = useState("");
  const [confirming, setConfirming] = useState(false);
  const [sending, setSending] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [confirmingResolve, setConfirmingResolve] = useState(false);
  const [changing, setChanging] = useState(false);
  const [open, setOpen] = useState(!thread.resolved);
  const [writing, setWriting] = useState(false);
  const [showReplies, setShowReplies] = useState(false);
  const action = resolveAction(thread);
  const [first, ...replies] = thread.comments;
  const fileName = thread.path.split("/").pop() ?? thread.path;
  const line = thread.line;
  const lines = line === null ? "obsoleto" : thread.startLine && thread.startLine !== line ? `lineas ${thread.startLine}-${line}` : `linea ${line}`;

  const send = async () => {
    setSending(true);
    setError(null);
    try {
      await threadApi.reply(snapshotId, thread.rootId, reply);
      setReply("");
      setConfirming(false);
      onSent();
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setSending(false);
    }
  };

  const changeResolved = async () => {
    setChanging(true);
    setError(null);
    try {
      await threadApi.setResolved(snapshotId, thread.rootId, action.resolve);
      setConfirmingResolve(false);
      onSent();
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setChanging(false);
    }
  };

  return (
    <article
      className={`overflow-hidden rounded-xl border text-sm ${thread.resolved ? "border-zinc-800/60 bg-zinc-950" : "border-zinc-800 bg-zinc-900/40"}`}
    >
      <header className="flex items-center gap-2 px-3 py-2">
        <button
          type="button"
          onClick={() => setOpen((v) => !v)}
          aria-expanded={open}
          className="flex min-w-0 flex-1 items-center gap-2 text-left"
          title={thread.path}
        >
          <span className={`text-zinc-500 transition-transform ${open ? "rotate-90" : ""}`} aria-hidden="true">
            ›
          </span>
          <span className="truncate font-mono text-xs text-zinc-200">{fileName}</span>
          <span className="shrink-0 text-[11px] text-zinc-500">{lines}</span>
        </button>
        {thread.resolved ? (
          <span className="shrink-0 rounded-full bg-emerald-950 px-2 py-0.5 text-[11px] text-emerald-300" title={thread.resolvedBy ? `Por ${thread.resolvedBy}` : undefined}>
            Resuelto
          </span>
        ) : (
          <span className="shrink-0 rounded-full bg-amber-950/70 px-2 py-0.5 text-[11px] text-amber-300">Abierto</span>
        )}
      </header>

      {!open && first && (
        <button type="button" onClick={() => setOpen(true)} className="block w-full truncate px-3 pb-2 text-left text-xs text-zinc-500">
          {parseComment(first.body).title ?? first.body.split("\n")[0]}
        </button>
      )}

      {open && (
        <>
          {first && <Comment comment={first} />}
          {replies.length > 0 && (
            <div className="border-t border-zinc-800/70">
              {showReplies ? (
                replies.map((c) => <Comment key={c.id} comment={c} compact />)
              ) : (
                <button
                  type="button"
                  onClick={() => setShowReplies(true)}
                  className="w-full px-3 py-1.5 text-left text-xs text-sky-300 hover:bg-zinc-800/50"
                >
                  Ver {replies.length} {replies.length === 1 ? "respuesta" : "respuestas"}
                </button>
              )}
            </div>
          )}

          <div className="space-y-2 border-t border-zinc-800/70 px-3 py-2">
            {writing && (
              <textarea
                aria-label="Respuesta"
                rows={3}
                autoFocus
                value={reply}
                onChange={(e) => {
                  setReply(e.target.value);
                  setConfirming(false);
                }}
                placeholder="Escribe tu respuesta"
                className="w-full rounded-lg border border-zinc-700 bg-zinc-950 px-2.5 py-1.5 text-sm focus:border-zinc-500 focus:outline-none"
              />
            )}
            {error && (
              <p role="alert" className="text-xs text-red-400">
                {error}
              </p>
            )}
            {confirmingResolve && (
              <div className="flex items-center gap-2 rounded-lg bg-amber-950/30 px-2 py-1.5 text-xs">
                <span className="text-amber-200">
                  Se {action.resolve ? "marcara como resuelto" : "reabrira"} en GitHub como {account ?? "la cuenta activa de gh"}.
                </span>
                <button
                  type="button"
                  onClick={changeResolved}
                  disabled={changing}
                  className="ml-auto shrink-0 rounded-md bg-sky-600 px-2 py-0.5 text-white disabled:opacity-50"
                >
                  {changing ? "Enviando..." : "Confirmar"}
                </button>
                <button type="button" onClick={() => setConfirmingResolve(false)} className="shrink-0 text-zinc-400">
                  Cancelar
                </button>
              </div>
            )}
            {confirming ? (
              <div className="flex items-center gap-2 rounded-lg bg-amber-950/30 px-2 py-1.5 text-xs">
                <span className="text-amber-200">Se publicara en GitHub como {account ?? "la cuenta activa de gh"}.</span>
                <button
                  type="button"
                  onClick={send}
                  disabled={sending}
                  className="ml-auto shrink-0 rounded-md bg-sky-600 px-2 py-0.5 text-white disabled:opacity-50"
                >
                  {sending ? "Enviando..." : "Confirmar"}
                </button>
                <button type="button" onClick={() => setConfirming(false)} className="shrink-0 text-zinc-400">
                  Cancelar
                </button>
              </div>
            ) : (
              <div className="flex items-center gap-1.5 text-xs">
                {writing ? (
                  <>
                    <button
                      type="button"
                      disabled={!reply.trim()}
                      onClick={() => {
                        setConfirmingResolve(false);
                        setConfirming(true);
                      }}
                      className="rounded-md bg-sky-600 px-2.5 py-1 font-medium text-white hover:bg-sky-500 disabled:opacity-40"
                    >
                      Enviar
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setWriting(false);
                        setReply("");
                      }}
                      className="rounded-md px-2 py-1 text-zinc-400 hover:text-zinc-200"
                    >
                      Cancelar
                    </button>
                  </>
                ) : (
                  <button
                    type="button"
                    onClick={() => setWriting(true)}
                    className="rounded-md border border-zinc-700 px-2.5 py-1 text-zinc-200 hover:bg-zinc-800"
                  >
                    Responder
                  </button>
                )}
                {line !== null && thread.side && (
                  <button
                    type="button"
                    onClick={() => onGoTo(thread.path, thread.side as Side, thread.startLine ?? line, line)}
                    className="rounded-md px-2 py-1 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-200"
                  >
                    Ver codigo
                  </button>
                )}
                {first?.htmlUrl && (
                  <a
                    href={first.htmlUrl}
                    target="_blank"
                    rel="noreferrer"
                    className="rounded-md px-2 py-1 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-200"
                  >
                    GitHub
                  </a>
                )}
                {!confirmingResolve && (
                  <button
                    type="button"
                    disabled={!action.allowed}
                    title={action.reason ?? undefined}
                    onClick={() => setConfirmingResolve(true)}
                    className="ml-auto rounded-md px-2 py-1 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-200 disabled:opacity-40"
                  >
                    {action.label}
                  </button>
                )}
              </div>
            )}
          </div>
        </>
      )}
    </article>
  );
}

function Comment({ comment, compact = false }: { comment: RemoteThread["comments"][number]; compact?: boolean }) {
  const parsed = parseComment(comment.body);
  const who = avatar(comment.author);
  return (
    <div className={`px-3 ${compact ? "py-2" : "pb-3 pt-1"}`}>
      <div className="mb-1.5 flex items-center gap-2 text-xs">
        <span
          className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full text-[9px] font-semibold text-white"
          style={{ backgroundColor: `hsl(${who.hue} 45% 32%)` }}
          aria-hidden="true"
        >
          {who.initials}
        </span>
        <span className="font-medium text-zinc-300">{comment.author}</span>
        <span className="text-zinc-600">{new Date(comment.createdAt).toLocaleDateString()}</span>
      </div>
      {parsed.title && <p className="mb-1 font-semibold leading-snug text-zinc-100">{parsed.title}</p>}
      {parsed.body.map((p, i) => (
        <p key={i} className="mb-1.5 whitespace-pre-wrap break-words leading-relaxed text-zinc-300">
          <Inline text={p} />
        </p>
      ))}
      {parsed.sections.length > 0 && (
        <dl className="mt-2 space-y-2">
          {parsed.sections.map((s, i) => (
            <div key={i} className="rounded-lg bg-zinc-950/60 px-2.5 py-2">
              <dt className="mb-0.5 text-[11px] font-medium uppercase tracking-wide text-zinc-500">{s.label}</dt>
              <dd className="whitespace-pre-wrap break-words leading-relaxed text-zinc-300">
                <Inline text={s.text} />
              </dd>
            </div>
          ))}
        </dl>
      )}
    </div>
  );
}

function Inline({ text }: { text: string }) {
  return (
    <>
      {inlineParts(text).map((part, i) =>
        part.kind === "bold" ? (
          <strong key={i} className="font-semibold text-zinc-100">
            {part.text}
          </strong>
        ) : part.kind === "code" ? (
          <code key={i} className="rounded bg-zinc-800 px-1 py-px font-mono text-[12px] text-zinc-200">
            {part.text}
          </code>
        ) : (
          <span key={i}>{part.text}</span>
        ),
      )}
    </>
  );
}
