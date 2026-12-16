// Pasos de la configuracion guiada a partir del diagnostico de herramientas.
import type { HealthReport } from "../bindings/HealthReport";
import { agentState } from "./health";

export type StepId = "git" | "gh" | "ghLogin" | "agent";
export type Step = { id: StepId; title: string; done: boolean };

export function onboardingSteps(h: HealthReport): Step[] {
  const agent = h.agents.find((a) => a.kind === h.selectedAgent);
  return [
    { id: "git", title: "Git", done: h.git.found && !h.git.detail },
    { id: "gh", title: "GitHub CLI", done: h.gh.found && Boolean(h.gh.version) },
    { id: "ghLogin", title: "Cuenta de GitHub", done: Boolean(h.ghAccount) },
    { id: "agent", title: "Tu agente", done: Boolean(agent && agentState(agent).ready) },
  ];
}

export function currentStep(steps: Step[]): Step | null {
  return steps.find((s) => !s.done) ?? null;
}

/** La primera vez siempre; despues, solo si falta lo minimo para abrir PRs (git y gh). */
export function needsOnboarding(h: HealthReport, completed: boolean): boolean {
  if (!completed) return true;
  return onboardingSteps(h)
    .filter((s) => s.id !== "agent")
    .some((s) => !s.done);
}

const KEY = "onboarding.completed";
export const loadCompleted = () => localStorage.getItem(KEY) === "true";
export const saveCompleted = (value: boolean) => localStorage.setItem(KEY, String(value));
