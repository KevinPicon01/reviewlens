import { InboxPanel } from "./InboxPanel";
import { Preferences } from "./Preferences";
import { useEffect, useState } from "react";
import type { AppError } from "../bindings/AppError";
import type { AgentInfo } from "../bindings/AgentInfo";
import type { AgentKind } from "../bindings/AgentKind";
import type { HealthReport } from "../bindings/HealthReport";
import type { Snapshot } from "../bindings/Snapshot";
import type { SnapshotSummary } from "../bindings/SnapshotSummary";
import type { ToolStatus } from "../bindings/ToolStatus";
import { api, toAppError } from "../lib/api";
import { agentState, setupProblems, statusLine } from "../lib/health";
import { AgentSetupHelp } from "./AgentSetupHelp";

type Props = { onOpen: (snapshot: Snapshot) => void };

export function SetupScreen({ onOpen }: Props) {
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [checking, setChecking] = useState(true);
  const [url, setUrl] = useState("");
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  const [recent, setRecent] = useState<SnapshotSummary[]>([]);
  const [view, setView] = useState<"home" | "settings">("home");

  useEffect(() => {
    api
      .listRecent()
      .then(setRecent)
      .catch((e) => setError(toAppError(e)));
  }, []);

  const openRecent = async (id: string) => {
    setError(null);
    try {
      onOpen(await api.openSnapshot(id));
    } catch (e) {
      setError(toAppError(e));
    }
  };

  const check = () => {
    setChecking(true);
    api
      .getHealth()
      .then(setHealth)
      .catch((e) => setError(toAppError(e)))
      .finally(() => setChecking(false));
  };

  useEffect(check, []);

  const ghReady = Boolean(health?.gh.found && health.ghAccount);

  const submit = async (event: React.FormEvent) => {
    event.preventDefault();
    if (!url.trim() || importing) return;
    setImporting(true);
    setError(null);
    try {
      onOpen(await api.importPr(url));
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setImporting(false);
    }
  };

  const problems = health ? setupProblems(health) : [];

  if (view === "settings") {
    return (
      <main className="mx-auto flex min-h-full max-w-4xl flex-col gap-8 px-6 py-10">
        <header className="flex items-center gap-3">
          <button
            type="button"
            onClick={() => setView("home")}
            className="rounded px-2 py-1 text-sm text-zinc-400 hover:bg-zinc-800"
          >
            &larr; Volver
          </button>
          <h1 className="text-xl font-semibold">Configuracion</h1>
        </header>
      <section aria-labelledby="setup-title" className="rounded-lg border border-zinc-800 p-4">
          <div className="mb-3 flex items-center justify-between">
            <h2 id="setup-title" className="text-sm font-medium text-zinc-300">
              Herramientas locales
            </h2>
            <button
              type="button"
              onClick={check}
              disabled={checking}
              className="rounded px-2 py-1 text-xs text-zinc-400 hover:bg-zinc-800 disabled:opacity-50"
            >
              {checking ? "Verificando..." : "Verificar de nuevo"}
            </button>
          </div>
          {health ? (
            <ul className="space-y-2">
              <ToolRow tool={health.git} />
              <ToolRow
                tool={health.gh}
                extra={
                  health.gh.found
                    ? health.ghAccount
                      ? `Cuenta activa: ${health.ghAccount}`
                      : "gh no esta autenticado. Ejecuta `gh auth login` en la terminal."
                    : undefined
                }
                warn={health.gh.found && !health.ghAccount}
              />

            </ul>
          ) : (
            <p className="text-sm text-zinc-500">{checking ? "Verificando..." : "Sin datos."}</p>
          )}
          <p className="mt-4 text-xs leading-relaxed text-zinc-500">
            La autenticacion de GitHub la gestiona gh: la app no guarda tokens.
          </p>
        </section>

        {health && (
          <AgentPicker
            health={health}
            onChange={(kind) =>
              api
                .setAgent(kind)
                .then(() => setHealth({ ...health, selectedAgent: kind }))
                .catch((e) => setError(toAppError(e)))
            }
            onRecheck={check}
            checking={checking}
          />
        )}

        <Preferences />
      </main>
    );
  }

  return (
    <main className="mx-auto flex min-h-full max-w-4xl flex-col gap-8 px-6 py-10">
      <header className="flex items-start gap-4">
        <div className="min-w-0 flex-1">
          <h1 className="text-2xl font-semibold">ReviewLens</h1>
          <p className="mt-1 text-sm text-zinc-400">
            Revisa un pull request de GitHub por unidades de cambio, con tu propio agente.
          </p>
        </div>
        <div className="flex shrink-0 items-center gap-3 pt-1 text-xs text-zinc-500">
          <span>{health ? statusLine(health) : checking ? "Verificando..." : ""}</span>
          <button
            type="button"
            onClick={() => setView("settings")}
            className="rounded border border-zinc-700 px-2.5 py-1 text-zinc-300 hover:bg-zinc-800"
          >
            Configuracion
          </button>
        </div>
      </header>

      {problems.length > 0 && (
        <div role="status" className="flex items-start gap-3 rounded-md border border-amber-800 bg-amber-950/40 px-3 py-2 text-sm">
          <ul className="flex-1 text-amber-200">
            {problems.map((p) => (
              <li key={p}>{p}</li>
            ))}
          </ul>
          <button
            type="button"
            onClick={() => setView("settings")}
            className="shrink-0 text-xs text-amber-200 underline hover:text-amber-100"
          >
            Revisar en Configuracion
          </button>
        </div>
      )}

      <form onSubmit={submit} className="space-y-2">
        <label htmlFor="pr-url" className="block text-sm font-medium text-zinc-300">
          URL del pull request
        </label>
        <div className="flex gap-2">
          <input
            id="pr-url"
            type="url"
            inputMode="url"
            autoComplete="off"
            spellCheck={false}
            placeholder="https://github.com/owner/repo/pull/123"
            value={url}
            onChange={(e) => setUrl(e.target.value)}
            className="min-w-0 flex-1 rounded-md border border-zinc-700 bg-zinc-900 px-3 py-2 font-mono text-sm placeholder:text-zinc-600"
          />
          <button
            type="submit"
            disabled={!ghReady || importing || !url.trim()}
            className="rounded-md bg-sky-600 px-4 py-2 text-sm font-medium text-white hover:bg-sky-500 disabled:cursor-not-allowed disabled:opacity-40"
          >
            {importing ? "Importando..." : "Importar"}
          </button>
        </div>
        {error && (
          <p role="alert" className="text-sm text-red-400">
            {error.message}
          </p>
        )}
      </form>

      <InboxPanel ready={ghReady} onOpen={onOpen} />

      {recent.length > 0 && (
        <section aria-labelledby="recent-title">
          <h2 id="recent-title" className="mb-2 text-sm font-medium text-zinc-300">
            Abiertos recientemente
          </h2>
          <ul className="divide-y divide-zinc-800 rounded-lg border border-zinc-800">
            {recent.map((item) => (
              <li key={item.id}>
                <button
                  type="button"
                  onClick={() => openRecent(item.id)}
                  className="flex w-full items-baseline gap-3 px-3 py-2 text-left text-sm hover:bg-zinc-900"
                >
                  <span className="shrink-0 font-mono text-xs text-zinc-500">
                    {item.owner}/{item.repo}#{item.number}
                  </span>
                  <span className="min-w-0 flex-1 truncate" title={item.title}>
                    {item.title}
                  </span>
                  <span className="shrink-0 text-xs text-zinc-500">{item.author}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      )}

    </main>
  );
}

function ToolRow({
  tool,
  extra,
  warn,
  optional,
}: {
  tool: ToolStatus;
  extra?: string;
  warn?: boolean;
  optional?: boolean;
}) {
  const ok = tool.found && !tool.detail && !warn;
  const label = ok ? "Listo" : tool.found ? "Revisar" : optional ? "No encontrado (opcional)" : "Falta";
  const tone = ok ? "text-emerald-400" : optional && !tool.found ? "text-zinc-400" : "text-amber-400";

  return (
    <li className="text-sm">
      <div className="flex items-baseline justify-between gap-4">
        <span className="font-mono">{tool.name}</span>
        <span className={tone}>{label}</span>
      </div>
      <div className="text-xs text-zinc-500">
        {tool.version && <div>{tool.version}</div>}
        {tool.detail && <div>{tool.detail}</div>}
        {extra && <div>{extra}</div>}
      </div>
    </li>
  );
}

/** Selector del agente (BYOA). La sesion la maneja la CLI de cada proveedor. */
function AgentPicker({
  health,
  onChange,
  onRecheck,
  checking,
}: {
  health: HealthReport;
  onChange: (kind: AgentKind) => void;
  onRecheck: () => void;
  checking: boolean;
}) {
  const [loginError, setLoginError] = useState<string | null>(null);
  const [opened, setOpened] = useState<AgentKind | null>(null);
  const [helping, setHelping] = useState<AgentKind | null>(null);
  const claude = health.agents.find((a) => a.kind === "claude-code");
  const helperAvailable = Boolean(claude && agentState(claude).ready);

  const login = async (agent: AgentInfo) => {
    setLoginError(null);
    try {
      await api.openAgentLogin(agent.kind);
      setOpened(agent.kind);
    } catch (e) {
      setLoginError(toAppError(e).message);
    }
  };

  return (
    <section aria-labelledby="agent-title" className="rounded-lg border border-zinc-800 p-4">
      <h2 id="agent-title" className="mb-3 text-sm font-medium text-zinc-300">
        Tu agente
      </h2>
      <div role="radiogroup" aria-labelledby="agent-title" className="space-y-2">
        {health.agents.map((agent) => {
          const state = agentState(agent);
          const selected = health.selectedAgent === agent.kind;
          const needsLogin = agent.supported && agent.tool.found && agent.loggedIn !== true;
          return (
            <div
              key={agent.kind}
              className={`rounded-md border px-3 py-2 text-sm ${selected ? "border-sky-600 bg-sky-950/20" : "border-zinc-800"}`}
            >
              <label className="flex cursor-pointer items-center gap-3">
                <input
                  type="radio"
                  name="agent"
                  checked={selected}
                  onChange={() => onChange(agent.kind)}
                  className="accent-sky-500"
                />
                <span className="flex-1">{agent.name}</span>
                <span className={`text-xs ${state.tone}`}>{state.label}</span>
              </label>
              {selected && (
                <div className="mt-2 space-y-2 pl-7 text-xs text-zinc-500">
                  {agent.tool.version && <div>{agent.tool.version}</div>}
                  {agent.tool.detail && <div>{agent.tool.detail}</div>}
                  {needsLogin && (
                    <div className="space-y-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <button
                          type="button"
                          onClick={() => login(agent)}
                          className="rounded border border-zinc-600 px-2 py-1 text-zinc-200 hover:bg-zinc-800"
                        >
                          Iniciar sesion en la Terminal
                        </button>
                        <button
                          type="button"
                          onClick={onRecheck}
                          disabled={checking}
                          className="rounded px-2 py-1 text-zinc-400 hover:bg-zinc-800 disabled:opacity-50"
                        >
                          {checking ? "Verificando..." : "Ya inicie sesion"}
                        </button>
                      </div>
                      {opened === agent.kind && <p>{agent.loginSteps}</p>}
                      <p>
                        O ejecuta <code className="font-mono text-zinc-300">{agent.loginCommand}</code> en tu terminal.
                      </p>
                    </div>
                  )}
                </div>
              )}
              {!state.ready && (
                <div className="pl-7">
                  <button
                    type="button"
                    onClick={() => setHelping((k) => (k === agent.kind ? null : agent.kind))}
                    aria-expanded={helping === agent.kind}
                    className="mt-2 text-xs text-sky-400 hover:text-sky-300"
                  >
                    {helping === agent.kind ? "Ocultar ayuda" : "Ayudame a configurarlo"}
                  </button>
                  {helping === agent.kind && (
                    <AgentSetupHelp
                      agent={agent}
                      helperAvailable={helperAvailable && agent.kind !== "claude-code"}
                      onRecheck={onRecheck}
                      checking={checking}
                    />
                  )}
                </div>
              )}
            </div>
          );
        })}
      </div>
      {loginError && (
        <p role="alert" className="mt-2 text-xs text-red-400">
          {loginError}
        </p>
      )}
      <p className="mt-3 text-xs leading-relaxed text-zinc-500">
        ReviewLens no provee ni elige el agente, ni guarda sus credenciales. Si usas un agente remoto, el codigo que le
        compartas puede salir de este equipo; eres responsable de que su uso este permitido en tu contexto.
      </p>
    </section>
  );
}
