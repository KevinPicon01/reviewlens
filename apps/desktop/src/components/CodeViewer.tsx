import { useEffect, useMemo, useRef, useState } from "react";
import type { CodeContext } from "../bindings/CodeContext";
import type { CodeSymbolKind } from "../bindings/CodeSymbolKind";
import type { Side } from "../bindings/Side";
import { api, toAppError } from "../lib/api";
import { highlightLines, languageFor } from "../lib/highlight";

const PAGE = 2000;

export type CodeTarget = {
  snapshotId: string;
  fileIndex: number;
  path: string;
  side: Side;
  line: number;
  /** null: archivo completo. */
  kind: CodeSymbolKind | null;
};

const KIND_LABEL: Record<CodeSymbolKind, string> = { method: "Metodo", class: "Clase", module: "Modulo" };

/** Codigo real leido por SHA: el metodo o clase que contiene la linea, o el archivo completo. */
export function CodeViewer({ target, onClose }: { target: CodeTarget; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [title, setTitle] = useState("");
  const [pages, setPages] = useState<CodeContext[]>([]);
  const [note, setNote] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  const loadFrom = async (start: number) => {
    setLoading(true);
    try {
      const page = await api.getCodeContext(target.snapshotId, target.fileIndex, target.side, start, start + PAGE - 1);
      setPages((p) => [...p, page]);
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    dialog.current?.showModal();
    setPages([]);
    setNote(null);
    setError(null);
    if (target.kind === null) {
      setTitle(`Archivo completo: ${target.path}`);
      loadFrom(1);
      return;
    }
    const kind = target.kind;
    api
      .getSymbolContext(target.snapshotId, target.fileIndex, target.side, target.line, kind)
      .then((found) => {
        if (found.symbol && found.context) {
          setTitle(`${KIND_LABEL[found.symbol.kind]} ${found.symbol.name} (${target.path}:${found.symbol.startLine}-${found.symbol.endLine})`);
          setPages([found.context]);
        } else {
          setTitle(`${target.path}:${target.line}`);
          setNote(
            `No se encontro un ${KIND_LABEL[kind].toLowerCase()} que contenga la linea ${target.line} (lenguaje sin soporte, error de sintaxis o linea fuera de uno). Usa la expansion por lineas del diff o el archivo completo.`,
          );
        }
      })
      .catch((e) => setError(toAppError(e).message))
      .finally(() => setLoading(false));
    // loadFrom solo depende de target, que es la unica dependencia real.
  }, [target]);

  const lines = pages.flatMap((p) => p.lines);
  const html = useMemo(
    () =>
      highlightLines(
        lines.map((l) => l.content),
        languageFor(target.path),
      ),
    [pages, target.path],
  );
  const last = pages[pages.length - 1];
  const more = target.kind === null && last && !last.binary && lines.length < last.totalLines;

  return (
    <dialog
      ref={dialog}
      onClose={onClose}
      aria-labelledby="code-title"
      className="m-auto flex max-h-[85vh] w-[900px] max-w-[95vw] flex-col rounded-lg border border-zinc-700 bg-zinc-950 p-0 text-zinc-100 backdrop:bg-black/60"
    >
      <header className="flex items-center gap-3 border-b border-zinc-800 px-4 py-2">
        <h2 id="code-title" className="min-w-0 flex-1 truncate font-mono text-sm">
          {title || "Cargando..."}
        </h2>
        <span className="shrink-0 text-xs text-zinc-500">
          {target.side === "LEFT" ? "Version anterior" : "Version nueva"}
          {last && ` en ${last.sha.slice(0, 7)}`}
        </span>
        <button type="button" onClick={() => dialog.current?.close()} className="text-sm text-zinc-400 hover:text-zinc-200">
          Cerrar
        </button>
      </header>
      <div className="min-h-0 flex-1 overflow-auto">
        {error && (
          <p role="alert" className="p-4 text-sm text-red-400">
            {error}
          </p>
        )}
        {note && <p className="p-4 text-sm text-amber-300">{note}</p>}
        {last?.binary && <p className="p-4 text-sm text-zinc-500">Archivo binario: no se muestra su contenido.</p>}
        <table className="code w-full border-collapse font-mono text-xs leading-5">
          <tbody>
            {lines.map((l, i) => (
              <tr key={l.number} className={l.number === target.line ? "bg-sky-950/60" : undefined}>
                <td className="w-12 select-none pr-3 text-right align-top text-zinc-600">{l.number}</td>
                <td className="whitespace-pre-wrap break-all pr-4" dangerouslySetInnerHTML={{ __html: html[i] }} />
              </tr>
            ))}
          </tbody>
        </table>
        {more && (
          <button
            type="button"
            disabled={loading}
            onClick={() => loadFrom(lines.length + 1)}
            className="m-3 rounded border border-zinc-700 px-3 py-1 text-xs hover:bg-zinc-800 disabled:opacity-50"
          >
            {loading ? "Cargando..." : `Cargar mas (${lines.length} de ${last.totalLines})`}
          </button>
        )}
      </div>
    </dialog>
  );
}
