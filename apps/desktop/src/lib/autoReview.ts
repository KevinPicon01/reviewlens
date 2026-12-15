/** Comentar un bloque cuenta como haberlo inspeccionado: se marca revisado, nunca se desmarca. */
export function blockToMarkAfterComment(openBlockId: string | null, reviewed: Set<string>): string | null {
  if (!openBlockId || reviewed.has(openBlockId)) return null;
  return openBlockId;
}
