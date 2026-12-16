// Estado de herramientas y agentes, para la configuracion y el aviso del inicio.
import type { AgentInfo } from "../bindings/AgentInfo";
import type { HealthReport } from "../bindings/HealthReport";

export function agentState(agent: AgentInfo): { label: string; tone: string; ready: boolean } {
  if (!agent.tool.found) return { label: "No instalado", tone: "text-zinc-400", ready: false };
  if (!agent.tool.version) return { label: "No responde", tone: "text-red-400", ready: false };
  if (!agent.supported) return { label: "Proximamente", tone: "text-zinc-400", ready: false };
  if (agent.loggedIn === false) return { label: "Sin sesion", tone: "text-amber-400", ready: false };
  if (agent.loggedIn === true) return { label: "Listo", tone: "text-emerald-400", ready: true };
  return { label: "Sesion desconocida", tone: "text-amber-400", ready: false };
}

/** Lo que impide revisar o analizar, en frases cortas. Vacio si todo esta listo. */
export function setupProblems(h: HealthReport): string[] {
  const problems: string[] = [];
  if (!h.git.found || h.git.detail) problems.push("git no esta listo.");
  if (!h.gh.found) problems.push("Falta gh (GitHub CLI).");
  else if (!h.ghAccount) problems.push("gh no tiene una sesion iniciada.");
  const agent = h.agents.find((a) => a.kind === h.selectedAgent);
  if (agent) {
    const state = agentState(agent);
    if (!state.ready) problems.push(`${agent.name}: ${state.label.toLowerCase()}.`);
  }
  return problems;
}

/** Resumen discreto para el inicio: cuenta de gh y agente elegido. */
export function statusLine(h: HealthReport): string {
  const agent = h.agents.find((a) => a.kind === h.selectedAgent);
  return `${h.ghAccount ?? "gh sin sesion"} · ${agent?.name ?? "sin agente"}`;
}
