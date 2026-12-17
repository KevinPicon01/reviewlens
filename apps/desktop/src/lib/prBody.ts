// Interprete liviano de la descripcion de un PR (markdown de GitHub): secciones por titulo,
// parrafos, listas anidadas con casillas y bloques de codigo. No interpreta HTML.

export type ListItem = { text: string; checked: boolean | null; children: ListItem[] };
export type MdBlock =
  | { kind: "paragraph"; text: string }
  | { kind: "list"; ordered: boolean; items: ListItem[] }
  | { kind: "code"; text: string }
  | { kind: "image"; src: string; alt: string };
export type SectionKind = "problem" | "what" | "test" | "risk" | "links" | "visual" | "other";
export type Section = { title: string | null; kind: SectionKind; blocks: MdBlock[] };

const HEADING = /^#{1,6}\s+(.+?)\s*#*\s*$/;
const LIST = /^(\s*)([-*+]|\d+[.)])\s+(.*)$/;
const CHECK = /^\[([ xX])\]\s+(.*)$/;
const LINK_DEF = /^\s*\[[^\]]+\]:\s+\S+/;
const IMAGE = /<img\b[^>]*>|!\[([^\]]*)\]\(([^)\s]+)\)/gi;

type Piece = { text: string } | { image: { src: string; alt: string } };

/** Separa una linea en texto e imagenes (`<img>` de GitHub o `![alt](url)`); solo acepta http(s). */
function splitImages(line: string): Piece[] {
  const pieces: Piece[] = [];
  let last = 0;
  for (const m of line.matchAll(IMAGE)) {
    const tag = m[0];
    const src = m[2] ?? /\bsrc\s*=\s*"([^"]*)"|\bsrc\s*=\s*'([^']*)'/i.exec(tag)?.slice(1).find(Boolean);
    const alt = m[1] ?? /\balt\s*=\s*"([^"]*)"/i.exec(tag)?.[1] ?? "";
    if (!src || !/^https?:\/\//i.test(src)) continue;
    if (m.index! > last) pieces.push({ text: line.slice(last, m.index) });
    pieces.push({ image: { src, alt } });
    last = m.index! + tag.length;
  }
  if (last < line.length) pieces.push({ text: line.slice(last) });
  return pieces;
}

const norm = (s: string) =>
  s
    .toLowerCase()
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "");

export function sectionKind(title: string): SectionKind {
  const t = norm(title);
  const has = (...words: string[]) => words.some((w) => t.includes(w));
  if (has("probar", "prueba", "test", "qa", "verific", "validar")) return "test";
  if (has("problema", "problem", "contexto", "context", "motivacion", "why", "por que")) return "problem";
  if (has("riesgo", "risk", "impacto")) return "risk";
  if (has("issue", "ticket", "jira", "relacionad", "related", "link")) return "links";
  if (has("screenshot", "captura", "imagen", "video", "demo", "visual")) return "visual";
  if (has("entrega", "cambio", "change", "summary", "resumen", "que hace", "descripcion", "description", "solucion"))
    return "what";
  return "other";
}

/** Seccion de plantilla sin contenido real: "No aplica", "N/A", "-". */
export function isPlaceholder(section: Section): boolean {
  if (section.blocks.length !== 1 || section.blocks[0].kind !== "paragraph") return section.blocks.length === 0;
  const text = norm(section.blocks[0].text).trim();
  return /^(no aplica|n\/a|na|ninguno|ninguna|none|-|no)\b/.test(text) && text.length < 80;
}

export function parseBody(markdown: string): Section[] {
  const lines = markdown
    .replace(/\r\n/g, "\n")
    .replace(/<!--[\s\S]*?-->/g, "")
    .split("\n");
  const sections: Section[] = [];
  let current: Section = { title: null, kind: "other", blocks: [] };
  let paragraph: string[] = [];
  let list: { ordered: boolean; items: ListItem[]; stack: { indent: number; item: ListItem }[] } | null = null;
  let code: string[] | null = null;

  const flushParagraph = () => {
    if (paragraph.length) current.blocks.push({ kind: "paragraph", text: paragraph.join(" ") });
    paragraph = [];
  };
  const flushList = () => {
    if (list) current.blocks.push({ kind: "list", ordered: list.ordered, items: list.items });
    list = null;
  };
  const flushSection = () => {
    flushParagraph();
    flushList();
    if (current.title !== null || current.blocks.length) sections.push(current);
  };

  for (const raw of lines) {
    if (code) {
      if (raw.trim().startsWith("```")) {
        current.blocks.push({ kind: "code", text: code.join("\n") });
        code = null;
      } else code.push(raw);
      continue;
    }
    if (raw.trim().startsWith("```")) {
      flushParagraph();
      flushList();
      code = [];
      continue;
    }
    if (LINK_DEF.test(raw)) continue;
    const heading = HEADING.exec(raw);
    if (heading) {
      flushSection();
      current = { title: heading[1], kind: sectionKind(heading[1]), blocks: [] };
      continue;
    }
    const item = LIST.exec(raw);
    if (item) {
      flushParagraph();
      const indent = item[1].replace(/\t/g, "  ").length;
      const ordered = /\d/.test(item[2]);
      const check = CHECK.exec(item[3]);
      const node: ListItem = {
        text: (check ? check[2] : item[3]).trim(),
        checked: check ? check[1].toLowerCase() === "x" : null,
        children: [],
      };
      if (!list) list = { ordered, items: [], stack: [] };
      while (list.stack.length && list.stack[list.stack.length - 1].indent >= indent) list.stack.pop();
      const parent = list.stack[list.stack.length - 1];
      (parent ? parent.item.children : list.items).push(node);
      list.stack.push({ indent, item: node });
      continue;
    }
    if (!raw.trim()) {
      flushParagraph();
      continue;
    }
    // Linea de continuacion de un item de lista.
    if (list && /^\s+\S/.test(raw) && paragraph.length === 0) {
      const last = list.stack[list.stack.length - 1];
      if (last) {
        last.item.text = `${last.item.text} ${raw.trim()}`;
        continue;
      }
    }
    flushList();
    const pieces = splitImages(raw);
    if (pieces.some((p) => "image" in p)) {
      for (const piece of pieces) {
        if ("image" in piece) {
          flushParagraph();
          current.blocks.push({ kind: "image", ...piece.image });
        } else if (piece.text.trim()) paragraph.push(piece.text.trim());
      }
      continue;
    }
    paragraph.push(raw.trim());
  }
  if (code) current.blocks.push({ kind: "code", text: (code as string[]).join("\n") });
  flushSection();
  return sections.filter((s) => s.title !== null || s.blocks.length > 0);
}
