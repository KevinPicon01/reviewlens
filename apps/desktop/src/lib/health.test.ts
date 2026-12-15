import { describe, expect, it } from "vitest";
import type { AgentInfo } from "../bindings/AgentInfo";
import type { HealthReport } from "../bindings/HealthReport";
import { agentState, setupProblems, statusLine } from "./health";

const tool = (name: string, over: Partial<AgentInfo["tool"]> = {}) => ({
  name,
  found: true,
  path: `/bin/${name}`,
  version: `${name} 1.0`,
  detail: null,
  ...over,
});

const claude: AgentInfo = {
  kind: "claude-code",
  name: "Claude Code",
  tool: tool("claude"),
  loggedIn: true,
  supported: true,
  loginCommand: "claude",
  installCommand: "npm install -g @anthropic-ai/claude-code",
  loginSteps: "",
};
const codex: AgentInfo = { ...claude, kind: "codex", name: "Codex CLI", tool: tool("codex", { version: null }), supported: false };

const health = (over: Partial<HealthReport> = {}): HealthReport => ({
  git: tool("git"),
  gh: tool("gh"),
  ghAccount: "kpicon-a11y",
  agents: [claude, codex],
  selectedAgent: "claude-code",
  ...over,
});

describe("agentState", () => {
  it("distingue listo, no responde y sin sesion", () => {
    expect(agentState(claude).ready).toBe(true);
    expect(agentState(codex)).toMatchObject({ label: "No responde", ready: false });
    expect(agentState({ ...claude, loggedIn: false })).toMatchObject({ label: "Sin sesion", ready: false });
  });
});

describe("setupProblems", () => {
  it("sin problemas cuando todo esta listo", () => {
    expect(setupProblems(health())).toEqual([]);
  });
  it("avisa de gh sin sesion y del agente elegido que no esta listo", () => {
    const problems = setupProblems(health({ ghAccount: null, selectedAgent: "codex" }));
    expect(problems).toHaveLength(2);
    expect(problems[0]).toContain("gh");
    expect(problems[1]).toContain("Codex CLI");
  });
  it("no avisa de agentes no elegidos", () => {
    expect(setupProblems(health({ agents: [claude, codex] }))).toEqual([]);
  });
});

describe("statusLine", () => {
  it("cuenta de gh y agente elegido", () => {
    expect(statusLine(health())).toBe("kpicon-a11y · Claude Code");
    expect(statusLine(health({ ghAccount: null }))).toBe("gh sin sesion · Claude Code");
  });
});
