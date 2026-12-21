import { blockToMarkAfterComment } from "../lib/autoReview";
import { open } from "@tauri-apps/plugin-dialog";
import { openUrl } from "@tauri-apps/plugin-opener";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Analysis } from "../bindings/Analysis";
import type { Finding } from "../bindings/Finding";
import type { Draft } from "../bindings/Draft";
import type { AppError } from "../bindings/AppError";
import type { Evidence } from "../bindings/Evidence";
import type { Reference } from "../bindings/Reference";
import type { Selection } from "../bindings/Selection";
import type { Side } from "../bindings/Side";
import type { FileChange } from "../bindings/FileChange";
import type { FileStatus } from "../bindings/FileStatus";
import type { Snapshot } from "../bindings/Snapshot";
import type { WorkspaceStatus } from "../bindings/WorkspaceStatus";
import { analysisApi, analysisRuns, api, deltaApi, reviewApi, toAppError } from "../lib/api";
import { AnalyzeButton, BlockList, BlockView } from "./AnalysisPanel";
import { useAnalysisRun } from "../lib/useAnalysisRun";
import { PrSummary } from "./PrSummary";
import { AccountPicker } from "./AccountPicker";
import { ChatPanel } from "./ChatPanel";
import { ThreadsPanel } from "./ThreadsPanel";
import { StackBadge } from "./StackBadge";
import { type CodeTarget, CodeViewer } from "./CodeViewer";
import { loadState, saveState } from "../lib/workspaceState";
import { DeltaPanel } from "./DeltaPanel";
import { DraftsPanel, ReviewDialog } from "./ReviewPanel";
import { type DiffMode, DiffView } from "./DiffView";

type Props = {
  snapshot: Snapshot;
  onSnapshot: (snapshot: Snapshot) => void;
  onClose: () => void;
  /** Siguiente PR por revisar de la bandeja; `open` devuelve un error o null. */
  next: { label: string; open: () => Promise<string | null> } | null;
};

const STATUS_LABEL: Record<FileStatus, string> = {
  added: "Nuevo",
  deleted: "Eliminado",
  modified: "Modificado",
  renamed: "Renombrado",
  copied: "Copiado",
};

const STATUS_TONE: Record<FileStatus, string> = {
  added: "text-emerald-400",
  deleted: "text-red-400",
  modified: "text-sky-400",
  renamed: "text-violet-400",
  copied: "text-violet-400",
};

export function displayPath(file: FileChange): string {
  return file.newPath ?? file.oldPath ?? "";
}

export function Workspace({ snapshot, onSnapshot, onClose, next }: Props) {
  const [goingNext, setGoingNext] = useState(false);
  const [nextError, setNextError] = useState<string | null>(null);
  const goNext = async () => {
    if (!next) return;
    setGoingNext(true);
    setNextError(null);
    const error = await next.open();
    // Si abrio, este componente se desmonta; si fallo, se muestra el motivo.
    if (error) {
      setNextError(error);
      setGoingNext(false);
    }
  };
  const { meta, pr, files } = snapshot;
  const [selected, setSelected] = useState(0);
  const [mode, setMode] = useState<DiffMode>("unified");
  const [status, setStatus] = useState<WorkspaceStatus | null>(null);
  const [tab, setTab] = useState<"blocks" | "files" | "delta">("blocks");
  const [refreshing, setRefreshing] = useState(false);
  const [refreshNote, setRefreshNote] = useState<string | null>(null);
  const [savedAnalysis, setAnalysis] = useState<Analysis | null>(null);
  const run = useAnalysisRun(snapshot.id);
  const analyzing = run?.status === "running";
  // Mientras no hay analisis guardado, se muestran los bloques de los lotes ya terminados.
  const analysis = savedAnalysis ?? (analyzing ? (run?.partial ?? null) : null);
  const [selectedBlock, setSelectedBlock] = useState(-1);
  const [focusFinding, setFocusFinding] = useState<Finding | null>(null);
  const file = files[selected];
  const block = analysis && selectedBlock >= 0 ? analysis.blocks[selectedBlock] : undefined;

  const [selection, setSelection] = useState<Selection | null>(null);
  const [aside, setAside] = useState<"chat" | "drafts" | "threads">("chat");
  const [asideOpen, setAsideOpen] = useState(() => localStorage.getItem("workspace.asideOpen") !== "false");
  const toggleAside = (open: boolean) => {
    setAsideOpen(open);
    localStorage.setItem("workspace.asideOpen", String(open));
  };
  const openAside = (t: "chat" | "drafts" | "threads") => {
    setAside(t);
    toggleAside(true);
  };
  const mainRef = useRef<HTMLElement>(null);
  // Snapshot cuyo estado ya se restauro; hasta entonces no se guarda nada encima.
  const restoredFor = useRef<string | null>(null);

  useEffect(() => {
    const saved = loadState(localStorage, snapshot.id);
    restoredFor.current = null;
    setAnalysis(null);
    setSelectedBlock(-1);
    if (saved) {
      setTab(saved.tab);
      setAside(saved.aside);
      setSelection(saved.selection);
      const index = files.findIndex((f) => displayPath(f) === saved.filePath);
      if (index >= 0) setSelected(index);
    }
    analysisApi
      .get(snapshot.id)
      .then((loaded) => {
        setAnalysis(loaded);
        const index = loaded && saved?.blockId ? loaded.blocks.findIndex((b) => b.id === saved.blockId) : -1;
        if (index >= 0) setSelectedBlock(index);
      })
      .catch(() => setAnalysis(null))
      .finally(() => {
        restoredFor.current = snapshot.id;
        requestAnimationFrame(() => {
          if (saved && mainRef.current) mainRef.current.scrollTop = saved.scrollTop;
        });
      });
  }, [snapshot.id, files]);
  const [account, setAccount] = useState<string | null>(null);
  const [code, setCode] = useState<CodeTarget | null>(null);
  const [drafts, setDrafts] = useState<Draft[]>([]);
  const [reviewed, setReviewed] = useState<Set<string>>(new Set());
  const [prefill, setPrefill] = useState<string | null>(null);
  const [reviewing, setReviewing] = useState(false);

  const loadReview = useCallback(() => {
    reviewApi
      .drafts(snapshot.id)
      .then(setDrafts)
      .catch(() => setDrafts([]));
    reviewApi
      .blockStates(snapshot.id)
      .then((states) => setReviewed(new Set(states.filter((s) => s.state === "reviewed").map((s) => s.blockId))))
      .catch(() => setReviewed(new Set()));
  }, [snapshot.id]);

  useEffect(loadReview, [loadReview]);

  // Un analisis iniciado antes (otra vista o antes de recargar) sigue en el backend: se muestra
  // como en curso y se consulta hasta que termine.
  useEffect(() => {
    if (analysisRuns.get(snapshot.id)) return;
    let active = true;
    analysisApi
      .running(snapshot.id)
      .then((running) => {
        if (running && active) analysisRuns.adopt(snapshot.id);
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, [snapshot.id]);

  useEffect(() => {
    if (!run?.adopted || run.status !== "running") return;
    const timer = setInterval(() => {
      analysisApi
        .running(snapshot.id)
        .then((running) => {
          if (!running) analysisRuns.finishAdopted(snapshot.id);
        })
        .catch(() => {});
    }, 3000);
    return () => clearInterval(timer);
  }, [run?.adopted, run?.status, snapshot.id]);

  // El resultado llega aunque el boton de analizar no este a la vista.
  const sawPartial = useRef(false);
  if (analyzing && run?.partial) sawPartial.current = true;
  useEffect(() => {
    if (run?.status !== "done") return;
    const keep = sawPartial.current;
    sawPartial.current = false;
    const apply = (a: Analysis) => {
      setAnalysis(a);
      setSelectedBlock((i) => (keep ? i : -1));
      loadReview();
    };
    const result = analysisRuns.takeResult(snapshot.id);
    if (result) apply(result);
    else if (run.adopted)
      analysisApi
        .get(snapshot.id)
        .then((a) => a && apply(a))
        .catch(() => {});
    // Solo reacciona al cambio de estado del analisis.
  }, [run?.status]);

  const persist = useCallback(() => {
    if (restoredFor.current !== snapshot.id) return;
    saveState(localStorage, snapshot.id, {
      tab,
      filePath: file ? displayPath(file) : null,
      blockId: block?.id ?? null,
      aside,
      scrollTop: mainRef.current?.scrollTop ?? 0,
      selection,
      savedAt: Date.now(),
    });
  }, [snapshot.id, tab, file, block, aside, selection]);

  useEffect(persist, [persist]);

  useEffect(() => {
    const main = mainRef.current;
    if (!main) return;
    let timer = 0;
    const onScroll = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(persist, 300);
    };
    main.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.clearTimeout(timer);
      main.removeEventListener("scroll", onScroll);
    };
  }, [persist]);

  const toggleReviewed = async (blockId: string) => {
    const next = reviewed.has(blockId) ? "unreviewed" : "reviewed";
    await reviewApi.setBlockState(snapshot.id, blockId, next).catch(() => undefined);
    loadReview();
  };
  // Comentar con un bloque abierto cuenta como haberlo revisado.
  const onCommented = async () => {
    const target = blockToMarkAfterComment(tab === "blocks" && block ? block.id : null, reviewed);
    if (target) await reviewApi.setBlockState(snapshot.id, target, "reviewed").catch(() => undefined);
    loadReview();
  };
  const refresh = async () => {
    setRefreshing(true);
    setRefreshNote(null);
    try {
      const fresh = await deltaApi.refresh(snapshot.id);
      if (fresh.id === snapshot.id) {
        setRefreshNote("El PR no cambio desde que lo importaste.");
      } else {
        setRefreshNote(`Nuevo head ${fresh.meta.headSha.slice(0, 7)}.`);
        setSelected(0);
        setTab("delta");
        onSnapshot(fresh);
      }
    } catch (e) {
      setRefreshNote(toAppError(e).message);
    } finally {
      setRefreshing(false);
    }
  };
  const pendingDrafts = drafts.filter((d) => d.status === "pending" || d.status === "approved" || d.status === "obsolete").length;

  const selectLine = (path: string, side: Side, line: number, extend: boolean) => {
    setSelection((current) => {
      if (extend && current && current.path === path && current.side === side) {
        return {
          ...current,
          startLine: Math.min(current.startLine, line),
          endLine: Math.max(current.endLine, line),
        };
      }
      return { path, side, startLine: line, endLine: line };
    });
  };

  const goTo = (path: string, side: Side, startLine: number, endLine: number) => {
    const index = files.findIndex((f) => (side === "LEFT" ? f.oldPath : f.newPath) === path);
    if (index < 0) return;
    setSelected(index);
    setTab("files");
    setSelection({ path, side, startLine, endLine });
  };

  const openEvidence = (e: Evidence) => goTo(e.path, e.side, e.startLine, e.endLine);
  const openReference = (r: Reference) => goTo(r.path, r.side, r.startLine, r.endLine);

  const refreshStatus = useCallback(() => {
    api
      .workspaceStatus(snapshot.id)
      .then(setStatus)
      .catch(() => setStatus(null));
  }, [snapshot.id]);

  useEffect(refreshStatus, [refreshStatus]);

  const totals = useMemo(
    () => files.reduce((acc, f) => ({ add: acc.add + f.additions, del: acc.del + f.deletions }), { add: 0, del: 0 }),
    [files],
  );

  // J/K: siguiente y anterior archivo, fuera de campos de texto.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      if (target?.closest("input, textarea, [contenteditable='true']")) return;
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      const blocks = tab === "blocks" && analysis ? analysis.blocks.length : 0;
      if (event.key === "j") {
        if (blocks) setSelectedBlock((i) => Math.min(i + 1, blocks - 1));
        else setSelected((i) => Math.min(i + 1, files.length - 1));
      }
      if (event.key === "k") {
        if (blocks) setSelectedBlock((i) => Math.max(i - 1, -1));
        else setSelected((i) => Math.max(i - 1, 0));
      }
      if (event.key === "s") setMode((m) => (m === "split" ? "unified" : "split"));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [files.length, tab, analysis]);

  return (
    <div className="flex h-full flex-col">
      <header className="flex items-center gap-4 border-b border-zinc-800 px-4 py-2">
        <button
          type="button"
          onClick={onClose}
          className="rounded px-2 py-1 text-sm text-zinc-400 hover:bg-zinc-800"
          aria-label="Volver a importar otro PR"
        >
          &larr; Otro PR
        </button>
        {next && (
          <button
            type="button"
            onClick={goNext}
            disabled={goingNext}
            title={`Siguiente por revisar: ${next.label}`}
            className="shrink-0 rounded border border-zinc-700 px-2 py-1 text-sm text-zinc-300 hover:bg-zinc-800 disabled:opacity-50"
          >
            {goingNext ? "Abriendo..." : "Siguiente PR \u2192"}
          </button>
        )}
        <div className="min-w-0 flex-1">
          <h1 className="truncate text-sm font-semibold" title={meta.title}>
            {meta.title}
          </h1>
          <p className="truncate text-xs text-zinc-400">
            {pr.owner}/{pr.repo} #{pr.number} por {meta.author} &middot; {meta.baseRefName} &larr;{" "}
            {meta.headRefName} &middot; <span className="font-mono">{meta.headSha.slice(0, 7)}</span>
            {meta.isDraft && " · Draft"} &middot; {meta.state.toLowerCase()}
          </p>
        </div>
        <StackBadge snapshotId={snapshot.id} />
        <AccountPicker owner={pr.owner} repo={pr.repo} onAccount={setAccount} />
        <span className="text-xs">
          <span className="text-emerald-400">+{totals.add}</span>{" "}
          <span className="text-red-400">-{totals.del}</span>
        </span>
        {selection && status?.objectsAvailable && (
          <span className="flex items-center gap-1 text-xs" role="group" aria-label="Abrir codigo de la seleccion">
            {(["method", "class", null] as const).map((kind) => (
              <button
                key={kind ?? "file"}
                type="button"
                onClick={() => {
                  const index = files.findIndex(
                    (f) => (selection.side === "LEFT" ? f.oldPath : f.newPath) === selection.path,
                  );
                  if (index >= 0)
                    setCode({
                      snapshotId: snapshot.id,
                      fileIndex: index,
                      path: selection.path,
                      side: selection.side,
                      line: selection.startLine,
                      kind,
                    });
                }}
                className="rounded border border-zinc-700 px-2 py-1 hover:bg-zinc-800"
                title="Codigo real del commit, sin enviarlo al agente"
              >
                {kind === "method" ? "Metodo" : kind === "class" ? "Clase" : "Archivo"}
              </button>
            ))}
          </span>
        )}
        <div
          role="group"
          aria-label="Vista del diff"
          title="Como se muestra el codigo: una columna con - y +, o antes y despues en dos columnas (S)"
          className="flex overflow-hidden rounded border border-zinc-700 text-xs"
        >
          {(["unified", "split"] as const).map((m) => (
            <button
              key={m}
              type="button"
              aria-pressed={mode === m}
              onClick={() => setMode(m)}
              className={`px-2 py-1 ${mode === m ? "bg-zinc-700 text-zinc-100" : "text-zinc-400 hover:bg-zinc-800"}`}
            >
              {m === "unified" ? "Unificado" : "Lado a lado"}
            </button>
          ))}
        </div>
        <button
          type="button"
          onClick={refresh}
          disabled={refreshing}
          title={refreshNote ?? "Trae el estado actual del PR desde GitHub"}
          className="rounded border border-zinc-700 px-2 py-1 text-xs hover:bg-zinc-800 disabled:opacity-50"
        >
          {refreshing ? "Actualizando..." : "Actualizar PR"}
        </button>
        <button
          type="button"
          onClick={() => setReviewing(true)}
          className="rounded-md bg-emerald-700 px-3 py-1 text-xs font-medium text-white hover:bg-emerald-600"
        >
          Finalizar revision
        </button>
        <button
          type="button"
          onClick={() => openUrl(meta.url)}
          className="rounded border border-zinc-700 px-2 py-1 text-xs hover:bg-zinc-800"
        >
          Abrir en GitHub
        </button>
      </header>

      {nextError && (
        <p role="alert" className="border-b border-zinc-800 bg-zinc-900 px-4 py-1.5 text-xs text-red-400">
          No se pudo abrir el siguiente PR: {nextError}
        </p>
      )}
      {refreshNote && (
        <p role="status" className="border-b border-zinc-800 bg-zinc-900 px-4 py-1.5 text-xs text-zinc-300">
          {refreshNote}
        </p>
      )}
      <WorkspaceBanner
        snapshot={snapshot}
        status={status}
        onLinked={refreshStatus}
        onFetched={(updated) => {
          onSnapshot(updated);
          refreshStatus();
        }}
      />

      <div className="flex min-h-0 flex-1">
        <nav aria-label="Navegacion del PR" className="flex w-80 shrink-0 flex-col border-r border-zinc-800">
          <div role="tablist" className="flex border-b border-zinc-800 text-xs">
            {(["blocks", "files", "delta"] as const).map((t) => (
              <button
                key={t}
                type="button"
                role="tab"
                aria-selected={tab === t}
                onClick={() => setTab(t)}
                className={`flex-1 px-3 py-2 ${tab === t ? "border-b-2 border-sky-500 text-zinc-100" : "text-zinc-400 hover:text-zinc-200"}`}
              >
                {t === "blocks" && analyzing && (
                  <span className="mr-1.5 inline-block h-1.5 w-1.5 animate-pulse rounded-full bg-sky-400 align-middle" title="Analizando" />
                )}
                {t === "blocks"
                  ? `Bloques${analysis ? ` (${analysis.blocks.length})` : ""}`
                  : t === "files"
                    ? `Archivos (${files.length})`
                    : "Delta"}
              </button>
            ))}
          </div>
          <div className="min-h-0 flex-1 overflow-y-auto">
            {tab === "delta" ? (
              <p className="p-3 text-xs text-zinc-400">
                Cambios desde la ultima vez que marcaste el PR como revisado. Usa Actualizar PR para traer nuevos
                commits.
              </p>
            ) : tab === "blocks" ? (
              <>
                <AnalyzeButton snapshotId={snapshot.id} hasAnalysis={Boolean(savedAnalysis)} />
                {analysis && (
                  <BlockList
                    analysis={analysis}
                    selected={selectedBlock}
                    onSelect={setSelectedBlock}
                    reviewed={reviewed}
                  />
                )}
              </>
            ) : (
              <>
          <p className="px-3 pt-3 pb-1 text-xs text-zinc-500">
            {files.length} archivos &middot; J/K navegar &middot; S vista
          </p>
          <ul>
            {files.map((f, i) => (
              <li key={`${i}-${displayPath(f)}`}>
                <button
                  type="button"
                  onClick={() => setSelected(i)}
                  aria-current={i === selected ? "true" : undefined}
                  className={`flex w-full flex-col items-start gap-0.5 px-3 py-1.5 text-left text-xs hover:bg-zinc-900 ${
                    i === selected ? "bg-zinc-900" : ""
                  }`}
                >
                  <span className="w-full truncate font-mono" title={displayPath(f)}>
                    {displayPath(f)}
                  </span>
                  <span className="flex gap-2">
                    <span className={STATUS_TONE[f.status]}>{STATUS_LABEL[f.status]}</span>
                    {f.binary && <span className="text-zinc-400">Binario</span>}
                    <span className="text-emerald-400">+{f.additions}</span>
                    <span className="text-red-400">-{f.deletions}</span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
              </>
            )}
          </div>
        </nav>

        <main ref={mainRef} className="min-w-0 flex-1 overflow-auto">
          {tab === "delta" ? (
            <DeltaPanel
              key={snapshot.id}
              snapshotId={snapshot.id}
              mode={mode}
              statusLabel={(f) => STATUS_LABEL[f.status]}
            />
          ) : tab === "blocks" ? (
            analysis ? (
              block ? (
                <BlockView
                  key={`${snapshot.id}-${block.id}`}
                  analysis={analysis}
                  block={block}
                  snapshot={snapshot}
                  mode={mode}
                  contextAvailable={Boolean(status?.objectsAvailable)}
                  onEvidence={openEvidence}
                  selection={selection}
                  onSelectLine={selectLine}
                  reviewed={reviewed.has(block.id)}
                  onToggleReviewed={() => toggleReviewed(block.id)}
                  onCommented={onCommented}
                  drafts={drafts}
                  onNextBlock={
                    selectedBlock < analysis.blocks.length - 1 ? () => setSelectedBlock(selectedBlock + 1) : null
                  }
                  onPrevBlock={selectedBlock > 0 ? () => setSelectedBlock(selectedBlock - 1) : null}
                  onSummary={() => setSelectedBlock(-1)}
                  index={selectedBlock}
                  onFocusFinding={setFocusFinding}
                />
              ) : (
                <PrSummary analysis={analysis} snapshot={snapshot} onOpenBlock={setSelectedBlock} />
              )
            ) : (
              <p className="p-6 text-sm text-zinc-500">
                Sin analisis todavia. Puedes revisar el diff completo en la pestana Archivos.
              </p>
            )
          ) : file ? (
            <DiffView
              key={`${snapshot.id}-${selected}`}
              file={file}
              fileIndex={selected}
              snapshotId={snapshot.id}
              statusLabel={STATUS_LABEL[file.status]}
              mode={mode}
              contextAvailable={Boolean(status?.objectsAvailable)}
              selection={selection}
              onSelectLine={selectLine}
              onCommented={onCommented}
            />
          ) : (
            <p className="p-6 text-sm text-zinc-500">Este PR no tiene cambios de archivos.</p>
          )}
        </main>

        {!asideOpen && (
          <nav aria-label="Asistente y comentarios" className="flex w-11 shrink-0 flex-col items-center gap-1 border-l border-zinc-800 py-2">
            <button
              type="button"
              onClick={() => toggleAside(true)}
              title="Mostrar panel"
              aria-label="Mostrar panel"
              className="mb-2 rounded-md p-1.5 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-200"
            >
              «
            </button>
            {(["chat", "drafts", "threads"] as const).map((t) => (
              <button
                key={t}
                type="button"
                onClick={() => openAside(t)}
                title={t === "chat" ? "Chat" : t === "drafts" ? "Borradores" : "Conversaciones"}
                className="relative rounded-md px-1 py-3 text-[11px] text-zinc-400 [writing-mode:vertical-rl] hover:bg-zinc-800 hover:text-zinc-200"
              >
                {t === "chat" ? "Chat" : t === "drafts" ? "Borradores" : "Conversaciones"}
                {t === "drafts" && pendingDrafts > 0 && (
                  <span className="absolute -right-0.5 -top-0.5 rounded-full bg-sky-600 px-1 text-[9px] text-white [writing-mode:horizontal-tb]">
                    {pendingDrafts}
                  </span>
                )}
              </button>
            ))}
          </nav>
        )}
        <aside
          aria-label="Asistente y comentarios"
          className={asideOpen ? "flex w-96 shrink-0 flex-col border-l border-zinc-800" : "hidden"}
        >
          <div role="tablist" className="flex items-stretch border-b border-zinc-800 text-xs">
            <button
              type="button"
              onClick={() => toggleAside(false)}
              title="Minimizar panel"
              aria-label="Minimizar panel"
              className="px-2.5 text-zinc-500 hover:bg-zinc-800 hover:text-zinc-200"
            >
              »
            </button>
            {(["chat", "drafts", "threads"] as const).map((t) => (
              <button
                key={t}
                type="button"
                role="tab"
                aria-selected={aside === t}
                onClick={() => setAside(t)}
                className={`flex-1 px-3 py-2 ${aside === t ? "border-b-2 border-sky-500 text-zinc-100" : "text-zinc-400 hover:text-zinc-200"}`}
              >
                {t === "chat" ? "Chat" : t === "drafts" ? `Borradores (${pendingDrafts})` : "Conversaciones"}
              </button>
            ))}
          </div>
          <div className={aside === "chat" ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
            <ChatPanel
              snapshotId={snapshot.id}
              blockId={tab === "blocks" && block ? block.id : null}
              scopeLabel={tab === "blocks" && block ? block.title : "PR completo"}
              selection={selection}
              onClearSelection={() => setSelection(null)}
              focus={tab === "blocks" && block ? focusFinding : null}
              onReference={openReference}
              onDraft={(text) => {
                setPrefill(text);
                openAside("drafts");
              }}
            />
          </div>
          <div className={aside === "drafts" ? "flex min-h-0 flex-1 flex-col" : "hidden"}>
            <DraftsPanel
              snapshotId={snapshot.id}
              drafts={drafts}
              onChange={loadReview}
              onCreated={onCommented}
              selection={selection}
              prefill={prefill}
              onPrefillUsed={() => setPrefill(null)}
            />
          </div>
          {aside === "threads" && <ThreadsPanel snapshotId={snapshot.id} account={account} onGoTo={goTo} />}
        </aside>
      </div>
      {code && <CodeViewer target={code} onClose={() => setCode(null)} />}
      {reviewing && (
        <ReviewDialog snapshotId={snapshot.id} onClose={() => setReviewing(false)} onPublished={loadReview} />
      )}
    </div>
  );
}

/** Pide vincular el clon local y descargar los commits del PR cuando faltan. */
function WorkspaceBanner({
  snapshot,
  status,
  onLinked,
  onFetched,
}: {
  snapshot: Snapshot;
  status: WorkspaceStatus | null;
  onLinked: () => void;
  onFetched: (snapshot: Snapshot) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<AppError | null>(null);
  if (!status || status.objectsAvailable) return null;
  const { owner, repo, number } = snapshot.pr;

  const run = async (action: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setBusy(false);
    }
  };

  const link = () =>
    run(async () => {
      const path = await open({ directory: true, multiple: false, title: `Clon local de ${owner}/${repo}` });
      if (typeof path !== "string") return;
      await api.linkRepo(owner, repo, path);
      onLinked();
    });

  const fetchObjects = () => run(async () => onFetched(await api.fetchObjects(snapshot.id)));

  return (
    <div role="status" className="flex items-center gap-3 border-b border-amber-900/60 bg-amber-950/30 px-4 py-2 text-xs">
      <p className="min-w-0 flex-1 text-amber-200">
        {status.repoPath ? (
          <>
            Faltan los commits del PR #{number} en <span className="font-mono">{status.repoPath}</span>. Se
            descargan a refs propias de ReviewLens, sin tocar tus ramas.
          </>
        ) : (
          <>Vincula tu clon local de {owner}/{repo} para expandir contexto y analizar el PR con el agente.</>
        )}
        {error && <span className="ml-2 text-red-400">{error.message}</span>}
      </p>
      <button
        type="button"
        disabled={busy}
        onClick={status.repoPath ? fetchObjects : link}
        className="shrink-0 rounded border border-amber-700 px-2 py-1 text-amber-100 hover:bg-amber-900/40 disabled:opacity-50"
      >
        {busy ? "Trabajando..." : status.repoPath ? "Descargar commits" : "Elegir carpeta"}
      </button>
      {status.repoPath && (
        <button type="button" disabled={busy} onClick={link} className="shrink-0 text-amber-300 hover:underline">
          Cambiar carpeta
        </button>
      )}
    </div>
  );
}
