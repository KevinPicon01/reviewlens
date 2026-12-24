import { type RefObject, useEffect, useState } from "react";
import type { FileChange } from "../bindings/FileChange";
import type { Side } from "../bindings/Side";
import { reviewApi, toAppError } from "../lib/api";
import type { Anchor } from "../lib/excerpt";
import { type CommentTarget, commentTarget } from "../lib/selectionAnchor";

const BUTTON_WIDTH = 100;

/** Lineas del diff con texto seleccionado; las que la seleccion solo toca en el borde no cuentan. */
function selectedLines(root: HTMLElement, selection: Selection): { ids: Set<string>; side: Side | null } {
  const range = selection.getRangeAt(0);
  const cells = [...root.querySelectorAll<HTMLElement>("[data-line]")].filter((cell) => {
    if (!range.intersectsNode(cell)) return false;
    const part = document.createRange();
    part.selectNodeContents(cell);
    // El primer hijo es el prefijo +/-: WebKit termina ahi la seleccion de un triple clic.
    if (cell.firstElementChild) part.setStartAfter(cell.firstElementChild);
    if (range.comparePoint(part.startContainer, part.startOffset) > 0) return false;
    if (range.compareBoundaryPoints(Range.START_TO_START, part) > 0) part.setStart(range.startContainer, range.startOffset);
    if (range.compareBoundaryPoints(Range.END_TO_END, part) < 0) part.setEnd(range.endContainer, range.endOffset);
    return part.toString() !== "";
  });
  const anchorNode = selection.anchorNode;
  const origin = cells.find((cell) => cell.contains(anchorNode)) ?? cells[0];
  const side = (origin?.dataset.side as Side | undefined) ?? null;
  const same = cells.filter((cell) => (cell.dataset.side ?? null) === side);
  return { ids: new Set(same.map((cell) => cell.dataset.line as string)), side };
}

/**
 * Boton flotante junto al texto seleccionado en `root`. Guarda su propio estado para no volver a
 * renderizar el diff mientras se selecciona.
 */
export function SelectionButton({
  root,
  file,
  onComment,
}: {
  root: RefObject<HTMLElement | null>;
  file: FileChange;
  onComment: (target: CommentTarget) => void;
}) {
  const [found, setFound] = useState<{ target: CommentTarget; top: number; left: number } | null>(null);

  useEffect(() => {
    let timer = 0;
    const onMouseUp = (event: MouseEvent) => {
      // La seleccion se actualiza despues de este evento.
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        const element = root.current;
        const selection = window.getSelection();
        if (!element || !selection || selection.isCollapsed || !element.contains(selection.anchorNode)) {
          setFound(null);
          return;
        }
        const { ids, side } = selectedLines(element, selection);
        const target = commentTarget(file, ids, side);
        const box = element.getBoundingClientRect();
        setFound(
          target && {
            target,
            top: Math.min(Math.max(event.clientY - box.top - 36, 0), box.height - 28),
            left: Math.min(Math.max(event.clientX - box.left, 8), box.width - BUTTON_WIDTH),
          },
        );
      }, 0);
    };
    const onChange = () => {
      if (window.getSelection()?.isCollapsed ?? true) setFound(null);
    };
    document.addEventListener("mouseup", onMouseUp);
    document.addEventListener("selectionchange", onChange);
    return () => {
      window.clearTimeout(timer);
      document.removeEventListener("mouseup", onMouseUp);
      document.removeEventListener("selectionchange", onChange);
    };
  }, [root, file]);

  if (!found) return null;
  return (
    <button
      type="button"
      // Sin esto el clic borra la seleccion y el boton desaparece antes de recibirlo.
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => {
        window.getSelection()?.removeAllRanges();
        onComment(found.target);
      }}
      style={{ top: found.top, left: found.left }}
      className="absolute z-20 select-none rounded-md border border-sky-500 bg-sky-600 px-2.5 py-1 text-xs font-medium text-white shadow-lg hover:bg-sky-500"
    >
      Comentar
    </button>
  );
}

/** Formulario bajo las lineas elegidas; guarda un borrador anclado, no publica. */
export function LineCommentForm({
  snapshotId,
  anchor,
  onClose,
  onSaved,
}: {
  snapshotId: string;
  anchor: Anchor;
  onClose: () => void;
  onSaved: () => void;
}) {
  const [body, setBody] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const save = async () => {
    if (saving || !body.trim()) return;
    setSaving(true);
    setError(null);
    try {
      await reviewApi.createDraft(snapshotId, { ...anchor, body });
      onClose();
      onSaved();
    } catch (e) {
      setError(toAppError(e).message);
      setSaving(false);
    }
  };

  return (
    <div className="space-y-2 border-y border-sky-900 bg-zinc-900 p-3 font-sans text-xs">
      <p className="text-zinc-400">
        {anchor.startLine !== null ? `Lineas ${anchor.startLine}-${anchor.line}` : `Linea ${anchor.line}`}
        {anchor.side === "LEFT" && " (version anterior)"}
      </p>
      <textarea
        aria-label="Comentario"
        autoFocus
        rows={3}
        value={body}
        onChange={(e) => setBody(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) void save();
          if (e.key === "Escape" && !body.trim()) onClose();
        }}
        placeholder="Escribe un comentario..."
        className="w-full rounded border border-zinc-700 bg-zinc-950 px-2 py-1.5 text-sm text-zinc-100 placeholder:text-zinc-600"
      />
      {error && (
        <p role="alert" className="text-red-400">
          {error}
        </p>
      )}
      <div className="flex justify-end gap-3">
        <button type="button" onClick={onClose} className="text-zinc-400 hover:text-zinc-200">
          Cancelar
        </button>
        <button
          type="button"
          onClick={() => void save()}
          disabled={saving || !body.trim()}
          className="rounded bg-sky-600 px-2.5 py-1 font-medium text-white hover:bg-sky-500 disabled:opacity-50"
        >
          {saving ? "Guardando..." : "Guardar borrador"}
        </button>
      </div>
    </div>
  );
}
