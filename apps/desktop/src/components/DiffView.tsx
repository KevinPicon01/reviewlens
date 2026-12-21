import { Fragment, memo, useMemo, useRef, useState } from "react";
import type { AppError } from "../bindings/AppError";
import type { ContextLine } from "../bindings/ContextLine";
import type { DiffLine } from "../bindings/DiffLine";
import type { FileChange } from "../bindings/FileChange";
import type { Selection } from "../bindings/Selection";
import type { Side } from "../bindings/Side";
import { api, toAppError } from "../lib/api";
import { type Gap, gaps, oldLineFor, splitRows } from "../lib/diffLayout";
import { highlightHunk, highlightLines, languageFor } from "../lib/highlight";
import type { CommentTarget } from "../lib/selectionAnchor";
import { LineCommentForm, SelectionButton } from "./SelectionComment";

export type DiffMode = "unified" | "split";

type Props = {
  file: FileChange;
  fileIndex: number;
  snapshotId: string;
  statusLabel: string;
  mode: DiffMode;
  /** Hay repositorio vinculado con los commits del PR. */
  contextAvailable: boolean;
  selection?: Selection | null;
  /** Clic en un numero de linea; `extend` con Shift. */
  onSelectLine?: (path: string, side: Side, line: number, extend: boolean) => void;
  /** Tras guardar un borrador desde el diff; sin el, el diff no se puede comentar. */
  onCommented?: () => void;
  /** Rangos citados por el analisis, que se resaltan. */
  marks?: { path: string; side: Side; startLine: number; endLine: number }[];
};

const MARK = "bg-amber-400/10 shadow-[inset_3px_0_0_0_rgb(251_191_36)]";

type LineHandler = (side: Side, line: number, extend: boolean) => void;

const ROW_TONE: Record<DiffLine["kind"], string> = {
  ADD: "bg-emerald-950/60",
  DELETE: "bg-red-950/60",
  CONTEXT: "",
};

const PREFIX: Record<DiffLine["kind"], string> = { ADD: "+", DELETE: "-", CONTEXT: " " };
const STEP = 20;

type Expansion = { lines: ContextLine[]; done: boolean };

/** Diff de un archivo, unificado o lado a lado, con contexto expandible entre hunks. */
export function DiffView({
  file,
  fileIndex,
  snapshotId,
  statusLabel,
  mode,
  contextAvailable,
  selection,
  onSelectLine,
  onCommented,
  marks = [],
}: Props) {
  const language = languageFor(file.newPath ?? file.oldPath ?? "");
  // HTML coloreado por id de linea; cada hunk se colorea como un texto continuo por lado.
  const lineHtml = useMemo(() => {
    const html = new Map<string, string>();
    for (const hunk of file.hunks) for (const [id, h] of highlightHunk(hunk.lines, language)) html.set(id, h);
    return html;
  }, [file, language]);
  const pathFor = (side: Side) => (side === "LEFT" ? file.oldPath : file.newPath);
  const onLine: LineHandler | undefined = onSelectLine
    ? (side, line, extend) => {
        const path = pathFor(side);
        if (path) onSelectLine(path, side, line, extend);
      }
    : undefined;
  const root = useRef<HTMLElement>(null);
  const [commenting, setCommenting] = useState<CommentTarget | null>(null);
  // Mientras se comenta, se marcan las lineas del comentario.
  const active: Selection | null | undefined = commenting
    ? {
        path: commenting.anchor.path,
        side: commenting.anchor.side,
        startLine: commenting.anchor.startLine ?? commenting.anchor.line,
        endLine: commenting.anchor.line,
      }
    : selection;
  const isSelected = (side: Side, line: number | null) =>
    line !== null &&
    !!active &&
    active.side === side &&
    active.path === pathFor(side) &&
    line >= active.startLine &&
    line <= active.endLine;
  const isMarked = (side: Side, line: number | null) =>
    line !== null &&
    marks.some(
      (m) =>
        m.side === side &&
        m.path === pathFor(side) &&
        line >= Math.min(m.startLine, m.endLine) &&
        line <= Math.max(m.startLine, m.endLine),
    );
  const renamed = file.oldPath && file.newPath && file.oldPath !== file.newPath;
  const [expanded, setExpanded] = useState<Record<number, Expansion>>({});
  const [loading, setLoading] = useState<number | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const canExpand = contextAvailable && file.status !== "deleted" && !file.binary;
  const cols = mode === "split" ? 4 : 3;

  const expand = async (gap: Gap) => {
    const current = expanded[gap.index] ?? { lines: [], done: false };
    let start: number;
    let end: number;
    if (gap.anchor === "below" && gap.end !== null) {
      end = gap.end - current.lines.length;
      start = Math.max(gap.start, end - STEP + 1);
    } else {
      start = gap.start + current.lines.length;
      end = start + STEP - 1;
    }
    setLoading(gap.index);
    setError(null);
    try {
      const ctx = await api.getCodeContext(snapshotId, fileIndex, "RIGHT", start, end);
      const lines =
        gap.anchor === "below" ? [...ctx.lines, ...current.lines] : [...current.lines, ...ctx.lines];
      const done =
        gap.anchor === "below" && gap.end !== null
          ? lines.length >= gap.end - gap.start + 1
          : ctx.lines.length < end - start + 1 || start + ctx.lines.length > ctx.totalLines;
      setExpanded((prev) => ({ ...prev, [gap.index]: { lines, done } }));
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setLoading(null);
    }
  };

  const gapRows = (gap: Gap | undefined) => {
    if (!gap) return null;
    const state = expanded[gap.index];
    const remaining =
      gap.end === null ? null : gap.end - gap.start + 1 - (state?.lines.length ?? 0);
    const button =
      canExpand && !state?.done && remaining !== 0 ? (
        <tr className="bg-zinc-900/60 text-zinc-400" key={`gap-${gap.index}`}>
          <td colSpan={cols} className="px-4 py-0.5">
            <button
              type="button"
              disabled={loading === gap.index}
              onClick={() => expand(gap)}
              className="text-xs hover:text-sky-300 disabled:opacity-50"
            >
              {loading === gap.index
                ? "Cargando..."
                : remaining !== null
                  ? `Mostrar ${Math.min(STEP, remaining)} de ${remaining} lineas ocultas`
                  : `Mostrar ${STEP} lineas mas`}
            </button>
          </td>
        </tr>
      ) : null;
    const ctxLines = state?.lines ?? [];
    const ctxHtml = highlightLines(
      ctxLines.map((c) => c.content),
      language,
    );
    const lines = ctxLines.map((ctx, i) => (
      <ContextRow
        key={`ctx-${gap.index}-${ctx.number}`}
        mode={mode}
        oldLine={oldLineFor(file.hunks, gap.index, ctx.number)}
        newLine={ctx.number}
        html={ctxHtml[i]}
      />
    ));
    return gap.anchor === "below" ? [button, ...lines] : [...lines, button];
  };

  const fileGaps = gaps(file.hunks);
  const gapAt = (index: number) => fileGaps.find((g) => g.index === index);

  const formAfter = (...ids: (string | undefined)[]) =>
    commenting &&
    ids.includes(commenting.lastId) && (
      <tr>
        <td colSpan={cols} className="p-0">
          <LineCommentForm
            snapshotId={snapshotId}
            anchor={commenting.anchor}
            onClose={() => setCommenting(null)}
            onSaved={() => onCommented?.()}
          />
        </td>
      </tr>
    );

  return (
    <article ref={root} className="relative" aria-label={`Diff de ${file.newPath ?? file.oldPath}`}>
      {onCommented && !commenting && <SelectionButton root={root} file={file} onComment={setCommenting} />}
      <header className="sticky top-0 z-10 border-b border-zinc-800 bg-zinc-950/95 px-4 py-2 text-xs">
        <div className="font-mono text-sm">
          {renamed ? (
            <>
              {file.oldPath} &rarr; {file.newPath}
            </>
          ) : (
            (file.newPath ?? file.oldPath)
          )}
        </div>
        <div className="mt-0.5 text-zinc-400">
          {statusLabel}
          {file.modeChange && ` · modo ${file.modeChange}`}
          {file.binary && " · binario"}
        </div>
        {error && (
          <p role="alert" className="mt-1 text-red-400">
            {error.message}
          </p>
        )}
      </header>

      {file.binary ? (
        <Notice>Archivo binario: su contenido no se puede inspeccionar en el diff.</Notice>
      ) : file.hunks.length === 0 ? (
        <Notice>Sin cambios de contenido (renombre, cambio de modo o archivo vacio).</Notice>
      ) : (
        <table className="code w-full table-fixed border-collapse font-mono text-xs leading-5">
          {mode === "split" ? (
            <colgroup>
              <col className="w-12" />
              <col />
              <col className="w-12" />
              <col />
            </colgroup>
          ) : (
            <colgroup>
              <col className="w-12" />
              <col className="w-12" />
              <col />
            </colgroup>
          )}
          {file.hunks.map((hunk, hi) => (
            <tbody key={hi}>
              {gapRows(gapAt(hi))}
              <tr className="bg-sky-950/40 text-sky-300">
                <td colSpan={cols} className="truncate px-4 py-1">
                  @@ -{hunk.oldStart},{hunk.oldLines} +{hunk.newStart},{hunk.newLines} @@ {hunk.section}
                </td>
              </tr>
              {mode === "split"
                ? splitRows(hunk.lines).map((row) => (
                    <Fragment key={`${row.left?.id ?? ""}|${row.right?.id ?? ""}`}>
                    <tr>
                      <SideCells
                        html={row.left ? lineHtml.get(row.left.id) : undefined}
                        line={row.left}
                        number={row.left?.oldLine ?? null}
                        withId={row.left !== row.right}
                        side="LEFT"
                        onLine={onLine}
                        selected={isSelected("LEFT", row.left?.oldLine ?? null)}
                        marked={isMarked("LEFT", row.left?.oldLine ?? null)}
                      />
                      <SideCells
                        html={row.right ? lineHtml.get(row.right.id) : undefined}
                        line={row.right}
                        number={row.right?.newLine ?? null}
                        withId
                        side="RIGHT"
                        onLine={onLine}
                        selected={isSelected("RIGHT", row.right?.newLine ?? null)}
                        marked={isMarked("RIGHT", row.right?.newLine ?? null)}
                      />
                    </tr>
                    {formAfter(row.left?.id, row.right?.id)}
                    </Fragment>
                  ))
                : hunk.lines.map((line) => (
                    <Fragment key={line.id}>
                    <tr
                      id={line.id}
                      className={`${
                        isMarked("LEFT", line.oldLine) || isMarked("RIGHT", line.newLine) ? MARK : ROW_TONE[line.kind]
                      } ${
                        isSelected("LEFT", line.oldLine) || isSelected("RIGHT", line.newLine) ? "ring-1 ring-inset ring-sky-500" : ""
                      }`}
                    >
                      <NumberCell value={line.oldLine} side="LEFT" onLine={onLine} />
                      <NumberCell value={line.newLine} side="RIGHT" onLine={onLine} />
                      <td data-line={line.id} className="whitespace-pre-wrap break-all px-2">
                        <span className="select-none text-zinc-500">{PREFIX[line.kind]}</span>
                        <LineContent line={line} html={lineHtml.get(line.id)} />
                      </td>
                    </tr>
                    {formAfter(line.id)}
                    </Fragment>
                  ))}
            </tbody>
          ))}
          <tbody>{gapRows(gapAt(file.hunks.length))}</tbody>
        </table>
      )}
    </article>
  );
}

function ContextRow({
  mode,
  oldLine,
  newLine,
  html,
}: {
  mode: DiffMode;
  oldLine: number;
  newLine: number;
  html: string;
}) {
  const cell = (
    <td className="whitespace-pre-wrap break-all px-2">
      {" "}
      <span dangerouslySetInnerHTML={{ __html: html }} />
    </td>
  );
  return mode === "split" ? (
    <tr>
      <NumberCell value={oldLine} />
      {cell}
      <NumberCell value={newLine} />
      {cell}
    </tr>
  ) : (
    <tr>
      <NumberCell value={oldLine} />
      <NumberCell value={newLine} />
      {cell}
    </tr>
  );
}

function SideCells({
  html,
  line,
  number,
  withId,
  side,
  onLine,
  selected,
  marked,
}: {
  html?: string;
  line: DiffLine | null;
  number: number | null;
  withId: boolean;
  side: Side;
  onLine?: LineHandler;
  selected: boolean;
  marked: boolean;
}) {
  if (!line) {
    return (
      <>
        <td className="bg-zinc-900/40" />
        <td className="bg-zinc-900/40" />
      </>
    );
  }
  return (
    <>
      <NumberCell value={number} tone={ROW_TONE[line.kind]} side={side} onLine={onLine} />
      <td
        id={withId ? line.id : undefined}
        data-line={line.id}
        data-side={side}
        className={`whitespace-pre-wrap break-all px-2 ${marked ? MARK : ROW_TONE[line.kind]} ${selected ? "ring-1 ring-inset ring-sky-500" : ""}`}
      >
        <span className="select-none text-zinc-500">{PREFIX[line.kind]}</span>
        <LineContent line={line} html={html} />
      </td>
    </>
  );
}

/**
 * `html` sale de highlight.js, que escapa el contenido; sin el, se muestra el texto plano.
 * Con `memo` porque React reescribe el HTML en cada render, y eso borra el texto seleccionado.
 */
const LineContent = memo(function LineContent({ line, html }: { line: DiffLine; html?: string }) {
  return (
    <>
      {html === undefined ? line.content : <span dangerouslySetInnerHTML={{ __html: html }} />}
      {line.noNewlineAtEof && (
        <span className="ml-2 select-none text-zinc-500" title="Sin salto de linea al final del archivo">
          (sin salto de linea final)
        </span>
      )}
    </>
  );
});

function NumberCell({
  value,
  tone = "",
  side,
  onLine,
}: {
  value: number | null;
  tone?: string;
  side?: Side;
  onLine?: LineHandler;
}) {
  if (value === null || !side || !onLine) {
    return <td className={`select-none px-2 text-right align-top text-zinc-500 ${tone}`}>{value ?? ""}</td>;
  }
  return (
    <td className={`select-none p-0 text-right align-top ${tone}`}>
      <button
        type="button"
        onClick={(e) => onLine(side, value, e.shiftKey)}
        title="Seleccionar linea (Shift para extender)"
        className="w-full px-2 text-right text-zinc-500 hover:text-sky-300"
      >
        {value}
      </button>
    </td>
  );
}

function Notice({ children }: { children: React.ReactNode }) {
  return <p className="p-6 text-sm text-zinc-400">{children}</p>;
}
