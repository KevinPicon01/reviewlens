import { useEffect, useRef, useState } from "react";
import type { AppError } from "../bindings/AppError";
import type { ChatMessage } from "../bindings/ChatMessage";
import type { ChatSession } from "../bindings/ChatSession";
import type { Reference } from "../bindings/Reference";
import type { Finding } from "../bindings/Finding";
import type { Selection } from "../bindings/Selection";
import { chatApi, sendMessage, toAppError } from "../lib/api";
import { splitByReferences } from "../lib/references";

type Props = {
  snapshotId: string;
  /** null = conversacion global del PR. */
  blockId: string | null;
  scopeLabel: string;
  selection: Selection | null;
  onClearSelection: () => void;
  /** Hallazgo en pantalla: la pregunta se responde sobre el y su codigo. */
  focus: Finding | null;
  onReference: (reference: Reference) => void;
  /** Convierte una respuesta en borrador editable. */
  onDraft: (text: string) => void;
};

const SUGGESTIONS = [
  "Que cambia aqui y por que?",
  "Que riesgos o casos borde ves?",
  "Que tests faltan para cubrir este cambio?",
];

export function ChatPanel({
  snapshotId,
  blockId,
  scopeLabel,
  selection,
  onClearSelection,
  focus,
  onReference,
  onDraft,
}: Props) {
  // El usuario puede quitar el foco de un hallazgo; vuelve al cambiar de hallazgo.
  const [dismissed, setDismissed] = useState<string | null>(null);
  const activeFocus = focus && focus.id !== dismissed ? focus : null;
  const [session, setSession] = useState<ChatSession | null>(null);
  const [question, setQuestion] = useState("");
  const [pending, setPending] = useState<string | null>(null);
  const [tool, setTool] = useState<string | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const bottom = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setSession(null);
    setError(null);
    chatApi
      .open(snapshotId, blockId)
      .then(setSession)
      .catch((e) => setError(toAppError(e)));
  }, [snapshotId, blockId]);

  useEffect(() => {
    bottom.current?.scrollIntoView({ block: "end" });
  }, [session?.messages.length, pending]);

  const append = (message: ChatMessage) =>
    setSession((s) => (s ? { ...s, messages: [...s.messages, message] } : s));

  const send = async (text: string) => {
    if (!session || pending !== null || !text.trim()) return;
    setError(null);
    setPending("");
    setTool(null);
    setQuestion("");
    try {
      await sendMessage(session.id, text, selection, activeFocus?.id ?? null, (event) => {
        switch (event.type) {
          case "accepted":
            append(event.message);
            break;
          case "textDelta":
            setPending((p) => (p ?? "") + event.text);
            break;
          case "toolStatus":
            setTool(event.detail ? `${event.tool}: ${event.detail}` : event.tool);
            break;
          case "done":
            append(event.message);
            break;
          case "failed":
            if (event.message) append(event.message);
            break;
        }
      });
      onClearSelection();
    } catch (e) {
      const err = toAppError(e);
      if (err.code !== "CANCELLED") setError(err);
      // Si fallo antes de guardar la pregunta, se devuelve al campo para no perderla.
      if (err.code === "INVALID_INPUT") setQuestion(text);
    } finally {
      setPending(null);
      setTool(null);
    }
  };

  const clear = async () => {
    if (!session || !window.confirm("Se borrara esta conversacion. Continuar?")) return;
    await chatApi.remove(session.id).catch((e) => setError(toAppError(e)));
    chatApi
      .open(snapshotId, blockId)
      .then(setSession)
      .catch((e) => setError(toAppError(e)));
  };

  return (
    <div aria-label="Chat con el agente" className="flex min-h-0 flex-1 flex-col">
      <header className="flex items-center gap-2 border-b border-zinc-800 px-3 py-2 text-xs">
        <span className="min-w-0 flex-1 truncate text-zinc-300" title={scopeLabel}>
          Chat: {scopeLabel}
        </span>
        {session && session.messages.length > 0 && (
          <button type="button" onClick={clear} disabled={pending !== null} className="text-zinc-500 hover:text-zinc-300">
            Borrar historial
          </button>
        )}
      </header>

      <div className="min-h-0 flex-1 space-y-3 overflow-y-auto px-3 py-3 text-sm">
        {session?.messages.length === 0 && pending === null && (
          <div className="space-y-2 text-xs text-zinc-500">
            <p>Pregunta sobre {blockId ? "este bloque" : "el PR"}. El agente solo puede leer; no modifica nada.</p>
            {SUGGESTIONS.map((s) => (
              <button
                key={s}
                type="button"
                onClick={() => send(s)}
                className="block w-full rounded border border-zinc-800 px-2 py-1 text-left text-zinc-300 hover:bg-zinc-900"
              >
                {s}
              </button>
            ))}
          </div>
        )}
        {session?.messages.map((m) => (
          <Message key={m.id} message={m} onReference={onReference} onDraft={onDraft} />
        ))}
        {pending !== null && (
          <div className="rounded bg-zinc-900 p-2">
            <p className="whitespace-pre-wrap break-words">{pending || "Pensando..."}</p>
            {tool && <p className="mt-1 text-xs text-zinc-500">Usando {tool}</p>}
          </div>
        )}
        {error && (
          <p role="alert" className="text-xs text-red-400">
            {error.message}
          </p>
        )}
        <div ref={bottom} />
      </div>

      <form
        className="space-y-2 border-t border-zinc-800 p-3"
        onSubmit={(e) => {
          e.preventDefault();
          send(question);
        }}
      >
        {activeFocus && (
          <div className="flex items-center gap-2 rounded-md border border-orange-900/60 bg-orange-950/20 px-2 py-1 text-xs">
            <span className="shrink-0 text-orange-300">Sobre:</span>
            <span className="min-w-0 flex-1 truncate text-zinc-200" title={activeFocus.title || activeFocus.hypothesis}>
              {activeFocus.title || activeFocus.hypothesis}
            </span>
            <button
              type="button"
              onClick={() => setDismissed(activeFocus.id)}
              className="text-zinc-400 hover:text-zinc-200"
              title="Preguntar sobre el bloque completo"
            >
              Quitar
            </button>
          </div>
        )}
        {selection && (
          <div className="flex items-center gap-2 text-xs text-sky-300">
            <span className="min-w-0 flex-1 truncate font-mono">
              {selection.path}:{selection.startLine}-{selection.endLine} ({selection.side === "LEFT" ? "anterior" : "nueva"})
            </span>
            <button type="button" onClick={onClearSelection} className="text-zinc-400 hover:text-zinc-200">
              Quitar
            </button>
          </div>
        )}
        <label htmlFor="chat-input" className="sr-only">
          Pregunta para el agente
        </label>
        <textarea
          id="chat-input"
          rows={3}
          value={question}
          onChange={(e) => setQuestion(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
              e.preventDefault();
              send(question);
            }
          }}
          placeholder="Pregunta... (Cmd+Enter para enviar)"
          className="w-full resize-none rounded-md border border-zinc-700 bg-zinc-900 px-2 py-1.5 text-sm placeholder:text-zinc-600"
        />
        <div className="flex justify-end gap-2">
          {pending !== null ? (
            <button
              type="button"
              onClick={() => session && chatApi.cancel(session.id)}
              className="rounded border border-zinc-700 px-3 py-1 text-xs hover:bg-zinc-800"
            >
              Cancelar
            </button>
          ) : (
            <button
              type="submit"
              disabled={!session || !question.trim()}
              className="rounded-md bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500 disabled:opacity-40"
            >
              Enviar
            </button>
          )}
        </div>
      </form>
    </div>
  );
}

function Message({
  message,
  onReference,
  onDraft,
}: {
  message: ChatMessage;
  onReference: (r: Reference) => void;
  onDraft: (text: string) => void;
}) {
  const user = message.role === "user";
  return (
    <div className={user ? "ml-6 rounded bg-sky-950/50 p-2" : "rounded bg-zinc-900 p-2"}>
      {user && message.selection && (
        <p className="mb-1 font-mono text-[11px] text-sky-300">
          {message.selection.path}:{message.selection.startLine}-{message.selection.endLine}
        </p>
      )}
      <p className="whitespace-pre-wrap break-words">
        {splitByReferences(message.content, message.references).map((part, i) =>
          part.reference ? (
            <button
              key={i}
              type="button"
              onClick={() => onReference(part.reference as Reference)}
              className="font-mono text-xs text-sky-300 underline hover:text-sky-200"
            >
              {part.reference.path}:{part.reference.startLine}
              {part.reference.endLine !== part.reference.startLine ? `-${part.reference.endLine}` : ""}
            </button>
          ) : (
            <span key={i}>{part.text}</span>
          ),
        )}
      </p>
      {message.status !== "complete" && (
        <p className="mt-1 text-xs text-amber-300">
          {message.status === "cancelled" ? "Respuesta cancelada (parcial)." : "La respuesta fallo (parcial)."}
        </p>
      )}
      {!user && message.content && (
        <button
          type="button"
          onClick={() => onDraft(message.content)}
          className="mt-1 text-xs text-zinc-500 hover:text-sky-300"
        >
          Convertir en borrador
        </button>
      )}
    </div>
  );
}
