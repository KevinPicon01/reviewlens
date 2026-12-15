import { describe, expect, it } from "vitest";
import type { Evidence } from "../bindings/Evidence";
import type { Finding } from "../bindings/Finding";
import { agentPrompt, findingComment, findingTitle } from "./findingText";

const finding = (over: Partial<Finding> = {}): Finding => ({
  id: "f1",
  severity: "major",
  title: "Un nombre con NUL hace fallar la validacion",
  hypothesis: "`file_name` llega sin validar a `File.extname`, que lanza ArgumentError con un byte NUL.",
  impact: "El caller recibe una excepcion en vez del rechazo.",
  suggestion: "Rechaza nombres con NUL antes de `File.extname` y agrega un test.",
  evidence: [],
  confidence: "high",
  verification: "unverified",
  ...over,
});

const ev: Evidence = {
  path: "app/forms/policy_form.rb",
  side: "RIGHT",
  startLine: 88,
  endLine: 90,
  kind: "observation",
  note: "",
};

describe("findingTitle", () => {
  it("usa el titulo o, en analisis antiguos, la explicacion", () => {
    expect(findingTitle(finding())).toBe("Un nombre con NUL hace fallar la validacion");
    expect(findingTitle(finding({ title: "  " }))).toBe(finding().hypothesis);
  });
});

describe("findingComment", () => {
  it("arma problema, impacto y sugerencia", () => {
    expect(findingComment(finding())).toBe(
      [
        "**Un nombre con NUL hace fallar la validacion**",
        "",
        "`file_name` llega sin validar a `File.extname`, que lanza ArgumentError con un byte NUL.",
        "",
        "**Impacto:** El caller recibe una excepcion en vez del rechazo.",
        "",
        "**Sugerencia:** Rechaza nombres con NUL antes de `File.extname` y agrega un test.",
      ].join("\n"),
    );
  });

  it("sin titulo ni sugerencia no repite ni deja secciones vacias", () => {
    const text = findingComment(finding({ title: "", suggestion: "" }));
    expect(text).toBe(
      `**${finding().hypothesis}**\n\n**Impacto:** El caller recibe una excepcion en vez del rechazo.`,
    );
  });
});

describe("agentPrompt", () => {
  it("incluye ubicacion, codigo, problema y solucion", () => {
    const text = agentPrompt(finding(), ev, ["def pdf?(content)", "  File.extname(file_name)", "end"]);
    expect(text).toContain("**Ubicacion:** `app/forms/policy_form.rb`, lineas 88-90 (version nueva).");
    expect(text).toContain("```ruby\ndef pdf?(content)\n  File.extname(file_name)\nend\n```");
    expect(text).toContain("**Problema:** Un nombre con NUL hace fallar la validacion.");
    expect(text).toContain("**Solucion sugerida:** Rechaza nombres");
    expect(text).toMatch(/^Revisa el codigo/);
  });

  it("usa una cerca mas larga si el codigo trae triple acento grave", () => {
    const text = agentPrompt(finding(), { ...ev, path: "README.md", startLine: 3, endLine: 3 }, ["```bash", "ls", "```"]);
    expect(text).toContain("````markdown\n```bash\nls\n```\n````");
    expect(text).toContain("linea 3 (version nueva)");
  });

  it("sin evidencia omite ubicacion y codigo", () => {
    const text = agentPrompt(finding({ suggestion: "" }), null, []);
    expect(text).not.toContain("Ubicacion");
    expect(text).not.toContain("```");
    expect(text).not.toContain("Solucion sugerida");
  });
});
