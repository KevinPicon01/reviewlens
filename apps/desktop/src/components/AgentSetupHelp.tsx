import { useState } from "react";
import type { AgentInfo } from "../bindings/AgentInfo";
import type { SetupTurn } from "../bindings/SetupTurn";
import { agentSetupHelp, cancelAgentSetupHelp, toAppError } from "../lib/api";

const FIRST_QUESTION = "Que tengo que hacer para que funcione?";

/**
 * Diagnostico del agente y una conversacion con Claude Code que explica los pasos. El
 * ayudante no ejecuta comandos ni ve credenciales: la persona hace los pasos en su terminal.
 */
export function AgentSetupHelp({
  agent,
  helperAvailable,
  onRecheck,
  checking,
}: {
  agent: AgentInfo;
  /** Claude Code esta listo para responder. */
  helperAvailable: boolean;
  onRecheck: () => void;
  checking: boolean;
}) {
  const [turns, setTurns] = useState<SetupTurn[]>([]);
  const [pending, setPending] = useState<string | null>(null);
  const [input, setInput] = useState("");
  const [error, setError] = useState<string | null>(null);
  const busy = pending !== null;

  const ask = async (question: string) => {
    const q = question.trim();
    if (!q || busy) return;
    const history = turns;
    setTurns([...history, { role: "user", content: q }]);
    setInput("");
    setError(null);
    setPending("");
    try {
      const answer = await agentSetupHelp(agent.kind, history, q, (t) => setPending((p) => (p ?? "") + t));
      setTurns((all) => [...all, { role: "assistant", content: answer }]);
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setPending(null);
    }
  };

  const t = agent.tool;
  return (
    <div className="mt-3 space-y-3 rounded-md border border-zinc-800 bg-zinc-950 p-3 text-xs">
      <section aria-label="Diagnostico">
        <h4 className="mb-1 font-medium text-zinc-300">Lo que vio ReviewLens</h4>
        <dl className="grid grid-cols-[auto_1fr] gap-x-3 gap-y-0.5 text-zinc-400">
          <dt>Ejecutable</dt>
          <dd className="break-all font-mono">{t.path ?? `\`${t.name}\` no esta en el PATH`}</dd>
          <dt>Version</dt>
          <dd className="break-all font-mono">{t.version ?? "no responde"}</dd>
          {t.detail && (
            <>
              <dt>Detalle</dt>
              <dd className="break-all">{t.detail}</dd>
            </>
          )}
          <dt>Sesion</dt>
          <dd>{agent.loggedIn === true ? "iniciada" : agent.loggedIn === false ? "sin iniciar" : "desconocida"}</dd>
        </dl>
        {!agent.supported && (
          <p className="mt-2 text-amber-300">
            ReviewLens todavia no puede usar este agente para analizar: su adaptador esta en desarrollo. Puedes dejarlo
            instalado para cuando este disponible.
          </p>
        )}
      </section>

      {helperAvailable ? (
        <section aria-label="Ayuda del agente" className="space-y-2">
          {turns.length === 0 && !busy && (
            <button
              type="button"
              onClick={() => ask(FIRST_QUESTION)}
              className="rounded bg-sky-700 px-2.5 py-1 font-medium text-white hover:bg-sky-600"
            >
              Pedirle a Claude Code los pasos
            </button>
          )}
          {turns.map((turn, i) => (
            <p
              key={i}
              className={`whitespace-pre-wrap break-words rounded p-2 leading-relaxed ${
                turn.role === "user" ? "bg-zinc-900 text-zinc-300" : "text-zinc-200"
              }`}
            >
              {turn.content}
            </p>
          ))}
          {busy && (
            <div className="space-y-1">
              <p className="whitespace-pre-wrap break-words p-2 leading-relaxed text-zinc-200">
                {pending || "Pensando..."}
              </p>
              <button type="button" onClick={() => cancelAgentSetupHelp()} className="text-zinc-400 hover:text-zinc-200">
                Cancelar
              </button>
            </div>
          )}
          {error && (
            <p role="alert" className="text-red-400">
              {error}
            </p>
          )}
          {turns.length > 0 && (
            <form
              onSubmit={(e) => {
                e.preventDefault();
                ask(input);
              }}
              className="flex gap-2"
            >
              <input
                value={input}
                onChange={(e) => setInput(e.target.value)}
                placeholder="Cuentale que paso al seguir los pasos..."
                className="min-w-0 flex-1 rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-zinc-200"
              />
              <button
                type="submit"
                disabled={busy || !input.trim()}
                className="rounded border border-zinc-700 px-2 py-1 text-zinc-200 hover:bg-zinc-800 disabled:opacity-50"
              >
                Enviar
              </button>
            </form>
          )}
          <p className="text-zinc-500">
            Claude Code solo explica: no ejecuta comandos ni ve tus credenciales. Los pasos los haces tu en la terminal.
            Se le envia el diagnostico de arriba, nada de tu codigo.
          </p>
        </section>
      ) : (
        <section aria-label="Pasos basicos" className="space-y-1 text-zinc-300">
          <p>Para recibir ayuda guiada necesitas Claude Code funcionando. Mientras tanto:</p>
          <ol className="list-decimal space-y-0.5 pl-5">
            <li>Instala o reinstala la CLI ({t.found ? "la instalacion actual no responde" : "no esta instalada"}).</li>
            <li>
              Comprueba que <code className="font-mono">{t.name} --version</code> responda en la terminal.
            </li>
            <li>
              Inicia sesion con <code className="font-mono">{agent.loginCommand}</code>.
            </li>
          </ol>
        </section>
      )}

      <button
        type="button"
        onClick={onRecheck}
        disabled={checking}
        className="rounded border border-zinc-700 px-2 py-1 text-zinc-200 hover:bg-zinc-800 disabled:opacity-50"
      >
        {checking ? "Verificando..." : "Ya lo hice, verificar de nuevo"}
      </button>
    </div>
  );
}
