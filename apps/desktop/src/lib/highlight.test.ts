import { describe, expect, it } from "vitest";
import { evidenceLabel, highlightLine, languageFor } from "./highlight";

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

describe("evidenceLabel", () => {
  it("traduce el tipo de evidencia a algo entendible", () => {
    expect(evidenceLabel("observation")).toBeNull();
    expect(evidenceLabel("inference")).toBe("Deducido por el agente");
    expect(evidenceLabel("hypothesis")).toBe("Supuesto del agente, sin confirmar");
  });
});
