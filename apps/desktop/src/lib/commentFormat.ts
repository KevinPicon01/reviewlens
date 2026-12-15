/** Formato liviano de comentarios de GitHub: titulo en negrita, parrafos y secciones
 * `**Etiqueta:** texto` (el formato que generan los hallazgos). No interpreta HTML. */

export type ParsedComment = {
  title: string | null;
  body: string[];
  sections: { label: string; text: string }[];
};

export type InlinePart =
  | { kind: "text" | "bold" | "code"; text: string }
  | { kind: "link"; text: string; href: string };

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
  const re = /\*\*([^*\n]+)\*\*|`([^`\n]+)`|\[([^\]\n]+)\]\(([^()\s]+(?:\([^)\s]*\))?[^()\s]*)\)/g;
  let last = 0;
  const push = (part: InlinePart) => {
    const prev = parts[parts.length - 1];
    if (part.kind === "text" && prev?.kind === "text") prev.text += part.text;
    else parts.push(part);
  };
  for (let m = re.exec(text); m; m = re.exec(text)) {
    if (m.index > last) push({ kind: "text", text: text.slice(last, m.index) });
    if (m[1] !== undefined) push({ kind: "bold", text: m[1] });
    else if (m[2] !== undefined) push({ kind: "code", text: m[2] });
    else if (/^https?:\/\//.test(m[4])) push({ kind: "link", text: m[3], href: m[4] });
    else push({ kind: "text", text: m[3] });
    last = m.index + m[0].length;
  }
  if (last < text.length) push({ kind: "text", text: text.slice(last) });
  return parts;
}
