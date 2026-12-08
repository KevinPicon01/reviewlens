// Divide una respuesta del agente en texto y citas clicables (solo las validadas en Rust).
import type { Reference } from "../bindings/Reference";

export type Part = { text: string; reference?: Reference };

export function splitByReferences(content: string, references: Reference[]): Part[] {
  const valid = new Map(references.filter((r) => r.valid).map((r) => [r.raw, r]));
  const parts: Part[] = [];
  let buffer = "";
  let rest = content;
  while (rest.length > 0) {
    const start = rest.indexOf("[ref:");
    if (start < 0) break;
    const end = rest.indexOf("]", start);
    if (end < 0) break;
    const raw = rest.slice(start, end + 1);
    const reference = valid.get(raw);
    if (reference) {
      buffer += rest.slice(0, start);
      if (buffer) parts.push({ text: buffer });
      buffer = "";
      parts.push({ text: raw, reference });
    } else {
      buffer += rest.slice(0, end + 1);
    }
    rest = rest.slice(end + 1);
  }
  buffer += rest;
  if (buffer) parts.push({ text: buffer });
  return parts;
}
