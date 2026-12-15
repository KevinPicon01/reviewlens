// Coloreado de sintaxis por linea y textos de los tipos de evidencia.
import hljs from "highlight.js/lib/core";
import bash from "highlight.js/lib/languages/bash";
import css from "highlight.js/lib/languages/css";
import go from "highlight.js/lib/languages/go";
import javascript from "highlight.js/lib/languages/javascript";
import json from "highlight.js/lib/languages/json";
import markdown from "highlight.js/lib/languages/markdown";
import python from "highlight.js/lib/languages/python";
import ruby from "highlight.js/lib/languages/ruby";
import rust from "highlight.js/lib/languages/rust";
import sql from "highlight.js/lib/languages/sql";
import typescript from "highlight.js/lib/languages/typescript";
import xml from "highlight.js/lib/languages/xml";
import yaml from "highlight.js/lib/languages/yaml";
import type { EvidenceKind } from "../bindings/EvidenceKind";

const LANGUAGES = { bash, css, go, javascript, json, markdown, python, ruby, rust, sql, typescript, xml, yaml };
for (const [name, lang] of Object.entries(LANGUAGES)) hljs.registerLanguage(name, lang);

const BY_EXT: Record<string, string> = {
  rb: "ruby",
  rake: "ruby",
  gemspec: "ruby",
  jbuilder: "ruby",
  rs: "rust",
  ts: "typescript",
  tsx: "typescript",
  js: "javascript",
  jsx: "javascript",
  mjs: "javascript",
  json: "json",
  py: "python",
  go: "go",
  md: "markdown",
  yml: "yaml",
  yaml: "yaml",
  sql: "sql",
  sh: "bash",
  css: "css",
  scss: "css",
  html: "xml",
  erb: "xml",
  vue: "xml",
  xml: "xml",
};
const BY_NAME: Record<string, string> = { Gemfile: "ruby", Rakefile: "ruby", Dockerfile: "bash" };

export function languageFor(path: string): string | null {
  const name = path.split("/").pop() ?? "";
  if (BY_NAME[name]) return BY_NAME[name];
  const ext = name.includes(".") ? (name.split(".").pop() ?? "").toLowerCase() : "";
  return BY_EXT[ext] ?? null;
}

const escape = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** HTML seguro de una linea; cada linea se colorea sola, asi que un string multilinea puede verse parcial. */
export function highlightLine(content: string, language: string | null): string {
  if (!language) return escape(content);
  try {
    return hljs.highlight(content, { language, ignoreIllegals: true }).value;
  } catch {
    return escape(content);
  }
}

/** Lo visto en el codigo no necesita aviso; lo deducido o supuesto si. */
export function evidenceLabel(kind: EvidenceKind): string | null {
  if (kind === "inference") return "Deducido por el agente";
  if (kind === "hypothesis") return "Supuesto del agente, sin confirmar";
  return null;
}
