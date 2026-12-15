import { useEffect, useState } from "react";
import type { ContextLine } from "../bindings/ContextLine";
import type { Draft } from "../bindings/Draft";
import type { Evidence } from "../bindings/Evidence";
import type { FileChange } from "../bindings/FileChange";
import { api, reviewApi, toAppError } from "../lib/api";
import { type Anchor, draftsInRange, evidenceExcerpt, generalBody } from "../lib/excerpt";

const EVIDENCE_KIND = { observation: "Observacion", inference: "Inferencia", hypothesis: "Hipotesis" } as const;
const KIND_TONE = { observation: "text-sky-300", inference: "text-violet-300", hypothesis: "text-amber-300" } as const;
const ROW_TONE = { ADD: "bg-emerald-950/50", DELETE: "bg-red-950/50", CONTEXT: "" } as const;
const PREFIX = { ADD: "+", DELETE: "-", CONTEXT: " " } as const;

type Props = {
  snapshotId: string;
  files: FileChange[];
  evidence: Evidence;
  drafts: Draft[];
  /** Texto sugerido al abrir el comentario. */
  suggestion: string;
  onDraftsChanged: () => void;
  onOpenInDiff: (evidence: Evidence) => void;
};

/** Lineas que cita la evidencia, resaltadas, con su nota y un comentario anclado ahi mismo. */
export function CodeExcerpt({ snapshotId, files, evidence, drafts, suggestion, onDraftsChanged, onOpenInDiff }: Props) {
  const excerpt = evidenceExcerpt(files, evidence);
  const range =
    evidence.startLine === evidence.endLine ? `${evidence.startLine}` : `${evidence.startLine}-${evidence.endLine}`;
  const existing = draftsInRange(drafts, evidence);

  return (
    <figure className="overflow-hidden rounded-md border border-zinc-800 bg-zinc-950">
      <figcaption className="flex items-center gap-2 border-b border-zinc-800 bg-zinc-900/70 px-3 py-1.5 text-xs">
        <span className={`shrink-0 font-medium ${KIND_TONE[evidence.kind]}`}>{EVIDENCE_KIND[evidence.kind]}</span>
        <span className="min-w-0 truncate font-mono text-zinc-300" title={`${evidence.path}:${range}`}>
          {evidence.path}:{range}
        </span>
        {evidence.side === "LEFT" && <span className="shrink-0 text-zinc-500">(version anterior)</span>}
        {excerpt.inDiff && (
          <button
            type="button"
            onClick={() => onOpenInDiff(evidence)}
            className="ml-auto shrink-0 text-zinc-400 hover:text-sky-300"
          >
            Ver en el diff
          </button>
        )}
      </figcaption>
      {evidence.note && <p className="border-b border-zinc-900 px-3 py-1.5 text-xs text-zinc-300">{evidence.note}</p>}
      {excerpt.inDiff ? (
        <table className="w-full table-fixed border-collapse font-mono text-xs leading-5">
          <colgroup>
            <col className="w-10" />
            <col className="w-10" />
            <col />
          </colgroup>
          <tbody>
            {excerpt.lines.map(({ line, highlighted }) => (
              <tr
                key={line.id}
                className={highlighted ? "bg-amber-400/10 shadow-[inset_3px_0_0_0_rgb(251_191_36)]" : ROW_TONE[line.kind]}
              >
                <td className="select-none px-1.5 text-right align-top text-zinc-600">{line.oldLine ?? ""}</td>
                <td className="select-none px-1.5 text-right align-top text-zinc-600">{line.newLine ?? ""}</td>
                <td className={`whitespace-pre-wrap break-all px-2 ${highlighted ? "text-zinc-100" : "text-zinc-400"}`}>
                  <span
                    className={`select-none ${line.kind === "ADD" ? "text-emerald-400" : line.kind === "DELETE" ? "text-red-400" : "text-zinc-600"}`}
                  >
                    {PREFIX[line.kind]}
                  </span>
                  {line.content}
                </td>
              </tr>
            ))}
            {(excerpt.truncated || excerpt.partial) && (
              <tr>
                <td colSpan={3} className="px-3 py-1 text-[11px] text-zinc-500">
                  {excerpt.partial
                    ? "El rango sigue en otra parte del diff: usa Ver en el diff para el resto."
                    : "Recorte parcial: usa Ver en el diff para el resto."}
                </td>
              </tr>
            )}
          </tbody>
        </table>
      ) : (
        <OutsideDiff snapshotId={snapshotId} fileIndex={excerpt.fileIndex} evidence={evidence} />
      )}
      <Comments
        snapshotId={snapshotId}
        evidence={evidence}
        anchor={excerpt.anchor}
        existing={existing}
        suggestion={suggestion}
        onDraftsChanged={onDraftsChanged}
      />
    </figure>
  );
}

/** Lineas citadas que no cambian en el PR: se leen del commit para mostrarlas igual. */
function OutsideDiff({ snapshotId, fileIndex, evidence }: { snapshotId: string; fileIndex: number | null; evidence: Evidence }) {
  const [lines, setLines] = useState<ContextLine[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const start = Math.min(evidence.startLine, evidence.endLine);
  const end = Math.max(evidence.startLine, evidence.endLine);

  useEffect(() => {
    if (fileIndex === null) return;
    api
      .getCodeContext(snapshotId, fileIndex, evidence.side, Math.max(1, start - 2), Math.min(end, start + 39) + 2)
      .then((ctx) => setLines(ctx.lines))
      .catch((e) => setError(toAppError(e).message));
  }, [snapshotId, fileIndex, evidence.side, start, end]);

  if (fileIndex === null) {
    return <p className="px-3 py-2 text-xs text-zinc-500">Este archivo no forma parte del PR.</p>;
  }
  return (
    <div>
      <p className="px-3 pt-1.5 text-[11px] text-zinc-500">
        Estas lineas no cambian en el PR; se muestran desde el commit.
      </p>
      {error && <p className="px-3 py-1 text-xs text-red-400">{error}</p>}
      {lines && (
        <table className="w-full table-fixed border-collapse font-mono text-xs leading-5">
          <colgroup>
            <col className="w-10" />
            <col />
          </colgroup>
          <tbody>
            {lines.map((l) => {
              const hit = l.number >= start && l.number <= end;
              return (
                <tr key={l.number} className={hit ? "bg-amber-400/10 shadow-[inset_3px_0_0_0_rgb(251_191_36)]" : ""}>
                  <td className="select-none px-1.5 text-right align-top text-zinc-600">{l.number}</td>
                  <td className={`whitespace-pre-wrap break-all px-2 ${hit ? "text-zinc-100" : "text-zinc-400"}`}>
                    {l.content}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}

function Comments({
  snapshotId,
  evidence,
  anchor,
  existing,
  suggestion,
  onDraftsChanged,
}: {
  snapshotId: string;
  evidence: Evidence;
  anchor: Anchor | null;
  existing: Draft[];
  suggestion: string;
  onDraftsChanged: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [body, setBody] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const target = anchor
    ? `${anchor.startLine !== null ? `lineas ${anchor.startLine}-${anchor.line}` : `linea ${anchor.line}`} de ${anchor.path.split("/").pop()}`
    : "comentario general (estas lineas no estan en el diff)";

  const save = async () => {
    setSaving(true);
    setError(null);
    try {
      const input = anchor
        ? { path: anchor.path, side: anchor.side, line: anchor.line, startLine: anchor.startLine, body }
        : { path: null, side: "RIGHT" as const, line: null, startLine: null, body: generalBody(body, evidence) };
      await reviewApi.createDraft(snapshotId, input);
      setOpen(false);
      setBody("");
      onDraftsChanged();
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="border-t border-zinc-900 px-3 py-2 text-xs">
      {existing.map((d) => (
        <div key={d.id} className="mb-1.5 rounded border border-sky-900/60 bg-sky-950/30 px-2 py-1">
          <span className="text-sky-300">Tu borrador</span>
          <p className="whitespace-pre-wrap text-zinc-200">{d.body}</p>
        </div>
      ))}
      {open ? (
        <div className="space-y-1.5">
          <textarea
            aria-label="Comentario"
            autoFocus
            rows={3}
            value={body}
            onChange={(e) => setBody(e.target.value)}
            className="w-full rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-xs text-zinc-100"
          />
          <div className="flex items-center gap-2">
            <span className="min-w-0 truncate text-zinc-500" title={target}>
              En {target}
            </span>
            <button type="button" onClick={() => setOpen(false)} className="ml-auto shrink-0 text-zinc-400 hover:text-zinc-200">
              Cancelar
            </button>
            <button
              type="button"
              onClick={save}
              disabled={saving || !body.trim()}
              className="shrink-0 whitespace-nowrap rounded bg-sky-600 px-2 py-0.5 font-medium text-white hover:bg-sky-500 disabled:opacity-50"
            >
              {saving ? "Guardando..." : "Guardar borrador"}
            </button>
          </div>
          {error && (
            <p role="alert" className="text-red-400">
              {error}
            </p>
          )}
        </div>
      ) : (
        <button
          type="button"
          onClick={() => {
            setBody(suggestion);
            setOpen(true);
          }}
          className="text-sky-300 hover:text-sky-200"
        >
          {existing.length > 0 ? "Agregar otro comentario aqui" : "Comentar en estas lineas"}
        </button>
      )}
    </div>
  );
}
