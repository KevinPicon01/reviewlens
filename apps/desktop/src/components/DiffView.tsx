import { useState } from "react";
import type { AppError } from "../bindings/AppError";
import type { ContextLine } from "../bindings/ContextLine";
import type { DiffLine } from "../bindings/DiffLine";
import type { FileChange } from "../bindings/FileChange";
import { api, toAppError } from "../lib/api";
import { type Gap, gaps, oldLineFor, splitRows } from "../lib/diffLayout";

export type DiffMode = "unified" | "split";

type Props = {
  file: FileChange;
  fileIndex: number;
  snapshotId: string;
  statusLabel: string;
  mode: DiffMode;
  /** Hay repositorio vinculado con los commits del PR. */
  contextAvailable: boolean;
};

const ROW_TONE: Record<DiffLine["kind"], string> = {
  ADD: "bg-emerald-950/60",
  DELETE: "bg-red-950/60",
  CONTEXT: "",
};

const PREFIX: Record<DiffLine["kind"], string> = { ADD: "+", DELETE: "-", CONTEXT: " " };
const STEP = 20;

type Expansion = { lines: ContextLine[]; done: boolean };

/** Diff de un archivo, unificado o lado a lado, con contexto expandible entre hunks. */
export function DiffView({ file, fileIndex, snapshotId, statusLabel, mode, contextAvailable }: Props) {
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
    const lines = (state?.lines ?? []).map((ctx) => (
      <ContextRow
        key={`ctx-${gap.index}-${ctx.number}`}
        mode={mode}
        oldLine={oldLineFor(file.hunks, gap.index, ctx.number)}
        newLine={ctx.number}
        content={ctx.content}
      />
    ));
    return gap.anchor === "below" ? [button, ...lines] : [...lines, button];
  };

  const fileGaps = gaps(file.hunks);
  const gapAt = (index: number) => fileGaps.find((g) => g.index === index);

  return (
    <article aria-label={`Diff de ${file.newPath ?? file.oldPath}`}>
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
        <table className="w-full table-fixed border-collapse font-mono text-xs leading-5">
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
                    <tr key={`${row.left?.id ?? ""}|${row.right?.id ?? ""}`}>
                      <SideCells line={row.left} number={row.left?.oldLine ?? null} withId={row.left !== row.right} />
                      <SideCells line={row.right} number={row.right?.newLine ?? null} withId />
                    </tr>
                  ))
                : hunk.lines.map((line) => (
                    <tr key={line.id} id={line.id} className={ROW_TONE[line.kind]}>
                      <NumberCell value={line.oldLine} />
                      <NumberCell value={line.newLine} />
                      <td className="whitespace-pre-wrap break-all px-2">
                        <span className="select-none text-zinc-500">{PREFIX[line.kind]}</span>
                        <LineContent line={line} />
                      </td>
                    </tr>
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
  content,
}: {
  mode: DiffMode;
  oldLine: number;
  newLine: number;
  content: string;
}) {
  const cell = <td className="whitespace-pre-wrap break-all px-2 text-zinc-300"> {content}</td>;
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

function SideCells({ line, number, withId }: { line: DiffLine | null; number: number | null; withId: boolean }) {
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
      <NumberCell value={number} tone={ROW_TONE[line.kind]} />
      <td id={withId ? line.id : undefined} className={`whitespace-pre-wrap break-all px-2 ${ROW_TONE[line.kind]}`}>
        <span className="select-none text-zinc-500">{PREFIX[line.kind]}</span>
        <LineContent line={line} />
      </td>
    </>
  );
}

function LineContent({ line }: { line: DiffLine }) {
  return (
    <>
      {line.content}
      {line.noNewlineAtEof && (
        <span className="ml-2 select-none text-zinc-500" title="Sin salto de linea al final del archivo">
          (sin salto de linea final)
        </span>
      )}
    </>
  );
}

function NumberCell({ value, tone = "" }: { value: number | null; tone?: string }) {
  return <td className={`select-none px-2 text-right align-top text-zinc-500 ${tone}`}>{value ?? ""}</td>;
}

function Notice({ children }: { children: React.ReactNode }) {
  return <p className="p-6 text-sm text-zinc-400">{children}</p>;
}
