/** Formato liviano de comentarios de GitHub: titulo en negrita, parrafos y secciones
 * `**Etiqueta:** texto` (el formato que generan los hallazgos). No interpreta HTML. */

export type ParsedComment = {
  title: string | null;
  body: string[];
  sections: { label: string; text: string }[];
};

export type InlinePart = { kind: "text" | "bold" | "code"; text: string };

const TITLE = /^\*\*([^*]+)\*\*$/;
const LABELED = /^\*\*([^*:]{1,40}):\*\*\s*([\s\S]*)$/;

export function parseComment(raw: string): ParsedComment {
  const paragraphs = raw
    .replace(/\r\n/g, "\n")
    .split(/\n\s*\n/)
    .map((p) => p.trim())
    .filter(Boolean);
  const out: ParsedComment = { title: null, body: [], sections: [] };
  paragraphs.forEach((p, i) => {
    const labeled = LABELED.exec(p);
    if (labeled) {
      out.sections.push({ label: labeled[1].trim(), text: labeled[2].trim() });
      return;
    }
    const title = TITLE.exec(p);
    if (i === 0 && title && paragraphs.length > 1) {
      out.title = title[1].trim();
      return;
    }
    out.body.push(p);
  });
  return out;
}

export function inlineParts(text: string): InlinePart[] {
  const parts: InlinePart[] = [];
  const re = /\*\*([^*\n]+)\*\*|`([^`\n]+)`/g;
  let last = 0;
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (m.index > last) parts.push({ kind: "text", text: text.slice(last, m.index) });
    parts.push(m[1] !== undefined ? { kind: "bold", text: m[1] } : { kind: "code", text: m[2] });
    last = m.index + m[0].length;
  }
  if (last < text.length) parts.push({ kind: "text", text: text.slice(last) });
  return parts;
}
