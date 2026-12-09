import { useEffect, useState } from "react";
import type { FindingState } from "../bindings/FindingState";
import type { Scope } from "../bindings/Scope";
import type { Analysis } from "../bindings/Analysis";
import type { AnalysisProgress } from "../bindings/AnalysisProgress";
import type { AppError } from "../bindings/AppError";
import type { Block } from "../bindings/Block";
import type { Evidence } from "../bindings/Evidence";
import type { Selection } from "../bindings/Selection";
import type { Side } from "../bindings/Side";
import type { Snapshot } from "../bindings/Snapshot";
import {
  CATEGORY_LABEL,
  RISK_LABEL,
  RISK_TONE,
  blockLines,
  categoryDistribution,
  riskCounts,
} from "../lib/analysis";
import { analysisApi, analyzeSnapshot, toAppError } from "../lib/api";
import { type DiffMode, DiffView } from "./DiffView";

const SCOPE: Record<Scope, { label: string; tone: string }> = {
  necessary: { label: "necesario", tone: "text-emerald-300" },
  justified: { label: "justificado", tone: "text-sky-300" },
  doubtful: { label: "dudoso", tone: "text-amber-300" },
  noEvidence: { label: "sin evidencia", tone: "text-zinc-400" },
};

/** Estados que decide la persona; el agente siempre entrega hipotesis. */
const FINDING_STATES: { value: FindingState; label: string }[] = [
  { value: "hypothesis", label: "Hipotesis" },
  { value: "staticallyVerified", label: "Verificado leyendo el codigo" },
  { value: "reproduced", label: "Reproducido" },
  { value: "discarded", label: "Descartado" },
];

const EVIDENCE_KIND = { observation: "Observacion", inference: "Inferencia", hypothesis: "Hipotesis" } as const;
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
export function AnalyzeButton({
  snapshotId,
  hasAnalysis,
  onDone,
}: {
  snapshotId: string;
  hasAnalysis: boolean;
  onDone: (analysis: Analysis) => void;
}) {
  const [progress, setProgress] = useState<AnalysisProgress | null>(null);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<AppError | null>(null);

  const start = async () => {
    setRunning(true);
    setError(null);
    setProgress(null);
    try {
      onDone(await analyzeSnapshot(snapshotId, setProgress));
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setRunning(false);
    }
  };

  return (
    <div className="space-y-2 px-3 py-3 text-xs">
      {running ? (
        <div className="flex items-center gap-2">
          <span role="status" className="min-w-0 flex-1 text-zinc-300">
            {progress?.message ?? "Preparando la vista del agente..."}
          </span>
          <button
            type="button"
            onClick={() => analysisApi.cancel(snapshotId)}
            className="rounded border border-zinc-700 px-2 py-1 hover:bg-zinc-800"
          >
            Cancelar
          </button>
        </div>
      ) : (
        <button
          type="button"
          onClick={start}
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

export function AnalysisSummary({ analysis, snapshot }: { analysis: Analysis; snapshot: Snapshot }) {
  const coverage = analysis.coverage.totalLines
    ? Math.round((analysis.coverage.coveredLines / analysis.coverage.totalLines) * 100)
    : 100;
  const risks = riskCounts(analysis);
  return (
    <div className="max-w-4xl space-y-6 p-6 text-sm">
      <section>
        <h2 className="mb-1 text-xs font-medium uppercase tracking-wide text-zinc-500">Intencion declarada por el autor</h2>
        <p className="whitespace-pre-wrap text-zinc-300">{snapshot.meta.body.trim() || "El PR no tiene descripcion."}</p>
      </section>
      <section>
        <h2 className="mb-1 text-xs font-medium uppercase tracking-wide text-zinc-500">Intenciones inferidas por el agente</h2>
        <ul className="list-disc space-y-1 pl-5 text-zinc-300">
          {analysis.blocks
            .filter((b) => !b.unclassified)
            .map((b) => (
              <li key={b.id}>
                <span className="font-medium">{b.title}:</span> {b.intent}
              </li>
            ))}
        </ul>
      </section>
      <section className="grid gap-4 sm:grid-cols-3">
        <div>
          <h2 className="mb-1 text-xs font-medium uppercase tracking-wide text-zinc-500">Cobertura</h2>
          <p>
            {coverage}% de {analysis.coverage.totalLines} lineas
            {analysis.coverage.unclassifiedLines > 0 && (
              <span className="block text-amber-300">{analysis.coverage.unclassifiedLines} lineas sin clasificar</span>
            )}
          </p>
        </div>
        <div>
          <h2 className="mb-1 text-xs font-medium uppercase tracking-wide text-zinc-500">Riesgo por bloque</h2>
          <p>
            Alto {risks.high} &middot; Medio {risks.medium} &middot; Bajo {risks.low} &middot; Desconocido{" "}
            {risks.unknown}
          </p>
        </div>
        <div>
          <h2 className="mb-1 text-xs font-medium uppercase tracking-wide text-zinc-500">Categorias</h2>
          <ul>
            {categoryDistribution(analysis).map((d) => (
              <li key={d.category}>
                {CATEGORY_LABEL[d.category]}: {d.lines} lineas ({d.blocks})
              </li>
            ))}
          </ul>
        </div>
      </section>
      {analysis.warnings.length > 0 && (
        <section>
          <h2 className="mb-1 text-xs font-medium uppercase tracking-wide text-zinc-500">Avisos</h2>
          <ul className="list-disc space-y-1 pl-5 text-amber-300">
            {analysis.warnings.map((w, i) => (
              <li key={i}>{w}</li>
            ))}
          </ul>
        </section>
      )}
      <p className="text-xs text-zinc-500">
        Analisis de {analysis.adapter} ({analysis.promptVersion}), {new Date(analysis.createdAt).toLocaleString()}.
        La confianza del agente es cualitativa, no una probabilidad.
      </p>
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
}) {
  const byId = new Map(analysis.fragments.map((f) => [f.id, f]));
  const [states, setStates] = useState<Record<string, FindingState>>({});
  const [stateError, setStateError] = useState<string | null>(null);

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

  return (
    <div>
      <section className="space-y-3 border-b border-zinc-800 p-4 text-sm">
        <div className="flex items-start gap-3">
          <h2 className="min-w-0 flex-1 text-base font-semibold">{block.title}</h2>
          <RiskBadge block={block} />
          <button
            type="button"
            onClick={onToggleReviewed}
            aria-pressed={reviewed}
            title="Revisado significa inspeccionado por ti, no que el cambio sea correcto."
            className={`shrink-0 rounded border px-2 py-0.5 text-xs ${
              reviewed ? "border-emerald-700 text-emerald-300" : "border-zinc-700 text-zinc-300 hover:bg-zinc-800"
            }`}
          >
            {reviewed ? "Revisado" : "Marcar como revisado"}
          </button>
        </div>
        <p className="text-zinc-300">{block.intent}</p>
        <p className="text-xs text-zinc-500">{CATEGORY_LABEL[block.category]}</p>
        {block.scope && (
          <p className="text-xs">
            <span className={SCOPE[block.scope].tone}>Alcance: {SCOPE[block.scope].label}</span>
            {block.scopeReason && <span className="text-zinc-400"> &middot; {block.scopeReason}</span>}
          </p>
        )}
        {block.riskReasons.length > 0 && (
          <ul className="list-disc pl-5 text-xs text-zinc-400">
            {block.riskReasons.map((r, i) => (
              <li key={i}>{r}</li>
            ))}
          </ul>
        )}
        {block.findings.length > 0 && (
          <div>
            <h3 className="mb-1 text-xs font-medium uppercase tracking-wide text-zinc-500">Hallazgos por verificar</h3>
            {stateError && (
              <p role="alert" className="mb-1 text-xs text-red-400">
                {stateError}
              </p>
            )}
            <ul className="space-y-2">
              {block.findings.map((f, i) => (
                <li
                  key={f.id || i}
                  className={`rounded border border-zinc-800 p-2 text-xs ${states[f.id] === "discarded" ? "opacity-50" : ""}`}
                >
                  <div className="font-medium">
                    {SEVERITY[f.severity]}: {f.hypothesis}
                  </div>
                  <div className="text-zinc-400">Impacto: {f.impact}</div>
                  <div className="flex items-center gap-2 text-zinc-500">
                    <span>Confianza {CONFIDENCE[f.confidence]}</span>
                    {f.id && (
                      <label className="ml-auto flex items-center gap-1">
                        Estado
                        <select
                          value={states[f.id] ?? "hypothesis"}
                          onChange={(e) => setFinding(f.id, e.target.value as FindingState)}
                          className="rounded border border-zinc-700 bg-zinc-900 px-1 text-zinc-200"
                        >
                          {FINDING_STATES.map((s) => (
                            <option key={s.value} value={s.value}>
                              {s.label}
                            </option>
                          ))}
                        </select>
                      </label>
                    )}
                  </div>
                  <EvidenceLinks evidence={f.evidence} onEvidence={onEvidence} />
                </li>
              ))}
            </ul>
          </div>
        )}
        {block.questions.length > 0 && (
          <div>
            <h3 className="mb-1 text-xs font-medium uppercase tracking-wide text-zinc-500">Preguntas para el autor</h3>
            <ul className="list-disc pl-5 text-xs text-zinc-300">
              {block.questions.map((q, i) => (
                <li key={i}>{q}</li>
              ))}
            </ul>
          </div>
        )}
        <EvidenceLinks evidence={block.evidence} onEvidence={onEvidence} />
      </section>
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
          <div key={id} className="border-b border-zinc-900">
            <DiffView
              file={scoped}
              fileIndex={fragment.fileIndex}
              snapshotId={snapshot.id}
              statusLabel={`Fragmento ${id}`}
              mode={mode}
              contextAvailable={contextAvailable}
              selection={selection}
              onSelectLine={onSelectLine}
            />
          </div>
        );
      })}
    </div>
  );
}

function EvidenceLinks({ evidence, onEvidence }: { evidence: Evidence[]; onEvidence: (e: Evidence) => void }) {
  if (evidence.length === 0) return null;
  return (
    <ul className="mt-1 space-y-0.5 text-xs">
      {evidence.map((e, i) => (
        <li key={i}>
          <button type="button" onClick={() => onEvidence(e)} className="text-left text-sky-300 hover:underline">
            {EVIDENCE_KIND[e.kind]}: <span className="font-mono">{e.path}:{e.startLine}-{e.endLine}</span>
          </button>{" "}
          <span className="text-zinc-400">{e.note}</span>
        </li>
      ))}
    </ul>
  );
}
