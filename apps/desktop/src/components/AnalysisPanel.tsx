import { useEffect, useMemo, useRef, useState } from "react";
import type { FindingState } from "../bindings/FindingState";
import type { Scope } from "../bindings/Scope";
import type { Analysis } from "../bindings/Analysis";
import type { Block } from "../bindings/Block";
import type { Draft } from "../bindings/Draft";
import type { Evidence } from "../bindings/Evidence";
import type { Finding } from "../bindings/Finding";
import type { Selection } from "../bindings/Selection";
import type { Side } from "../bindings/Side";
import type { Snapshot } from "../bindings/Snapshot";
import {
  CATEGORY_LABEL,
  RISK_LABEL,
  RISK_TONE,
  blockLines,
} from "../lib/analysis";
import { analysisApi, analysisRuns, reviewApi, toAppError } from "../lib/api";
import { type Run, formatElapsed } from "../lib/analysisRun";
import { useAnalysisRun } from "../lib/useAnalysisRun";
import { carouselKey, findingProgress, stableOrder } from "../lib/carousel";
import { evidenceExcerpt } from "../lib/excerpt";
import { agentPrompt, findingComment, findingTitle } from "../lib/findingText";
import { CodeExcerpt } from "./CodeExcerpt";
import { type DiffMode, DiffView } from "./DiffView";

const SCOPE: Record<Scope, { label: string; tone: string }> = {
  necessary: { label: "necesario", tone: "text-emerald-300" },
  justified: { label: "justificado", tone: "text-sky-300" },
  doubtful: { label: "dudoso", tone: "text-amber-300" },
  noEvidence: { label: "sin evidencia", tone: "text-zinc-400" },
};

/** Estados que decide la persona; el agente siempre entrega hipotesis. */
const FINDING_STATES: { value: FindingState; label: string }[] = [
  { value: "hypothesis", label: "Pendiente" },
  { value: "staticallyVerified", label: "Verificado leyendo el codigo" },
  { value: "reproduced", label: "Reproducido" },
  { value: "discarded", label: "Descartado" },
];

const STATE_TONE: Record<FindingState, string> = {
  hypothesis: "border-zinc-500 bg-zinc-800 text-zinc-100",
  staticallyVerified: "border-emerald-600 bg-emerald-900/50 text-emerald-200",
  reproduced: "border-emerald-500 bg-emerald-800/60 text-emerald-100",
  discarded: "border-zinc-600 bg-zinc-900 text-zinc-400",
};

const DOT_TONE: Record<FindingState, string> = {
  hypothesis: "bg-zinc-600",
  staticallyVerified: "bg-emerald-500",
  reproduced: "bg-emerald-400",
  discarded: "bg-zinc-800 ring-1 ring-zinc-600",
};

const SEVERITY = { info: "Info", minor: "Menor", major: "Mayor", critical: "Critico" } as const;
const CONFIDENCE = { low: "baja", medium: "media", high: "alta" } as const;

export function RiskBadge({ block }: { block: Block }) {
  return (
    <span className={`shrink-0 rounded border px-1.5 text-[11px] ${RISK_TONE[block.risk]}`}>
      {RISK_LABEL[block.risk]}
    </span>
  );
}

/** Lista de bloques; el indice -1 es el resumen. */
export function BlockList({
  analysis,
  selected,
  onSelect,
  reviewed,
}: {
  analysis: Analysis;
  selected: number;
  onSelect: (index: number) => void;
  reviewed: Set<string>;
}) {
  return (
    <ul>
      <li>
        <button
          type="button"
          onClick={() => onSelect(-1)}
          aria-current={selected === -1 ? "true" : undefined}
          className={`w-full px-3 py-2 text-left text-xs font-medium hover:bg-zinc-900 ${selected === -1 ? "bg-zinc-900" : ""}`}
        >
          Resumen del PR
          <span className="ml-2 font-normal text-zinc-500">
            {analysis.blocks.filter((b) => reviewed.has(b.id)).length} de {analysis.blocks.length} revisados
          </span>
        </button>
      </li>
      {analysis.blocks.map((block, i) => (
        <li key={block.id}>
          <button
            type="button"
            onClick={() => onSelect(i)}
            aria-current={i === selected ? "true" : undefined}
            className={`flex w-full flex-col gap-1 px-3 py-2 text-left text-xs hover:bg-zinc-900 ${
              i === selected ? "bg-zinc-900" : ""
            } ${block.unclassified ? "italic" : ""}`}
          >
            <span className="flex w-full items-start gap-2">
              <span className="min-w-0 flex-1">{block.title}</span>
              <RiskBadge block={block} />
            </span>
            <span className="text-zinc-500">
              {CATEGORY_LABEL[block.category]} &middot; {block.fragmentIds.length} fragmentos &middot;{" "}
              {blockLines(analysis, block)} lineas
              {reviewed.has(block.id) && <span className="ml-2 text-emerald-400">Revisado</span>}
            </span>
          </button>
        </li>
      ))}
    </ul>
  );
}

/** Lanza el analisis con progreso y cancelacion. */
export function AnalyzeButton({ snapshotId, hasAnalysis }: { snapshotId: string; hasAnalysis: boolean }) {
  const run = useAnalysisRun(snapshotId);
  const running = run?.status === "running";
  const error = run?.status === "failed" ? run.error : null;

  return (
    <div className="space-y-2 px-3 py-3 text-xs">
      {running && run ? (
        <AnalysisProgressCard run={run} onCancel={() => analysisApi.cancel(snapshotId)} />
      ) : (
        <button
          type="button"
          onClick={() => analysisRuns.start(snapshotId)}
          className="w-full rounded-md bg-sky-600 px-3 py-1.5 font-medium text-white hover:bg-sky-500"
        >
          {hasAnalysis ? "Reanalizar con el agente" : "Analizar con el agente"}
        </button>
      )}
      {error && (
        <p role="alert" className="text-red-400">
          {error.code === "CANCELLED" ? "Analisis cancelado." : error.message}
        </p>
      )}
      {!hasAnalysis && !running && (
        <p className="text-zinc-500">
          El agente agrupa el diff en bloques con intencion y riesgo. Todo cambio queda en algun bloque, aunque sea
          "Sin clasificar".
        </p>
      )}
    </div>
  );
}

/** Progreso visible del analisis: etapa, tiempo, lotes y lo ultimo que hizo el agente. */
function AnalysisProgressCard({ run, onCancel }: { run: Run; onCancel: () => void }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  const p = run.progress;
  const stage = run.adopted
    ? "Analisis en curso"
    : p
      ? p.attempt > 1
        ? `Reintentando lote ${p.batch}`
        : p.batches > 1
          ? `Analizando lote ${p.batch} de ${p.batches}`
          : "El agente esta revisando el PR"
      : "Preparando la copia del PR";
  const done = p && p.batches > 1 ? ((p.batch - 1) / p.batches) * 100 : null;
  const ready = run.partial?.blocks.length ?? 0;

  return (
    <div role="status" className="space-y-2.5 rounded-lg border border-sky-900/60 bg-sky-950/20 p-3">
      <div className="flex items-center gap-2">
        <span className="relative flex h-2 w-2" aria-hidden="true">
          <span className="absolute inline-flex h-full w-full animate-ping rounded-full bg-sky-400 opacity-60" />
          <span className="relative inline-flex h-2 w-2 rounded-full bg-sky-400" />
        </span>
        <span className="min-w-0 flex-1 font-medium text-zinc-100">{stage}</span>
        <span className="tabular-nums text-zinc-400">{formatElapsed(now - run.startedAt)}</span>
      </div>
      <div className="relative h-1 overflow-hidden rounded-full bg-zinc-800">
        {done !== null && <div className="absolute inset-y-0 left-0 bg-sky-500 transition-all" style={{ width: `${done}%` }} />}
        <div className="analysis-indeterminate absolute inset-y-0 w-1/3 rounded-full bg-sky-400/70" />
      </div>
      {run.activities.length > 0 && (
        <ul className="space-y-0.5 font-mono text-[11px] text-zinc-500" aria-label="Actividad del agente">
          {run.activities.map((a, i) => (
            <li key={`${i}-${a}`} className={`truncate ${i === run.activities.length - 1 ? "text-zinc-300" : ""}`} title={a}>
              {a}
            </li>
          ))}
        </ul>
      )}
      <div className="flex items-center gap-2 text-[11px] text-zinc-500">
        <span className="min-w-0 flex-1">
          {ready > 0
            ? `${ready} ${ready === 1 ? "bloque listo" : "bloques listos"}; ya puedes revisarlos`
            : run.steps > 0
              ? `${run.steps} ${run.steps === 1 ? "lectura" : "lecturas"} del agente`
              : "Puede tardar unos minutos. Puedes seguir navegando el PR."}
        </span>
        <button type="button" onClick={onCancel} className="rounded border border-zinc-700 px-2 py-0.5 text-zinc-300 hover:bg-zinc-800">
          Cancelar
        </button>
      </div>
    </div>
  );
}

export function BlockView({
  analysis,
  block,
  snapshot,
  mode,
  contextAvailable,
  onEvidence,
  selection,
  onSelectLine,
  reviewed,
  onToggleReviewed,
  onCommented,
  drafts,
  onNextBlock,
  onPrevBlock,
  onSummary,
  index,
  onFocusFinding,
}: {
  analysis: Analysis;
  block: Block;
  snapshot: Snapshot;
  mode: DiffMode;
  contextAvailable: boolean;
  onEvidence: (evidence: Evidence) => void;
  selection: Selection | null;
  onSelectLine: (path: string, side: Side, line: number, extend: boolean) => void;
  reviewed: boolean;
  onToggleReviewed: () => void;
  /** Tras guardar un comentario desde el bloque; lo marca revisado. */
  onCommented: () => void;
  drafts: Draft[];
  /** Pasa al bloque siguiente; `null` en el ultimo. */
  onNextBlock: (() => void) | null;
  /** Vuelve al bloque anterior; `null` en el primero. */
  onPrevBlock: (() => void) | null;
  /** Vuelve al resumen del PR. */
  onSummary: () => void;
  /** Posicion del bloque en el analisis, desde 0. */
  index: number;
  /** Hallazgo visible en el carrusel; null si no hay ninguno. */
  onFocusFinding?: (finding: Finding | null) => void;
}) {
  const byId = new Map(analysis.fragments.map((f) => [f.id, f]));
  const total = analysis.blocks.length;
  const next = analysis.blocks[index + 1];
  const [states, setStates] = useState<Record<string, FindingState>>({});
  const [stateError, setStateError] = useState<string | null>(null);
  const hasPointers = block.findings.length > 0 || block.evidence.length > 0;
  const [showDiff, setShowDiff] = useState(!hasPointers);

  useEffect(() => {
    analysisApi
      .findingStates(snapshot.id)
      .then((all) => setStates(Object.fromEntries(all.map((r) => [r.findingId, r.state]))))
      .catch(() => setStates({}));
  }, [snapshot.id, analysis.createdAt]);

  const setFinding = async (findingId: string, state: FindingState) => {
    setStateError(null);
    try {
      await analysisApi.setFindingState(snapshot.id, findingId, state);
      setStates((s) => ({ ...s, [findingId]: state }));
    } catch (e) {
      setStateError(toAppError(e).message);
    }
  };

  const marks = [...block.findings.flatMap((f) => f.evidence), ...block.evidence];
  const excerptProps = {
    snapshotId: snapshot.id,
    files: snapshot.files,
    drafts,
    onDraftsChanged: onCommented,
    onOpenInDiff: onEvidence,
  };

  return (
    <div className="mx-auto reading max-w-5xl space-y-6 p-5 text-sm">
      <nav aria-label="Navegacion entre bloques" className="flex items-center gap-2 text-xs text-zinc-400">
        <button type="button" onClick={onSummary} className="rounded-md px-2 py-1 hover:bg-zinc-800 hover:text-zinc-200">
          ← Resumen del PR
        </button>
        <span className="ml-auto tabular-nums">
          Bloque {index + 1} de {total}
        </span>
        <div className="flex overflow-hidden rounded-md border border-zinc-700">
          <button
            type="button"
            onClick={onPrevBlock ?? undefined}
            disabled={!onPrevBlock}
            title="Bloque anterior (K)"
            className="px-2.5 py-1 hover:bg-zinc-800 hover:text-zinc-200 disabled:opacity-30"
          >
            ← Anterior
          </button>
          <button
            type="button"
            onClick={onNextBlock ?? undefined}
            disabled={!onNextBlock}
            title="Bloque siguiente (J)"
            className="border-l border-zinc-700 px-2.5 py-1 hover:bg-zinc-800 hover:text-zinc-200 disabled:opacity-30"
          >
            Siguiente →
          </button>
        </div>
      </nav>
      <header className="space-y-2">
        <div className="flex items-start gap-3">
          <h2 className="min-w-0 flex-1 text-lg font-semibold leading-snug">{block.title}</h2>
          <RiskBadge block={block} />
          <button
            type="button"
            onClick={onToggleReviewed}
            aria-pressed={reviewed}
            title="Revisado significa inspeccionado por ti, no que el cambio sea correcto. Se marca solo al comentar en el bloque."
            className={`shrink-0 rounded border px-2 py-0.5 text-xs ${
              reviewed ? "border-emerald-700 text-emerald-300" : "border-zinc-700 text-zinc-300 hover:bg-zinc-800"
            }`}
          >
            {reviewed ? "Revisado" : "Marcar como revisado"}
          </button>
        </div>
        <p className="text-zinc-300">{block.intent}</p>
        <div className="flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-zinc-500">
          <span>{CATEGORY_LABEL[block.category]}</span>
          <span>
            {block.fragmentIds.length} fragmentos &middot; {blockLines(analysis, block)} lineas
          </span>
          {block.scope && (
            <span title={block.scopeReason || undefined} className={SCOPE[block.scope].tone}>
              Alcance: {SCOPE[block.scope].label}
            </span>
          )}
        </div>
        {(block.scopeReason || block.riskReasons.length > 0) && (
          <details className="text-xs text-zinc-400">
            <summary className="cursor-pointer text-zinc-500 hover:text-zinc-300">Por que este alcance y riesgo</summary>
            {block.scopeReason && <p className="mt-1">{block.scopeReason}</p>}
            {block.riskReasons.length > 0 && (
              <ul className="mt-1 list-disc pl-5">
                {block.riskReasons.map((r, i) => (
                  <li key={i}>{r}</li>
                ))}
              </ul>
            )}
          </details>
        )}
      </header>

      {block.findings.length > 0 && (
        <FindingCarousel
          key={block.id}
          findings={block.findings}
          states={states}
          onState={setFinding}
          stateError={stateError}
          category={CATEGORY_LABEL[block.category]}
          onNextBlock={onNextBlock}
          onFocus={onFocusFinding}
          {...excerptProps}
        />
      )}

      {block.questions.length > 0 && (
        <section aria-labelledby="questions-title" className="space-y-2">
          <h3 id="questions-title" className="text-xs font-medium uppercase tracking-wide text-zinc-500">
            Preguntas para el autor
          </h3>
          {block.questions.map((q, i) => (
            <QuestionRow
              key={i}
              question={q}
              snapshotId={snapshot.id}
              selection={selection}
              onDraftsChanged={onCommented}
            />
          ))}
        </section>
      )}

      {block.evidence.length > 0 && (
        <details open={block.findings.length === 0} className="space-y-3">
          <summary className="cursor-pointer text-xs font-medium uppercase tracking-wide text-zinc-500 hover:text-zinc-300">
            Otras lineas que el agente sugiere mirar ({block.evidence.length})
          </summary>
          <div className="mt-3 space-y-3">
            {block.evidence.map((e, i) => (
              <CodeExcerpt key={i} evidence={e} suggestion="" {...excerptProps} />
            ))}
          </div>
        </details>
      )}

      <section aria-labelledby="diff-title" className="space-y-2">
        <div className="flex items-center gap-2">
          <h3 id="diff-title" className="text-xs font-medium uppercase tracking-wide text-zinc-500">
            Cambios del bloque
          </h3>
          <span className="text-xs text-zinc-600">
            {block.fragmentIds.length} fragmentos &middot; {blockLines(analysis, block)} lineas
          </span>
          <button
            type="button"
            onClick={() => setShowDiff((v) => !v)}
            aria-expanded={showDiff}
            className="ml-auto rounded border border-zinc-700 px-2 py-0.5 text-xs text-zinc-300 hover:bg-zinc-800"
          >
            {showDiff ? "Ocultar diff completo" : "Ver diff completo"}
          </button>
        </div>
        {showDiff && (
          <div className="overflow-hidden rounded-md border border-zinc-800">
            {block.fragmentIds.map((id) => {
              const fragment = byId.get(id);
              if (!fragment) return null;
              const file = snapshot.files[fragment.fileIndex];
              if (!file) return null;
              const scoped = {
                ...file,
                hunks: fragment.hunkIndex === null ? [] : [file.hunks[fragment.hunkIndex]].filter(Boolean),
              };
              return (
                <div key={id} className="border-b border-zinc-900 last:border-b-0">
                  <DiffView
                    file={scoped}
                    fileIndex={fragment.fileIndex}
                    snapshotId={snapshot.id}
                    statusLabel={`Fragmento ${id}`}
                    mode={mode}
                    contextAvailable={contextAvailable}
                    selection={selection}
                    onSelectLine={onSelectLine}
                    onCommented={onCommented}
                    marks={marks}
                  />
                </div>
              );
            })}
          </div>
        )}
        {showDiff && (
          <p className="text-xs text-zinc-500">
            Las lineas que citan los hallazgos aparecen resaltadas. Selecciona codigo para comentarlo ahi mismo, o haz
            clic en un numero de linea (Shift para un rango) para comentar o preguntar en el chat sobre esa seleccion.
          </p>
        )}
      </section>

      <footer className="flex items-center gap-3 border-t border-zinc-800 pt-4">
        {onPrevBlock && (
          <button
            type="button"
            onClick={onPrevBlock}
            className="rounded-lg px-3 py-2 text-xs text-zinc-400 hover:bg-zinc-800 hover:text-zinc-200"
          >
            ← Anterior
          </button>
        )}
        {next && onNextBlock ? (
          <button
            type="button"
            onClick={onNextBlock}
            className="ml-auto flex min-w-0 max-w-md items-center gap-3 rounded-xl border border-zinc-800 bg-zinc-900/50 px-4 py-2.5 text-left hover:border-zinc-700 hover:bg-zinc-900"
          >
            <span className="min-w-0">
              <span className="block text-[11px] uppercase tracking-wide text-zinc-500">Siguiente bloque</span>
              <span className="block truncate text-sm text-zinc-100">{next.title}</span>
            </span>
            <span className="text-zinc-400" aria-hidden="true">
              →
            </span>
          </button>
        ) : (
          <button
            type="button"
            onClick={onSummary}
            className="ml-auto rounded-lg border border-zinc-700 px-3 py-2 text-xs text-zinc-300 hover:bg-zinc-800"
          >
            Era el ultimo bloque. Volver al resumen
          </button>
        )}
      </footer>
    </div>
  );
}

const SEVERITY_TONE = {
  critical: "border-l-red-500 bg-red-500/10 text-red-300",
  major: "border-l-orange-500 bg-orange-500/10 text-orange-300",
  minor: "border-l-amber-400 bg-amber-400/10 text-amber-300",
  info: "border-l-sky-500 bg-sky-500/10 text-sky-300",
} as const;

/** Seccion plegada, cerrada por defecto, para que la tarjeta se lea de un vistazo. */
function Fold({ label, tone = "text-zinc-200", children }: { label: string; tone?: string; children: React.ReactNode }) {
  return (
    <details className="group rounded-md border border-zinc-800 bg-zinc-900/40 open:bg-zinc-900/70">
      <summary className={`flex cursor-pointer list-none items-center gap-2 px-3 py-2 text-sm font-medium ${tone} hover:bg-zinc-800/50`}>
        <span className="text-zinc-500 transition-transform group-open:rotate-90">&rsaquo;</span>
        {label}
      </summary>
      <div className="px-3 pb-3 pl-7 text-sm leading-relaxed text-zinc-300">{children}</div>
    </details>
  );
}

function FindingCarousel({
  findings,
  states,
  onState,
  stateError,
  category,
  onNextBlock,
  onFocus,
  ...excerptProps
}: {
  /** Avisa el hallazgo visible, para que el chat responda sobre el. */
  onFocus?: (finding: Finding | null) => void;
  findings: Finding[];
  states: Record<string, FindingState>;
  onState: (id: string, s: FindingState) => void;
  stateError: string | null;
  category: string;
  onNextBlock: (() => void) | null;
  snapshotId: string;
  files: Snapshot["files"];
  drafts: Draft[];
  onDraftsChanged: () => void;
  onOpenInDiff: (e: Evidence) => void;
}) {
  const ordered = useMemo(() => stableOrder(findings), [findings]);
  const [index, setIndex] = useState(0);
  const top = useRef<HTMLElement>(null);
  const current = ordered[Math.min(index, ordered.length - 1)];
  const progress = findingProgress(ordered, states);
  const last = index >= ordered.length - 1;

  useEffect(() => {
    onFocus?.(current ?? null);
  }, [current?.id]);
  useEffect(() => () => onFocus?.(null), []);

  const go = (target: number | "nextBlock" | null) => {
    if (target === null) return;
    if (target === "nextBlock") {
      onNextBlock?.();
      return;
    }
    setIndex(target);
    top.current?.scrollIntoView({ block: "start" });
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const el = event.target as HTMLElement | null;
      if (el?.closest("input, textarea, select, [contenteditable='true']")) return;
      if (event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return;
      const target = carouselKey(event.key, index, ordered.length);
      if (target === null || (target === "nextBlock" && !onNextBlock)) return;
      event.preventDefault();
      go(target);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const arrow =
    "sticky top-3 flex h-10 w-10 shrink-0 items-center justify-center self-start rounded-full border border-zinc-700 bg-zinc-900 text-lg text-zinc-300 hover:bg-zinc-800 hover:text-white disabled:opacity-30 disabled:hover:bg-zinc-900";

  return (
    <section ref={top} aria-labelledby="findings-title" className="scroll-mt-3 space-y-3">
      <div className="flex items-center gap-3">
        <h3 id="findings-title" className="text-xs font-medium uppercase tracking-wide text-zinc-500">
          Hallazgo {index + 1} de {ordered.length}
        </h3>
        <div className="flex items-center gap-1.5" role="tablist" aria-label="Hallazgos">
          {ordered.map((f, i) => (
            <button
              key={f.id || i}
              type="button"
              role="tab"
              aria-selected={i === index}
              aria-label={`Hallazgo ${i + 1}: ${findingTitle(f)}`}
              title={findingTitle(f)}
              onClick={() => go(i)}
              className={`h-2.5 w-2.5 rounded-full ${DOT_TONE[states[f.id] ?? "hypothesis"]} ${
                i === index ? "outline outline-2 outline-offset-2 outline-sky-500" : ""
              }`}
            />
          ))}
        </div>
        <span className="ml-auto text-xs text-zinc-500">
          {progress.done} de {progress.total} atendidos
        </span>
      </div>
      {stateError && (
        <p role="alert" className="text-xs text-red-400">
          {stateError}
        </p>
      )}
      <div className="flex gap-3">
        <button type="button" aria-label="Hallazgo anterior" disabled={index === 0} onClick={() => go(index - 1)} className={arrow}>
          &lsaquo;
        </button>
        <div className="min-w-0 flex-1">
          <FindingCard
            key={current.id || index}
            finding={current}
            state={states[current.id] ?? "hypothesis"}
            onState={(s) => onState(current.id, s)}
            category={category}
            {...excerptProps}
          />
        </div>
        <button
          type="button"
          aria-label={last ? "Siguiente bloque" : "Hallazgo siguiente"}
          title={last ? (onNextBlock ? "Siguiente bloque" : "Es el ultimo hallazgo del PR") : undefined}
          disabled={last && !onNextBlock}
          onClick={() => go(last ? "nextBlock" : index + 1)}
          className={arrow}
        >
          &rsaquo;
        </button>
      </div>
      <div className="flex items-center justify-between text-xs text-zinc-500">
        <span>Flechas izquierda y derecha del teclado para moverte.</span>
        {last && onNextBlock && (
          <button type="button" onClick={onNextBlock} className="rounded bg-sky-700 px-2.5 py-1 font-medium text-white hover:bg-sky-600">
            Siguiente bloque
          </button>
        )}
        {!last && (
          <button
            type="button"
            onClick={() => go(index + 1)}
            className="rounded border border-zinc-700 px-2.5 py-1 text-zinc-300 hover:bg-zinc-800"
          >
            Siguiente hallazgo
          </button>
        )}
      </div>
    </section>
  );
}

function FindingCard({
  finding,
  state,
  onState,
  category,
  ...excerptProps
}: {
  finding: Finding;
  state: FindingState;
  onState: (s: FindingState) => void;
  category: string;
  snapshotId: string;
  files: Snapshot["files"];
  drafts: Draft[];
  onDraftsChanged: () => void;
  onOpenInDiff: (e: Evidence) => void;
}) {
  const discarded = state === "discarded";
  const [copied, setCopied] = useState<string | null>(null);
  const tone = SEVERITY_TONE[finding.severity];
  const hasTitle = finding.title.trim().length > 0;
  const [first, ...rest] = finding.evidence;

  const copyPrompt = async () => {
    const first = finding.evidence[0] ?? null;
    const code = first
      ? evidenceExcerpt(excerptProps.files, first)
          .lines.filter((l) => l.highlighted)
          .map((l) => l.line.content)
      : [];
    try {
      await navigator.clipboard.writeText(agentPrompt(finding, first, code));
      setCopied("Prompt copiado");
    } catch {
      setCopied("No se pudo copiar");
    }
    setTimeout(() => setCopied(null), 2000);
  };

  return (
    <article className={`rounded-lg border border-zinc-800 border-l-4 bg-zinc-950 ${tone.split(" ")[0]}`}>
      <header className="flex items-start gap-3 px-4 pt-3">
        <span className={`mt-0.5 shrink-0 rounded px-1.5 text-[11px] font-medium ${tone.split(" ").slice(1).join(" ")}`}>
          {SEVERITY[finding.severity]}
        </span>
        <div className="min-w-0 flex-1">
          <h4 className={`text-[17px] font-semibold leading-snug tracking-tight ${discarded ? "text-zinc-500 line-through" : "text-white"}`}>
            {findingTitle(finding)}
          </h4>
          <p className="mt-0.5 text-[11px] text-zinc-500">
            Confianza {CONFIDENCE[finding.confidence]} &middot; Severidad {SEVERITY[finding.severity].toLowerCase()}{" "}
            &middot; {category}
          </p>
        </div>
      </header>
      {finding.id && (
        <div role="group" aria-label="Estado del hallazgo" className="mx-4 mt-3 flex flex-wrap gap-1 text-xs">
          {FINDING_STATES.map((s) => (
            <button
              key={s.value}
              type="button"
              aria-pressed={state === s.value}
              onClick={() => onState(s.value)}
              className={`rounded-full border px-2.5 py-0.5 ${
                state === s.value ? STATE_TONE[s.value] : "border-zinc-700 text-zinc-400 hover:bg-zinc-800"
              }`}
            >
              {s.label}
            </button>
          ))}
        </div>
      )}
      {(
        <div className="space-y-3 px-4 pb-4 pt-3">
          {first ? (
            <CodeExcerpt evidence={first} suggestion={findingComment(finding)} {...excerptProps} />
          ) : (
            <p className="text-sm text-zinc-500">El agente no cito lineas para este hallazgo.</p>
          )}
          {rest.length > 0 && (
            <details className="group">
              <summary className="cursor-pointer text-xs text-zinc-400 hover:text-zinc-200">
                {rest.length === 1 ? "Ver otra parte del codigo relacionada" : `Ver ${rest.length} partes mas del codigo relacionadas`}
              </summary>
              <div className="mt-2 space-y-3">
                {rest.map((e, i) => (
                  <CodeExcerpt key={i} evidence={e} suggestion={findingComment(finding)} {...excerptProps} />
                ))}
              </div>
            </details>
          )}
          {hasTitle && finding.hypothesis.trim() && (
            <Fold label="Por que es un problema">
              <p>{finding.hypothesis}</p>
              {finding.impact.trim() && (
                <p className="mt-2 text-zinc-400">
                  <span className="font-medium text-zinc-300">Impacto: </span>
                  {finding.impact}
                </p>
              )}
            </Fold>
          )}
          {!hasTitle && finding.impact.trim() && (
            <Fold label="Impacto">
              <p>{finding.impact}</p>
            </Fold>
          )}
          {finding.suggestion.trim() && (
            <Fold label="Que propone" tone="text-emerald-300">
              <p>{finding.suggestion}</p>
            </Fold>
          )}
          <div className="flex items-center gap-3 text-xs">
            <button type="button" onClick={copyPrompt} className="text-zinc-400 hover:text-zinc-200" title="Instrucciones para que otro agente verifique y corrija el hallazgo">
              Copiar prompt para agente
            </button>
            {copied && <span className="text-zinc-500">{copied}</span>}
          </div>
        </div>
      )}
    </article>
  );
}

function QuestionRow({
  question,
  snapshotId,
  selection,
  onDraftsChanged,
}: {
  question: string;
  snapshotId: string;
  selection: Selection | null;
  onDraftsChanged: () => void;
}) {
  const [open, setOpen] = useState(false);
  const [body, setBody] = useState(question);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const target = selection
    ? `${selection.path}:${selection.startLine}${selection.endLine !== selection.startLine ? `-${selection.endLine}` : ""}`
    : null;

  const save = async () => {
    setError(null);
    try {
      await reviewApi.createDraft(
        snapshotId,
        selection
          ? {
              path: selection.path,
              side: selection.side,
              line: selection.endLine,
              startLine: selection.startLine < selection.endLine ? selection.startLine : null,
              body,
            }
          : { path: null, side: "RIGHT", line: null, startLine: null, body },
      );
      setOpen(false);
      setSaved(true);
      onDraftsChanged();
    } catch (e) {
      setError(toAppError(e).message);
    }
  };

  return (
    <div className="rounded-md border border-zinc-800 px-3 py-2 text-xs">
      <div className="flex items-start gap-3">
        <p className="min-w-0 flex-1 text-zinc-200">{question}</p>
        {saved && <span className="shrink-0 text-emerald-400">En borradores</span>}
        {!open && (
          <button
            type="button"
            onClick={() => {
              setBody(question);
              setOpen(true);
            }}
            className="shrink-0 text-sky-300 hover:text-sky-200"
          >
            Preguntar al autor
          </button>
        )}
      </div>
      {open && (
        <div className="mt-2 space-y-1.5">
          <textarea
            aria-label="Pregunta"
            rows={3}
            value={body}
            onChange={(e) => setBody(e.target.value)}
            className="w-full rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-xs text-zinc-100"
          />
          <div className="flex items-center gap-2">
            <span className="min-w-0 truncate text-zinc-500">
              {target ? `En ${target} (tu seleccion)` : "Comentario general. Selecciona lineas en el diff para anclarla."}
            </span>
            <button type="button" onClick={() => setOpen(false)} className="ml-auto shrink-0 text-zinc-400 hover:text-zinc-200">
              Cancelar
            </button>
            <button
              type="button"
              onClick={save}
              disabled={!body.trim()}
              className="shrink-0 whitespace-nowrap rounded bg-sky-600 px-2 py-0.5 font-medium text-white hover:bg-sky-500 disabled:opacity-50"
            >
              Guardar borrador
            </button>
          </div>
          {error && (
            <p role="alert" className="text-red-400">
              {error}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
