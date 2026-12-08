import { useEffect, useState } from "react";
import type { AppError } from "../bindings/AppError";
import type { HealthReport } from "../bindings/HealthReport";
import type { Snapshot } from "../bindings/Snapshot";
import type { ToolStatus } from "../bindings/ToolStatus";
import { api, toAppError } from "../lib/api";

type Props = { onImported: (snapshot: Snapshot) => void };

export function SetupScreen({ onImported }: Props) {
  const [health, setHealth] = useState<HealthReport | null>(null);
  const [checking, setChecking] = useState(true);
  const [url, setUrl] = useState("");
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<AppError | null>(null);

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
      onImported(await api.importPr(url));
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setImporting(false);
    }
  };

  return (
    <main className="mx-auto flex h-full max-w-2xl flex-col justify-center gap-8 px-6">
      <header>
        <h1 className="text-2xl font-semibold">ReviewLens</h1>
        <p className="mt-1 text-sm text-zinc-400">
          Revisa un pull request de GitHub por unidades de cambio, con tu propio agente.
        </p>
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
            <ToolRow
              tool={health.agent}
              optional
              warn={health.agent.found && health.agentLoggedIn === false}
            />
          </ul>
        ) : (
          <p className="text-sm text-zinc-500">{checking ? "Verificando..." : "Sin datos."}</p>
        )}
        <p className="mt-4 text-xs leading-relaxed text-zinc-500">
          ReviewLens no provee ni elige el agente. Si usas un agente remoto, el codigo que le
          compartas puede salir de este equipo; eres responsable de que su uso este permitido en tu
          contexto. La autenticacion de GitHub la gestiona gh: la app no guarda tokens.
        </p>
      </section>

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
