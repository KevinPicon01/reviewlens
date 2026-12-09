import { useCallback, useEffect, useState } from "react";
import type { RemoteThread } from "../bindings/RemoteThread";
import type { Side } from "../bindings/Side";
import { threadApi, toAppError } from "../lib/api";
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
        <span>{threads ? countsLabel(threads) : "Hilos en GitHub"}</span>
        {threads && threadCounts(threads).resolved > 0 && (
          <label className="flex items-center gap-1">
            <input type="checkbox" checked={showResolved} onChange={(e) => setShowResolved(e.target.checked)} />
            Mostrar resueltos
          </label>
        )}
        <button
          type="button"
          onClick={load}
          disabled={loading}
          className="ml-auto rounded border border-zinc-700 px-2 py-0.5 hover:bg-zinc-800 disabled:opacity-50"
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
      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto p-3">
        {threads?.length === 0 && <p className="text-xs text-zinc-500">Este PR no tiene comentarios de revision.</p>}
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
  const action = resolveAction(thread);
  const line = thread.line;
  const location = line === null ? `${thread.path} (obsoleto)` : `${thread.path}:${thread.startLine ?? line}${thread.startLine ? `-${line}` : ""}`;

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
    <article className={`rounded border text-sm ${thread.resolved ? "border-zinc-900 opacity-70" : "border-zinc-800"}`}>
      <header className="flex items-center gap-2 border-b border-zinc-800 px-2 py-1 text-xs">
        {line !== null && thread.side ? (
          <button
            type="button"
            onClick={() => onGoTo(thread.path, thread.side as Side, thread.startLine ?? line, line)}
            className="truncate font-mono text-sky-300 hover:underline"
            title="Ir a la linea en el diff"
          >
            {location}
          </button>
        ) : (
          <span className="truncate font-mono text-zinc-500" title="La linea ya no existe en el diff actual">
            {location}
          </span>
        )}
        {thread.resolved && (
          <span className="shrink-0 rounded bg-emerald-900/60 px-1.5 text-emerald-300">
            Resuelto{thread.resolvedBy ? ` por ${thread.resolvedBy}` : ""}
          </span>
        )}
        {thread.comments[0]?.htmlUrl && (
          <a
            href={thread.comments[0].htmlUrl}
            target="_blank"
            rel="noreferrer"
            className="ml-auto shrink-0 text-zinc-500 hover:text-zinc-300"
          >
            GitHub
          </a>
        )}
      </header>
      <ol className="divide-y divide-zinc-900">
        {thread.comments.map((c) => (
          <li key={c.id} className="px-2 py-1.5">
            <p className="text-xs text-zinc-500">
              <span className="text-zinc-300">{c.author}</span> {new Date(c.createdAt).toLocaleString()}
            </p>
            <p className="whitespace-pre-wrap break-words">{c.body}</p>
          </li>
        ))}
      </ol>
      <div className="space-y-1 border-t border-zinc-800 p-2">
        <textarea
          aria-label="Respuesta"
          rows={2}
          value={reply}
          onChange={(e) => {
            setReply(e.target.value);
            setConfirming(false);
          }}
          placeholder="Responder en el hilo"
          className="w-full rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-xs"
        />
        {error && (
          <p role="alert" className="text-xs text-red-400">
            {error}
          </p>
        )}
        {confirmingResolve && (
          <div className="flex items-center gap-2 text-xs">
            <span className="text-amber-300">
              Se {action.resolve ? "marcara como resuelto" : "reabrira"} en GitHub como {account ?? "la cuenta activa de gh"}.
            </span>
            <button
              type="button"
              onClick={changeResolved}
              disabled={changing}
              className="ml-auto rounded bg-sky-600 px-2 py-0.5 text-white disabled:opacity-50"
            >
              {changing ? "Enviando..." : "Confirmar"}
            </button>
            <button type="button" onClick={() => setConfirmingResolve(false)} className="text-zinc-400">
              Cancelar
            </button>
          </div>
        )}
        {confirming ? (
          <div className="flex items-center gap-2 text-xs">
            <span className="text-amber-300">Se publicara en GitHub como {account ?? "la cuenta activa de gh"}.</span>
            <button
              type="button"
              onClick={send}
              disabled={sending}
              className="ml-auto rounded bg-sky-600 px-2 py-0.5 text-white disabled:opacity-50"
            >
              {sending ? "Enviando..." : "Confirmar"}
            </button>
            <button type="button" onClick={() => setConfirming(false)} className="text-zinc-400">
              Cancelar
            </button>
          </div>
        ) : (
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={!reply.trim()}
              onClick={() => {
                setConfirmingResolve(false);
                setConfirming(true);
              }}
              className="rounded border border-zinc-700 px-2 py-0.5 text-xs hover:bg-zinc-800 disabled:opacity-40"
            >
              Responder
            </button>
            {!confirmingResolve && (
              <button
                type="button"
                disabled={!action.allowed}
                title={action.reason ?? undefined}
                onClick={() => setConfirmingResolve(true)}
                className="ml-auto rounded border border-zinc-700 px-2 py-0.5 text-xs hover:bg-zinc-800 disabled:opacity-40"
              >
                {action.label}
              </button>
            )}
          </div>
        )}
      </div>
    </article>
  );
}
