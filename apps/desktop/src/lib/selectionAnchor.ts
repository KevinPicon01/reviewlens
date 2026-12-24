// Del texto seleccionado en el diff a las lineas donde se ancla el comentario.
import type { DiffLine } from "../bindings/DiffLine";
import type { FileChange } from "../bindings/FileChange";
import type { Side } from "../bindings/Side";
import { type Anchor, numberOn, pathOn } from "./excerpt";

/** `lastId`: ultima linea del rango; el formulario se abre debajo de ella. */
export type CommentTarget = { anchor: Anchor; lastId: string };

/**
 * Ancla para las lineas `ids`. En la vista unificada `side` es null: se comenta la version
 * anterior solo si todo lo seleccionado son borrados. GitHub no acepta rangos entre hunks, asi que
 * una seleccion que cruza varios se recorta al primero.
 */
export function commentTarget(file: FileChange, ids: ReadonlySet<string>, side: Side | null): CommentTarget | null {
  const hunk = file.hunks.find((h) => h.lines.some((l) => ids.has(l.id)));
  if (!hunk) return null;
  const touched = hunk.lines.filter((l) => ids.has(l.id));
  const on: Side = side ?? (touched.every((l) => l.kind === "DELETE") ? "LEFT" : "RIGHT");
  const path = pathOn(file, on);
  const lines = touched.filter((l) => numberOn(l, on) !== null);
  if (!path || lines.length === 0) return null;
  const number = (l: DiffLine) => numberOn(l, on) as number;
  const last = lines[lines.length - 1];
  const start = number(lines[0]);
  const line = number(last);
  return { anchor: { path, side: on, line, startLine: start < line ? start : null }, lastId: last.id };
}
