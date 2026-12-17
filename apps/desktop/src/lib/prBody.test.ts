import { describe, expect, it } from "vitest";
import { isPlaceholder, parseBody, sectionKind } from "./prBody";

const body = `<!-- plantilla: no borrar -->
## Issues relacionados

[BENEFSEG-695](https://buk.atlassian.net/browse/BENEFSEG-695)

## Descripción del problema

Hawaii va a publicar el PDF.
Hoy el endpoint no valida.

## Qué entrega este PR

- Se crea el form.
- Distingue dos motivos:
  - \`missing_params\`: falta algo.
  - \`invalid_file\`: no es PDF.

## Screenshots

No aplica: no hay cambios visuales.

## Cómo probar

* Correr \`bin/rails test x_test.rb\`.
- [x] Probado en consola
- [ ] Probado en staging

\`\`\`ruby
form.valid?
\`\`\`

[BENEFSEG-695]: https://buk.atlassian.net/browse/BENEFSEG-695?atlOrigin=x
`;

describe("parseBody", () => {
  const sections = parseBody(body);

  it("separa por titulos y clasifica cada seccion", () => {
    expect(sections.map((s) => [s.title, s.kind])).toEqual([
      ["Issues relacionados", "links"],
      ["Descripción del problema", "problem"],
      ["Qué entrega este PR", "what"],
      ["Screenshots", "visual"],
      ["Cómo probar", "test"],
    ]);
  });

  it("une lineas de un mismo parrafo y quita comentarios y definiciones de enlaces", () => {
    expect(sections[1].blocks).toEqual([{ kind: "paragraph", text: "Hawaii va a publicar el PDF. Hoy el endpoint no valida." }]);
    expect(JSON.stringify(sections)).not.toContain("plantilla");
    expect(JSON.stringify(sections)).not.toContain("atlOrigin");
  });

  it("arma listas anidadas", () => {
    expect(sections[2].blocks).toEqual([
      {
        kind: "list",
        ordered: false,
        items: [
          { text: "Se crea el form.", checked: null, children: [] },
          {
            text: "Distingue dos motivos:",
            checked: null,
            children: [
              { text: "`missing_params`: falta algo.", checked: null, children: [] },
              { text: "`invalid_file`: no es PDF.", checked: null, children: [] },
            ],
          },
        ],
      },
    ]);
  });

  it("reconoce casillas y bloques de codigo", () => {
    const test = sections[4].blocks;
    expect(test[0]).toEqual({
      kind: "list",
      ordered: false,
      items: [
        { text: "Correr `bin/rails test x_test.rb`.", checked: null, children: [] },
        { text: "Probado en consola", checked: true, children: [] },
        { text: "Probado en staging", checked: false, children: [] },
      ],
    });
    expect(test[1]).toEqual({ kind: "code", text: "form.valid?" });
  });

  it("texto sin titulos queda en una seccion sin titulo", () => {
    expect(parseBody("Arregla el bug.\n\n1. paso uno\n2. paso dos")).toEqual([
      {
        title: null,
        kind: "other",
        blocks: [
          { kind: "paragraph", text: "Arregla el bug." },
          {
            kind: "list",
            ordered: true,
            items: [
              { text: "paso uno", checked: null, children: [] },
              { text: "paso dos", checked: null, children: [] },
            ],
          },
        ],
      },
    ]);
  });

  it("una descripcion vacia no tiene secciones", () => {
    expect(parseBody("  \n<!-- nada -->\n")).toEqual([]);
  });
});

describe("imagenes", () => {
  it("reconoce <img> de GitHub y ![alt](url) como bloques de imagen", () => {
    const [section] = parseBody(
      '## Screenshots\n\n<img width="1910" height="905" alt="image" src="https://github.com/user-attachments/assets/3f05d7e6" />\n\nTexto ![captura](https://github.com/user-attachments/assets/abc) despues',
    );
    expect(section.blocks).toEqual([
      { kind: "image", src: "https://github.com/user-attachments/assets/3f05d7e6", alt: "image" },
      { kind: "paragraph", text: "Texto" },
      { kind: "image", src: "https://github.com/user-attachments/assets/abc", alt: "captura" },
      { kind: "paragraph", text: "despues" },
    ]);
  });

  it("una seccion con solo una imagen no es de relleno", () => {
    const [section] = parseBody("## Screenshots\n\n![x](https://github.com/user-attachments/assets/a)");
    expect(isPlaceholder(section)).toBe(false);
  });

  it("ignora imagenes sin src http(s)", () => {
    const [section] = parseBody('## A\n\n<img src="javascript:alert(1)">\n![x](file:///etc/passwd)');
    expect(JSON.stringify(section.blocks)).not.toContain('"image"');
  });
});

describe("sectionKind", () => {
  it.each([
    ["Contexto", "problem"],
    ["Problem", "problem"],
    ["Cambios", "what"],
    ["Summary", "what"],
    ["Qué hace", "what"],
    ["How to test", "test"],
    ["Pruebas", "test"],
    ["QA", "test"],
    ["Riesgos", "risk"],
    ["Tickets", "links"],
    ["Capturas", "visual"],
    ["Notas", "other"],
  ])("%s es %s", (title, kind) => {
    expect(sectionKind(title)).toBe(kind);
  });
});

describe("isPlaceholder", () => {
  it("detecta secciones que no aplican", () => {
    expect(isPlaceholder(parseBody("## Screenshots\n\nNo aplica: no hay cambios visuales.")[0])).toBe(true);
    expect(isPlaceholder(parseBody("## Screenshots\n\nN/A")[0])).toBe(true);
    expect(isPlaceholder(parseBody("## Cómo probar\n\nCorrer los tests.")[0])).toBe(false);
  });
});
