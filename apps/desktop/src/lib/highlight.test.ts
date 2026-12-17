import { describe, expect, it } from "vitest";
import type { DiffLine } from "../bindings/DiffLine";
import { evidenceLabel, highlightHunk, highlightLine, highlightLines, languageFor } from "./highlight";

describe("languageFor", () => {
  it.each([
    ["app/models/user.rb", "ruby"],
    ["src/lib.rs", "rust"],
    ["src/App.tsx", "typescript"],
    ["config/x.yml", "yaml"],
    ["README.md", "markdown"],
    ["Gemfile", "ruby"],
    ["data.bin", null],
  ])("%s -> %s", (path, lang) => {
    expect(languageFor(path)).toBe(lang);
  });
});

describe("highlightLine", () => {
  it("colorea palabras clave de ruby", () => {
    expect(highlightLine("def size_range", "ruby")).toContain('<span class="hljs-keyword">def</span>');
  });

  it("escapa HTML aunque no haya lenguaje", () => {
    expect(highlightLine("<script>alert(1)</script>", null)).toBe("&lt;script&gt;alert(1)&lt;/script&gt;");
  });

  it("escapa HTML dentro de un lenguaje conocido", () => {
    expect(highlightLine('x = "<b>"', "ruby")).not.toContain("<b>");
  });
});

const balanced = (html: string) => (html.match(/<span/g) ?? []).length === (html.match(/<\/span>/g) ?? []).length;

describe("highlightLines", () => {
  it("devuelve una linea de HTML por linea, con etiquetas balanceadas", () => {
    const out = highlightLines(["const a = 1;", "/* uno", "   dos */", "let b = `x", "y`;"], "typescript");
    expect(out).toHaveLength(5);
    for (const html of out) expect(balanced(html)).toBe(true);
  });

  it("mantiene el contexto entre lineas: un comentario de varias lineas sigue siendo comentario", () => {
    const out = highlightLines(["/* uno", "   dos */", "const x = 1;"], "typescript");
    expect(out[1]).toMatch(/^<span class="hljs-comment">\s+dos \*\/<\/span>$/);
    expect(out[2]).toContain('<span class="hljs-keyword">const</span>');
  });

  it("escapa HTML y conserva lineas vacias", () => {
    expect(highlightLines(["<b>", "", "x"], null)).toEqual(["&lt;b&gt;", "", "x"]);
    expect(highlightLines(['x = "<b>"', ""], "ruby").join("")).not.toContain("<b>");
  });
});

describe("highlightHunk", () => {
  const line = (id: string, kind: DiffLine["kind"], content: string): DiffLine =>
    ({ id, kind, content, oldLine: null, newLine: null, noNewlineAtEof: false }) as DiffLine;

  it("colorea cada lado con su propia secuencia de lineas", () => {
    const html = highlightHunk(
      [
        line("a", "CONTEXT", "/* inicio"),
        line("b", "DELETE", "   viejo */"),
        line("c", "ADD", "   nuevo */"),
        line("d", "ADD", "def x"),
      ],
      "typescript",
    );
    expect([...html.keys()]).toEqual(["a", "b", "c", "d"]);
    expect(html.get("b")).toContain("hljs-comment");
    expect(html.get("c")).toContain("hljs-comment");
  });
});

describe("evidenceLabel", () => {
  it("traduce el tipo de evidencia a algo entendible", () => {
    expect(evidenceLabel("observation")).toBeNull();
    expect(evidenceLabel("inference")).toBe("Deducido por el agente");
    expect(evidenceLabel("hypothesis")).toBe("Supuesto del agente, sin confirmar");
  });
});
