import { describe, expect, it } from "vitest";
import type { AgentInfo } from "../bindings/AgentInfo";
import type { HealthReport } from "../bindings/HealthReport";
import { currentStep, needsOnboarding, onboardingSteps } from "./onboarding";

const tool = (name: string, over: Partial<AgentInfo["tool"]> = {}) => ({
  name,
  found: true,
  path: `/bin/${name}`,
  version: `${name} 1.0`,
  detail: null,
  ...over,
});
const agent = (kind: AgentInfo["kind"], over: Partial<AgentInfo> = {}): AgentInfo => ({
  kind,
  name: kind,
  tool: tool(kind),
  loggedIn: true,
  supported: true,
  loginCommand: kind,
  installCommand: `npm install -g ${kind}`,
  loginSteps: "",
  ...over,
});
const health = (over: Partial<HealthReport> = {}): HealthReport => ({
  git: tool("git"),
  gh: tool("gh"),
  ghAccount: "dev",
  agents: [agent("claude-code"), agent("codex")],
  selectedAgent: "claude-code",
  ...over,
});

describe("onboardingSteps", () => {
  it("todo listo marca los cuatro pasos como hechos", () => {
    const steps = onboardingSteps(health());
    expect(steps.map((s) => s.id)).toEqual(["git", "gh", "ghLogin", "agent"]);
    expect(steps.every((s) => s.done)).toBe(true);
    expect(currentStep(steps)).toBeNull();
  });

  it("sin gh, el paso actual es instalarlo y el login queda pendiente", () => {
    const steps = onboardingSteps(health({ gh: tool("gh", { found: false, version: null }), ghAccount: null }));
    expect(currentStep(steps)?.id).toBe("gh");
    expect(steps.find((s) => s.id === "ghLogin")?.done).toBe(false);
  });

  it("git con problema no esta listo", () => {
    const steps = onboardingSteps(health({ git: tool("git", { detail: "Instala las herramientas de Xcode" }) }));
    expect(currentStep(steps)?.id).toBe("git");
  });

  it("el agente elegido sin sesion deja pendiente el ultimo paso", () => {
    const h = health({ selectedAgent: "codex", agents: [agent("claude-code"), agent("codex", { loggedIn: false })] });
    expect(currentStep(onboardingSteps(h))?.id).toBe("agent");
  });
});

describe("needsOnboarding", () => {
  it("se muestra la primera vez aunque todo este listo", () => {
    expect(needsOnboarding(health(), false)).toBe(true);
  });
  it("despues de completarlo no vuelve a aparecer", () => {
    expect(needsOnboarding(health(), true)).toBe(false);
  });
  it("si falta gh se muestra aunque se haya completado antes", () => {
    expect(needsOnboarding(health({ ghAccount: null }), true)).toBe(true);
  });
});
