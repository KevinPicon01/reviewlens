import { describe, expect, it } from "vitest";
import { inlineParts, parseComment } from "./commentFormat";

const emil = `**Validación de PDF es solo heurística**

Un archivo que empiece con %PDF- pasa \`pdf?\`.

**Impacto:** Podría aceptarse un archivo corrupto.

**Sugerencia:** Agregar una verificación mínima.`;

describe("parseComment", () => {
  it("separa titulo, cuerpo y secciones con etiqueta", () => {
    expect(parseComment(emil)).toEqual({
      title: "Validación de PDF es solo heurística",
      body: ["Un archivo que empiece con %PDF- pasa `pdf?`."],
      sections: [
        { label: "Impacto", text: "Podría aceptarse un archivo corrupto." },
        { label: "Sugerencia", text: "Agregar una verificación mínima." },
      ],
    });
  });

  it("un comentario simple queda como cuerpo sin titulo", () => {
    expect(parseComment("Se ve bien, gracias")).toEqual({ title: null, body: ["Se ve bien, gracias"], sections: [] });
  });

  it("acepta CRLF y una etiqueta con texto en la linea siguiente", () => {
    const c = parseComment("**Titulo**\r\n\r\n**Impacto:**\r\nAlgo grave");
    expect(c.title).toBe("Titulo");
    expect(c.sections).toEqual([{ label: "Impacto", text: "Algo grave" }]);
  });
});

describe("inlineParts", () => {
  it("reconoce negrita y codigo", () => {
    expect(inlineParts("usa **siempre** `foo()` aqui")).toEqual([
      { kind: "text", text: "usa " },
      { kind: "bold", text: "siempre" },
      { kind: "text", text: " " },
      { kind: "code", text: "foo()" },
      { kind: "text", text: " aqui" },
    ]);
  });

  it("reconoce enlaces y solo acepta http(s)", () => {
    expect(inlineParts("ver [BENEFSEG-695](https://buk.atlassian.net/browse/BENEFSEG-695) ya")).toEqual([
      { kind: "text", text: "ver " },
      { kind: "link", text: "BENEFSEG-695", href: "https://buk.atlassian.net/browse/BENEFSEG-695" },
      { kind: "text", text: " ya" },
    ]);
    expect(inlineParts("[x](javascript:alert(1))")).toEqual([{ kind: "text", text: "x" }]);
  });

  it("deja asteriscos sueltos como texto", () => {
    expect(inlineParts("a * b")).toEqual([{ kind: "text", text: "a * b" }]);
  });
});
