import { useEffect, useState } from "react";
import type { AgentKind } from "../bindings/AgentKind";
import type { HealthReport } from "../bindings/HealthReport";
import type { SetupAction } from "../bindings/SetupAction";
import { api, toAppError } from "../lib/api";
import { agentState } from "../lib/health";
import { type Step, type StepId, currentStep, onboardingSteps } from "../lib/onboarding";
import { CheckCircleIcon, LogoMark } from "./Icons";

type Props = {
  health: HealthReport | null;
  checking: boolean;
  onRecheck: () => void;
  onDone: () => void;
};

/** Configuracion guiada del primer uso: git, gh, cuenta de GitHub y agente. */
export function Onboarding({ health, checking, onRecheck, onDone }: Props) {
  const steps = health ? onboardingSteps(health) : [];
  const current = currentStep(steps);
  const [selected, setSelected] = useState<StepId | null>(null);
  const active = steps.find((s) => s.id === selected) ?? current ?? steps[steps.length - 1];

  // Al volver de la Terminal se verifica de nuevo, sin pedir un clic.
  useEffect(() => {
    const onFocus = () => onRecheck();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [onRecheck]);

  // Cuando un paso se completa, se avanza al siguiente pendiente.
  useEffect(() => {
    if (selected && steps.find((s) => s.id === selected)?.done) setSelected(null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [health]);

  const allDone = steps.length > 0 && !current;

  return (
    <main className="mx-auto flex min-h-full max-w-4xl flex-col gap-8 px-8 py-10">
      <header className="flex items-center gap-3">
        <LogoMark />
        <div>
          <h1 className="text-lg font-semibold tracking-tight">Bienvenido a ReviewLens</h1>
          <p className="text-sm text-zinc-400">Dejemos todo listo en unos minutos. Cada paso se verifica solo.</p>
        </div>
      </header>

      {!health ? (
        <p className="text-sm text-zinc-400">{checking ? "Revisando tu equipo..." : "No se pudo revisar el equipo."}</p>
      ) : (
        <div className="grid grid-cols-[220px_1fr] gap-6">
          <ol className="space-y-1">
            {steps.map((step, i) => (
              <li key={step.id}>
                <button
                  type="button"
                  onClick={() => setSelected(step.id)}
                  className={`flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left text-sm ${active?.id === step.id ? "bg-zinc-800/80 text-zinc-100" : "text-zinc-400 hover:bg-zinc-900"}`}
                >
                  <StepBadge step={step} index={i} />
                  {step.title}
                </button>
              </li>
            ))}
          </ol>

          <section className="rounded-2xl border border-zinc-800 bg-zinc-900/40 p-6">
            {allDone && !selected ? (
              <Finished health={health} onDone={onDone} />
            ) : (
              active && <StepDetail step={active} health={health} checking={checking} onRecheck={onRecheck} />
            )}
          </section>
        </div>
      )}

      <footer className="flex items-center justify-between text-xs text-zinc-500">
        <span>Puedes repetir esta guia desde Configuracion.</span>
        <button type="button" onClick={onDone} className="hover:text-zinc-300">
          Omitir por ahora
        </button>
      </footer>
    </main>
  );
}

function StepBadge({ step, index }: { step: Step; index: number }) {
  if (step.done) return <CheckCircleIcon className="h-5 w-5 shrink-0 text-emerald-400" />;
  return (
    <span className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full border border-zinc-600 text-[11px]">
      {index + 1}
    </span>
  );
}

function StepDetail({
  step,
  health,
  checking,
  onRecheck,
}: {
  step: Step;
  health: HealthReport;
  checking: boolean;
  onRecheck: () => void;
}) {
  switch (step.id) {
    case "git":
      return (
        <Panel
          title="Git"
          done={step.done}
          doneText={health.git.version ?? "Git esta instalado."}
          intro="ReviewLens usa git para leer el codigo del PR."
          action={{ kind: "gitInstall" }}
          actionLabel="Instalar git"
          after="Sigue las instrucciones de la Terminal (en macOS se abre un instalador de Apple; en Linux te pide tu contrasena) y espera a que termine."
          detail={health.git.detail}
          checking={checking}
          onRecheck={onRecheck}
        />
      );
    case "gh":
      return (
        <Panel
          title="GitHub CLI"
          done={step.done}
          doneText={health.gh.version ?? "gh esta instalado."}
          intro="gh es la herramienta oficial de GitHub. ReviewLens la usa para leer PRs y publicar tus comentarios con tu cuenta."
          action={{ kind: "ghInstall" }}
          actionLabel="Instalar GitHub CLI"
          after="En macOS necesita Homebrew (brew.sh). En Linux usa el gestor de paquetes de tu distro y te pide tu contrasena. Si tu distro no trae gh, sigue github.com/cli/cli#installation."
          detail={health.gh.detail}
          checking={checking}
          onRecheck={onRecheck}
        />
      );
    case "ghLogin":
      return (
        <Panel
          title="Cuenta de GitHub"
          done={step.done}
          doneText={`Sesion iniciada como ${health.ghAccount}.`}
          intro="Inicia sesion en gh con la cuenta con la que revisas PRs. ReviewLens no guarda tu token: lo maneja gh."
          action={{ kind: "ghLogin" }}
          actionLabel="Iniciar sesion en GitHub"
          after="En la Terminal presiona Enter para abrir el navegador, pega el codigo que te muestra y autoriza. Si tu organizacion usa SSO, autoriza tambien el acceso a la organizacion."
          checking={checking}
          onRecheck={onRecheck}
          disabled={!health.gh.found}
          disabledText="Primero instala GitHub CLI."
        />
      );
    case "agent":
      return <AgentStep health={health} checking={checking} onRecheck={onRecheck} />;
  }
}

function Panel({
  title,
  done,
  doneText,
  intro,
  action,
  actionLabel,
  after,
  detail,
  checking,
  onRecheck,
  disabled,
  disabledText,
}: {
  title: string;
  done: boolean;
  doneText: string;
  intro: string;
  action: SetupAction;
  actionLabel: string;
  after: string;
  detail?: string | null;
  checking: boolean;
  onRecheck: () => void;
  disabled?: boolean;
  disabledText?: string;
}) {
  return (
    <div className="space-y-4">
      <h2 className="text-base font-semibold">{title}</h2>
      <p className="text-sm leading-relaxed text-zinc-300">{intro}</p>
      {done ? (
        <p className="flex items-center gap-2 rounded-lg bg-emerald-950/40 px-3 py-2 text-sm text-emerald-300">
          <CheckCircleIcon className="h-4 w-4" /> {doneText}
        </p>
      ) : disabled ? (
        <p className="text-sm text-zinc-500">{disabledText}</p>
      ) : (
        <TerminalAction action={action} label={actionLabel} after={after} detail={detail} checking={checking} onRecheck={onRecheck} />
      )}
    </div>
  );
}

function TerminalAction({
  action,
  label,
  after,
  detail,
  checking,
  onRecheck,
}: {
  action: SetupAction;
  label: string;
  after: string;
  detail?: string | null;
  checking: boolean;
  onRecheck: () => void;
}) {
  const [opened, setOpened] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [command, setCommand] = useState<string | null | undefined>(undefined);

  useEffect(() => {
    api
      .setupCommandText(action)
      .then(setCommand)
      .catch(() => setCommand(null));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [JSON.stringify(action)]);

  const open = async () => {
    setError(null);
    try {
      await api.openSetupTerminal(action);
      setOpened(true);
    } catch (e) {
      setError(toAppError(e).message);
    }
  };

  if (command === null) {
    return (
      <div className="space-y-3">
        {detail && <p className="text-sm text-amber-300">{detail}</p>}
        <p className="text-sm text-zinc-300">
          En tu sistema este paso no tiene un comando automatico. Instalalo como indica la guia de instalacion y luego
          verifica.
        </p>
        <button
          type="button"
          onClick={onRecheck}
          disabled={checking}
          className="rounded-lg border border-zinc-700 px-3 py-2 text-sm text-zinc-200 hover:bg-zinc-800 disabled:opacity-50"
        >
          {checking ? "Verificando..." : "Ya lo hice, verificar"}
        </button>
      </div>
    );
  }

  return (
    <div className="space-y-3">
      {detail && <p className="text-sm text-amber-300">{detail}</p>}
      {command && (
        <code className="block rounded-lg bg-zinc-950 px-3 py-2 font-mono text-xs text-zinc-300">$ {command}</code>
      )}
      <div className="flex flex-wrap items-center gap-2">
        <button
          type="button"
          onClick={open}
          className="rounded-lg bg-sky-600 px-4 py-2 text-sm font-medium text-white hover:bg-sky-500"
        >
          {label}
        </button>
        <button
          type="button"
          onClick={onRecheck}
          disabled={checking}
          className="rounded-lg px-3 py-2 text-sm text-zinc-300 hover:bg-zinc-800 disabled:opacity-50"
        >
          {checking ? "Verificando..." : "Ya lo hice, verificar"}
        </button>
      </div>
      <p className="text-xs leading-relaxed text-zinc-500">
        {opened ? after : "Se abre la Terminal con el comando listo. ReviewLens no lo ejecuta por su cuenta."}
      </p>
      {error && (
        <p role="alert" className="text-xs text-red-400">
          {error}
        </p>
      )}
    </div>
  );
}

function AgentStep({ health, checking, onRecheck }: { health: HealthReport; checking: boolean; onRecheck: () => void }) {
  const [error, setError] = useState<string | null>(null);
  const options = health.agents.filter((a) => a.supported);
  const agent = health.agents.find((a) => a.kind === health.selectedAgent);
  const state = agent ? agentState(agent) : null;

  const choose = async (kind: AgentKind) => {
    setError(null);
    try {
      await api.setAgent(kind);
      onRecheck();
    } catch (e) {
      setError(toAppError(e).message);
    }
  };

  return (
    <div className="space-y-4">
      <h2 className="text-base font-semibold">Tu agente</h2>
      <p className="text-sm leading-relaxed text-zinc-300">
        El agente analiza el PR y responde tus preguntas, con tu propia suscripcion. Corre en modo de solo lectura: lee el
        codigo del PR, sin escribir archivos ni usar la red. El codigo que analiza se envia a su proveedor.
      </p>
      <div role="radiogroup" className="grid grid-cols-2 gap-2">
        {options.map((a) => {
          const s = agentState(a);
          const selected = a.kind === health.selectedAgent;
          return (
            <button
              key={a.kind}
              type="button"
              role="radio"
              aria-checked={selected}
              onClick={() => choose(a.kind)}
              className={`rounded-xl border p-3 text-left ${selected ? "border-sky-600 bg-sky-950/30" : "border-zinc-800 hover:border-zinc-700"}`}
            >
              <span className="block text-sm font-medium">{a.name}</span>
              <span className={`text-xs ${s.tone}`}>{s.label}</span>
            </button>
          );
        })}
      </div>
      {agent && state && (
        state.ready ? (
          <p className="flex items-center gap-2 rounded-lg bg-emerald-950/40 px-3 py-2 text-sm text-emerald-300">
            <CheckCircleIcon className="h-4 w-4" /> {agent.name} esta listo{agent.tool.version ? ` (${agent.tool.version})` : ""}.
          </p>
        ) : !agent.tool.found || !agent.tool.version ? (
          <TerminalAction
            key={`install-${agent.kind}`}
            action={{ kind: "agentInstall", agent: agent.kind }}
            label={`Instalar ${agent.name}`}
            after="Necesita Node.js 18 o superior. Si la Terminal dice que no encuentra npm, instala Node.js (brew install node en macOS, o el gestor de tu distro) y vuelve a intentarlo."
            detail={agent.tool.found ? agent.tool.detail : null}
            checking={checking}
            onRecheck={onRecheck}
          />
        ) : (
          <TerminalAction
            key={`login-${agent.kind}`}
            action={{ kind: "agentLogin", agent: agent.kind }}
            label={`Iniciar sesion en ${agent.name}`}
            after={agent.loginSteps}
            checking={checking}
            onRecheck={onRecheck}
          />
        )
      )}
      {error && (
        <p role="alert" className="text-xs text-red-400">
          {error}
        </p>
      )}
    </div>
  );
}

function Finished({ health, onDone }: { health: HealthReport; onDone: () => void }) {
  const agent = health.agents.find((a) => a.kind === health.selectedAgent);
  return (
    <div className="space-y-4">
      <CheckCircleIcon className="h-10 w-10 text-emerald-400" />
      <h2 className="text-base font-semibold">Todo listo</h2>
      <p className="text-sm leading-relaxed text-zinc-300">
        Revisaras como <strong>{health.ghAccount}</strong> con <strong>{agent?.name}</strong>. Para empezar, abre un PR
        desde tu bandeja o pega su URL.
      </p>
      <p className="text-xs leading-relaxed text-zinc-500">
        Consejo: para que el agente vea el codigo completo y no solo el diff, vincula tu clon local del repositorio la
        primera vez que abras un PR.
      </p>
      <button
        type="button"
        onClick={onDone}
        className="rounded-lg bg-sky-600 px-4 py-2 text-sm font-medium text-white hover:bg-sky-500"
      >
        Empezar a revisar
      </button>
    </div>
  );
}
