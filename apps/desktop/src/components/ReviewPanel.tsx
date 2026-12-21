import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useRef, useState } from "react";
import type { AppError } from "../bindings/AppError";
import type { Draft } from "../bindings/Draft";
import type { Publication } from "../bindings/Publication";
import type { ReviewEvent } from "../bindings/ReviewEvent";
import type { ReviewPreview } from "../bindings/ReviewPreview";
import type { Selection } from "../bindings/Selection";
import { reviewApi, toAppError } from "../lib/api";
import { type DraftAction, STATUS_LABEL, draftActions, finishPlan, isActive } from "../lib/drafts";
import type { CommentPreview } from "../bindings/CommentPreview";

export function anchorLabel(d: { path: string | null; line: number | null; startLine: number | null; side: string }) {
  if (!d.path || d.line === null) return "Comentario general";
  const range = d.startLine !== null ? `${d.startLine}-${d.line}` : `${d.line}`;
  return `${d.path}:${range}${d.side === "LEFT" ? " (anterior)" : ""}`;
}

/** Borradores del snapshot: crear (anclado a la seleccion o general), editar y borrar. */
export function DraftsPanel({
  snapshotId,
  drafts,
  onChange,
  onCreated,
  selection,
  prefill,
  onPrefillUsed,
}: {
  snapshotId: string;
  drafts: Draft[];
  onChange: () => void;
  /** Se llama tras crear un borrador nuevo. */
  onCreated?: () => void;
  selection: Selection | null;
  prefill: string | null;
  onPrefillUsed: () => void;
}) {
  const [body, setBody] = useState("");
  const [error, setError] = useState<AppError | null>(null);
  const [editing, setEditing] = useState<{ id: string; body: string } | null>(null);
  const [publishing, setPublishing] = useState<string | null>(null);

  useEffect(() => {
    if (prefill !== null) {
      setBody(prefill);
      onPrefillUsed();
    }
  }, [prefill, onPrefillUsed]);

  const run = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
      onChange();
      return true;
    } catch (e) {
      setError(toAppError(e));
      return false;
    }
  };

  const add = async () => {
    const input = selection
      ? {
          path: selection.path,
          side: selection.side,
          line: selection.endLine,
          startLine: selection.startLine < selection.endLine ? selection.startLine : null,
          body,
        }
      : { path: null, side: "RIGHT" as const, line: null, startLine: null, body };
    if (await run(() => reviewApi.createDraft(snapshotId, input))) {
      setBody("");
      onCreated?.();
    }
  };

  const active = drafts.filter((d) => isActive(d.status));
  const history = drafts.filter((d) => !isActive(d.status));
  const toApprove = drafts.filter((d) => d.status === "pending");
  const selectionAnchor = selection
    ? {
        path: selection.path,
        side: selection.side,
        line: selection.endLine,
        startLine: selection.startLine < selection.endLine ? selection.startLine : null,
        body: "",
      }
    : null;

  const act = (d: Draft, action: DraftAction) => {
    switch (action) {
      case "edit":
        return setEditing({ id: d.id, body: d.body });
      case "approve":
        return run(() => reviewApi.approveDraft(d.id, d.version));
      case "discard":
        return run(() => reviewApi.discardDraft(d.id, d.version));
      case "restore":
        return run(() => reviewApi.restoreDraft(d.id, d.version));
      case "delete":
        return window.confirm("Borrar este borrador de forma permanente?") && run(() => reviewApi.deleteDraft(d.id));
      case "reanchor":
        return selectionAnchor && run(() => reviewApi.reanchorDraft(d.id, d.version, selectionAnchor));
      case "publish":
        return setPublishing(d.id);
    }
  };

  const ACTION_LABEL: Record<DraftAction, string> = {
    edit: "Editar",
    approve: "Aprobar",
    publish: "Publicar ahora",
    discard: "Descartar",
    delete: "Borrar",
    reanchor: "Reanclar a la seleccion",
    restore: "Restaurar",
  };

  const card = (d: Draft) => {
    const status = STATUS_LABEL[d.status];
    const anchored = Boolean(d.path && d.line !== null);
    return (
      <div key={d.id} className="rounded border border-zinc-800 p-2">
        <p className="mb-1 flex items-baseline gap-2 text-[11px]">
          <span className="truncate font-mono text-sky-300">{anchorLabel(d)}</span>
          <span className={`ml-auto shrink-0 ${status.tone}`}>{status.text}</span>
        </p>
        {editing?.id === d.id ? (
          <>
            <textarea
              aria-label="Editar borrador"
              rows={4}
              value={editing.body}
              onChange={(e) => setEditing({ id: d.id, body: e.target.value })}
              className="w-full rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-sm"
            />
            {d.status === "approved" && <p className="text-[11px] text-amber-300">Guardar retira la aprobacion.</p>}
            <div className="mt-1 flex justify-end gap-2 text-xs">
              <button type="button" onClick={() => setEditing(null)} className="text-zinc-400 hover:text-zinc-200">
                Cancelar
              </button>
              <button
                type="button"
                onClick={async () => {
                  if (await run(() => reviewApi.updateDraft(d.id, editing.body, d.version))) setEditing(null);
                }}
                className="rounded bg-sky-600 px-2 py-0.5 text-white hover:bg-sky-500"
              >
                Guardar
              </button>
            </div>
          </>
        ) : (
          <>
            <p className={`whitespace-pre-wrap break-words ${d.status === "discarded" ? "text-zinc-500 line-through" : ""}`}>
              {d.body}
            </p>
            {publishing === d.id ? (
              <PublishComment draft={d} onDone={() => { setPublishing(null); onChange(); }} />
            ) : (
              <div className="mt-1 flex flex-wrap justify-end gap-x-3 text-xs text-zinc-500">
                {d.remoteUrl && (
                  <button type="button" onClick={() => openUrl(d.remoteUrl as string)} className="text-sky-300 hover:underline">
                    Ver en GitHub
                  </button>
                )}
                {draftActions(d.status, anchored).map((a) => (
                  <button
                    key={a}
                    type="button"
                    disabled={a === "reanchor" && !selectionAnchor}
                    title={a === "reanchor" && !selectionAnchor ? "Selecciona lineas en el diff primero" : undefined}
                    onClick={() => act(d, a)}
                    className={`hover:text-zinc-200 disabled:opacity-40 ${a === "approve" ? "text-emerald-300" : ""}`}
                  >
                    {ACTION_LABEL[a]}
                  </button>
                ))}
              </div>
            )}
          </>
        )}
      </div>
    );
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="min-h-0 flex-1 space-y-2 overflow-y-auto px-3 py-3 text-sm">
        {active.length === 0 && (
          <p className="text-xs text-zinc-500">
            Selecciona codigo en el diff y pulsa Comentar, elige lineas por su numero (Shift+clic para un rango) o
            escribe un comentario general. Aprueba los que quieras incluir en la revision final.
          </p>
        )}
        {toApprove.length > 1 && (
          <button
            type="button"
            onClick={() => run(() => Promise.all(toApprove.map((d) => reviewApi.approveDraft(d.id, d.version))))}
            className="text-xs text-emerald-300 hover:underline"
          >
            Aprobar los {toApprove.length} borradores
          </button>
        )}
        {active.map(card)}
        {history.length > 0 && (
          <details className="pt-2">
            <summary className="cursor-pointer text-xs text-zinc-500">Historial ({history.length})</summary>
            <div className="mt-2 space-y-2">{history.map(card)}</div>
          </details>
        )}
        {error && (
          <p role="alert" className="text-xs text-red-400">
            {error.message}
          </p>
        )}
      </div>
      <div className="space-y-2 border-t border-zinc-800 p-3">
        <p className="font-mono text-[11px] text-sky-300">
          {selection ? anchorLabel({ ...selection, line: selection.endLine, startLine: selection.startLine < selection.endLine ? selection.startLine : null }) : "Comentario general"}
        </p>
        <label htmlFor="draft-input" className="sr-only">
          Nuevo comentario
        </label>
        <textarea
          id="draft-input"
          rows={3}
          value={body}
          onChange={(e) => setBody(e.target.value)}
          placeholder="Escribe un comentario..."
          className="w-full resize-none rounded-md border border-zinc-700 bg-zinc-900 px-2 py-1.5 text-sm placeholder:text-zinc-600"
        />
        <div className="flex justify-end">
          <button
            type="button"
            onClick={add}
            disabled={!body.trim()}
            className="rounded-md bg-sky-600 px-3 py-1 text-xs font-medium text-white hover:bg-sky-500 disabled:opacity-40"
          >
            Agregar borrador
          </button>
        </div>
      </div>
    </div>
  );
}

/** Publicacion individual: vista previa exacta y confirmacion explicita. */
function PublishComment({ draft, onDone }: { draft: Draft; onDone: () => void }) {
  const [preview, setPreview] = useState<CommentPreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [result, setResult] = useState<Draft | null>(null);

  useEffect(() => {
    reviewApi
      .previewComment(draft.id)
      .then(setPreview)
      .catch((e) => setError(toAppError(e).message));
  }, [draft.id]);

  const publish = async () => {
    if (!preview) return;
    setBusy(true);
    setError(null);
    try {
      setResult(await reviewApi.publishComment(draft.id, preview.payloadHash));
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mt-2 space-y-1 rounded border border-zinc-700 bg-zinc-900 p-2 text-xs" role="group" aria-label="Publicar ahora">
      {result ? (
        <p className={result.status === "published" ? "text-emerald-300" : "text-amber-300"}>
          {result.status === "published"
            ? "Comentario publicado en GitHub."
            : "No se pudo confirmar el envio. Revisa el PR; al reintentar se verificara primero para no duplicarlo."}
        </p>
      ) : preview ? (
        <p>
          Publicaras como <strong>{preview.identity}</strong> en <strong>{preview.repo}</strong> #{preview.number}, sobre el
          commit <span className="font-mono">{preview.headSha.slice(0, 7)}</span>, solo este comentario.
        </p>
      ) : (
        !error && <p className="text-zinc-500">Preparando vista previa...</p>
      )}
      {error && (
        <p role="alert" className="text-red-400">
          {error}
        </p>
      )}
      <div className="flex justify-end gap-2">
        <button type="button" onClick={onDone} className="text-zinc-400 hover:text-zinc-200">
          {result ? "Cerrar" : "Cancelar"}
        </button>
        {!result && (
          <button
            type="button"
            onClick={publish}
            disabled={!preview || busy}
            className="rounded bg-emerald-600 px-2 py-0.5 text-white hover:bg-emerald-500 disabled:opacity-50"
          >
            {busy ? "Publicando..." : "Confirmar y publicar"}
          </button>
        )}
      </div>
    </div>
  );
}

const EVENTS: { value: ReviewEvent; label: string; hint: string }[] = [
  { value: "COMMENT", label: "Comentar", hint: "Feedback sin aprobar ni bloquear." },
  { value: "APPROVE", label: "Aprobar", hint: "Aprueba el PR en este commit." },
  { value: "REQUEST_CHANGES", label: "Solicitar cambios", hint: "Bloquea hasta que se atiendan los comentarios." },
];

/** Revision final: decision, mensaje, vista previa exacta y confirmacion explicita. */
export function ReviewDialog({
  snapshotId,
  onClose,
  onPublished,
}: {
  snapshotId: string;
  onClose: () => void;
  onPublished: () => void;
}) {
  const [event, setEvent] = useState<ReviewEvent>("COMMENT");
  const [body, setBody] = useState("");
  const [preview, setPreview] = useState<ReviewPreview | null>(null);
  const [result, setResult] = useState<Publication | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [unconfirmed, setUnconfirmed] = useState(0);
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [excluded, setExcluded] = useState<Set<string>>(new Set());
  const dialog = useRef<HTMLDialogElement>(null);
  const plan = finishPlan(drafts, excluded);

  useEffect(() => {
    dialog.current?.showModal();
    reviewApi
      .drafts(snapshotId)
      .then(setDrafts)
      .catch(() => setDrafts([]));
    reviewApi
      .publications(snapshotId)
      .then((all) => setUnconfirmed(all.filter((p) => p.status === "unknown").length))
      .catch(() => setUnconfirmed(0));
  }, [snapshotId]);

  // Cualquier cambio invalida la vista previa: la confirmacion es de un contenido exacto.
  useEffect(() => setPreview(null), [event, body, excluded]);

  const toggle = (id: string) =>
    setExcluded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  const doPreview = async () => {
    setBusy(true);
    setError(null);
    try {
      // Los borradores marcados se aprueban aqui: no hace falta aprobarlos uno por uno antes.
      if (plan.toApprove.length > 0) {
        await Promise.all(plan.toApprove.map((d) => reviewApi.approveDraft(d.id, d.version)));
        setDrafts(await reviewApi.drafts(snapshotId));
        onPublished();
      }
      setPreview(await reviewApi.preview(snapshotId, event, body));
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setBusy(false);
    }
  };

  const publish = async () => {
    if (!preview) return;
    setBusy(true);
    setError(null);
    try {
      const publication = await reviewApi.publish(snapshotId, event, body, preview.payloadHash);
      setResult(publication);
      onPublished();
    } catch (e) {
      setError(toAppError(e));
      setPreview(null);
    } finally {
      setBusy(false);
    }
  };

  return (
    <dialog
      ref={dialog}
      onClose={onClose}
      aria-labelledby="review-title"
      className="m-auto max-h-[85vh] w-[640px] overflow-y-auto rounded-lg border border-zinc-700 bg-zinc-950 p-5 text-zinc-100 backdrop:bg-black/60"
    >
      <div className="flex items-start justify-between">
        <h2 id="review-title" className="text-base font-semibold">
          Finalizar revision
        </h2>
        <button type="button" onClick={() => dialog.current?.close()} className="text-sm text-zinc-400 hover:text-zinc-200">
          Cerrar
        </button>
      </div>
      {unconfirmed > 0 && !result && (
        <p role="status" className="mt-3 rounded border border-amber-800 bg-amber-950/40 p-2 text-xs text-amber-200">
          Un intento anterior no se pudo confirmar. Revisa el PR en GitHub; si publicas el mismo contenido, ReviewLens
          verificara primero si ya llego para no duplicarlo.
        </p>
      )}

      {result ? (
        <Receipt publication={result} />
      ) : (
        <div className="mt-4 space-y-4 text-sm">
          <fieldset className="space-y-1">
            <legend className="mb-1 text-xs font-medium uppercase tracking-wide text-zinc-500">Decision</legend>
            {EVENTS.map((e) => (
              <label key={e.value} className="flex cursor-pointer items-baseline gap-2">
                <input
                  type="radio"
                  name="event"
                  checked={event === e.value}
                  onChange={() => setEvent(e.value)}
                  className="accent-sky-500"
                />
                <span>{e.label}</span>
                <span className="text-xs text-zinc-500">{e.hint}</span>
              </label>
            ))}
          </fieldset>
          <fieldset className="space-y-1.5">
            <legend className="mb-1 text-xs font-medium uppercase tracking-wide text-zinc-500">
              Comentarios a publicar
            </legend>
            {plan.candidates.length === 0 && (
              <p className="text-xs text-zinc-500">No tienes comentarios en borrador; puedes publicar solo la decision.</p>
            )}
            {plan.candidates.map((d) => (
              <label key={d.id} className="flex cursor-pointer items-start gap-2 overflow-hidden rounded border border-zinc-800 p-2">
                <input
                  type="checkbox"
                  checked={d.status === "approved" || !excluded.has(d.id)}
                  disabled={d.status === "approved"}
                  onChange={() => toggle(d.id)}
                  className="mt-0.5 accent-sky-500"
                />
                <span className="min-w-0 flex-1">
                  <span className="block truncate text-xs text-sky-300" title={anchorLabel(d)}>
                    {d.path ? `${d.path.split("/").pop()} · lineas ${anchorLabel(d).split(":").pop()}` : "Comentario general"}
                  </span>
                  <span className="line-clamp-2 text-xs text-zinc-300">{d.body}</span>
                  {d.status === "approved" && (
                    <span className="text-[11px] text-zinc-500">Ya aprobado. Para quitarlo, descartalo en Borradores.</span>
                  )}
                </span>
              </label>
            ))}
            {plan.blocked.length > 0 && (
              <p className="text-xs text-amber-300">
                {plan.blocked.length} comentario(s) quedaron obsoletos porque su linea cambio; reanclalos en Borradores
                para incluirlos.
              </p>
            )}
          </fieldset>
          <div>
            <label htmlFor="review-body" className="mb-1 block text-xs font-medium uppercase tracking-wide text-zinc-500">
              Mensaje general
            </label>
            <textarea
              id="review-body"
              rows={4}
              value={body}
              onChange={(e) => setBody(e.target.value)}
              className="w-full rounded-md border border-zinc-700 bg-zinc-900 px-2 py-1.5"
            />
          </div>

          {preview && (
            <section aria-label="Vista previa" className="space-y-2 rounded border border-zinc-800 p-3 text-xs">
              <p>
                Publicaras como <strong>{preview.identity}</strong> en <strong>{preview.repo}</strong> #{preview.number},
                sobre el commit <span className="font-mono">{preview.headSha.slice(0, 7)}</span>.
              </p>
              <p>
                {EVENTS.find((e) => e.value === preview.event)?.label} con {preview.comments.length} comentario(s) en
                lineas.
              </p>
              {preview.body && <p className="whitespace-pre-wrap rounded bg-zinc-900 p-2">{preview.body}</p>}
              <ul className="space-y-1">
                {preview.comments.map((c) => (
                  <li key={c.id} className="rounded bg-zinc-900 p-2">
                    <span className="font-mono text-sky-300">{anchorLabel(c)}</span>
                    <p className="whitespace-pre-wrap">{c.body}</p>
                  </li>
                ))}
              </ul>
              {preview.warnings.length > 0 && (
                <ul className="list-disc pl-5 text-amber-300">
                  {preview.warnings.map((w, i) => (
                    <li key={i}>{w}</li>
                  ))}
                </ul>
              )}
              <details>
                <summary className="cursor-pointer text-zinc-500">JSON exacto que se enviara</summary>
                <pre className="mt-1 overflow-x-auto whitespace-pre-wrap break-all rounded bg-zinc-900 p-2 font-mono">
                  {JSON.stringify(JSON.parse(preview.payload), null, 2)}
                </pre>
              </details>
            </section>
          )}

          {error && (
            <p role="alert" className="text-red-400">
              {error.message}
            </p>
          )}

          <div className="flex justify-end gap-2">
            {preview ? (
              <button
                type="button"
                onClick={publish}
                disabled={busy}
                className="rounded-md bg-emerald-600 px-4 py-1.5 font-medium text-white hover:bg-emerald-500 disabled:opacity-50"
              >
                {busy ? "Publicando..." : "Confirmar y publicar en GitHub"}
              </button>
            ) : (
              <button
                type="button"
                onClick={doPreview}
                disabled={busy}
                className="rounded-md bg-sky-600 px-4 py-1.5 font-medium text-white hover:bg-sky-500 disabled:opacity-50"
              >
                {busy ? "Preparando..." : "Ver vista previa"}
              </button>
            )}
          </div>
        </div>
      )}
    </dialog>
  );
}

function Receipt({ publication }: { publication: Publication }) {
  const tone =
    publication.status === "published"
      ? "text-emerald-300"
      : publication.status === "unknown"
        ? "text-amber-300"
        : "text-red-400";
  const label = {
    published: "Revision publicada en GitHub.",
    failed: "GitHub rechazo la revision. Tus borradores siguen guardados.",
    unknown: "No se pudo confirmar la publicacion.",
    pending: "Publicacion en curso.",
  }[publication.status];
  return (
    <div className="mt-4 space-y-2 text-sm" role="status">
      <p className={tone}>{label}</p>
      {publication.message && <p className="text-zinc-400">{publication.message}</p>}
      {publication.warnings.map((w, i) => (
        <p key={i} className="text-amber-300">
          {w}
        </p>
      ))}
      {publication.htmlUrl && (
        <button
          type="button"
          onClick={() => openUrl(publication.htmlUrl as string)}
          className="text-sky-300 underline hover:text-sky-200"
        >
          Ver en GitHub
        </button>
      )}
      <p className="text-xs text-zinc-500">El estado final de aprobacion y checks lo determina GitHub.</p>
    </div>
  );
}
