// Textos de un hallazgo: titulo visible, comentario para el autor y prompt para otro agente.
import type { Evidence } from "../bindings/Evidence";
import type { Finding } from "../bindings/Finding";

/** El problema en una frase; los analisis antiguos no traen titulo y usan la explicacion. */
export function findingTitle(f: Finding): string {
  return f.title.trim() || f.hypothesis.trim();
}

/** Comentario para el autor: problema, explicacion, impacto y sugerencia. */
export function findingComment(f: Finding): string {
  const parts = [`**${findingTitle(f)}**`];
  if (f.title.trim() && f.hypothesis.trim()) parts.push(f.hypothesis.trim());
  if (f.impact.trim()) parts.push(`**Impacto:** ${f.impact.trim()}`);
  if (f.suggestion.trim()) parts.push(`**Sugerencia:** ${f.suggestion.trim()}`);
  return parts.join("\n\n");
}

const LANG: Record<string, string> = {
  rb: "ruby",
  rake: "ruby",
  erb: "erb",
  rs: "rust",
  ts: "ts",
  tsx: "tsx",
  js: "js",
  jsx: "jsx",
  vue: "vue",
  py: "python",
  go: "go",
  md: "markdown",
  yml: "yaml",
  yaml: "yaml",
  json: "json",
  sql: "sql",
  sh: "bash",
};

function fence(lines: string[]): string {
  const longest = Math.max(2, ...lines.map((l) => Math.max(0, ...(l.match(/`+/g) ?? []).map((m) => m.length))));
  return "`".repeat(longest + 1);
}

/** Instrucciones para pedirle a otro agente que verifique y corrija el hallazgo. */
export function agentPrompt(f: Finding, evidence: Evidence | null, code: string[]): string {
  const parts = [
    "Revisa el codigo en la ubicacion indicada abajo. Un agente de IA identifico un posible problema.\n" +
      "Verifica si es real. Si lo es, propon una solucion; si no, explica por que no aplica.",
  ];
  if (evidence) {
    const range =
      evidence.startLine === evidence.endLine
        ? `linea ${evidence.startLine}`
        : `lineas ${evidence.startLine}-${evidence.endLine}`;
    const version = evidence.side === "LEFT" ? "version anterior" : "version nueva";
    parts.push(`**Ubicacion:** \`${evidence.path}\`, ${range} (${version}).`);
    if (code.length > 0) {
      const ext = evidence.path.split(".").pop()?.toLowerCase() ?? "";
      const f3 = fence(code);
      parts.push(`**Codigo afectado:**\n${f3}${LANG[ext] ?? ""}\n${code.join("\n")}\n${f3}`);
    }
  }
  const title = findingTitle(f).replace(/\.$/, "");
  const explanation = f.title.trim() ? ` ${f.hypothesis.trim()}` : "";
  parts.push(`**Problema:** ${title}.${explanation}`);
  if (f.impact.trim()) parts.push(`**Impacto:** ${f.impact.trim()}`);
  if (f.suggestion.trim()) parts.push(`**Solucion sugerida:** ${f.suggestion.trim()}`);
  return parts.join("\n\n");
}
