import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Inbox } from "../bindings/Inbox";
import type { InboxEntry } from "../bindings/InboxEntry";
import type { InboxScope } from "../bindings/InboxScope";
import type { LocalReviewState } from "../bindings/LocalReviewState";
import type { Snapshot } from "../bindings/Snapshot";
import { inboxApi, toAppError } from "../lib/api";
import { type InboxFilters, TABS, filterInbox, loadVisibility, repoOptions, saveVisibility, tabCount } from "../lib/inbox";
import { openInboxEntry } from "../lib/openEntry";
import { avatar } from "../lib/avatar";
import { CheckCircleIcon, ChevronRightIcon, RefreshIcon, SearchIcon } from "./Icons";

const SYNC_EVERY_MS = 5 * 60 * 1000;
const FOCUS_MIN_MS = 60 * 1000;

const REASON_LABEL: Record<InboxScope, string> = {
  reviewRequested: "Te pidieron revision",
  authored: "Eres autor",
  reviewedBy: "Ya lo revisaste en GitHub",
};

const STATE_LABEL: Record<LocalReviewState, { text: string; tone: string }> = {
  new: { text: "Sin abrir", tone: "bg-zinc-800 text-zinc-300" },
  inProgress: { text: "En progreso", tone: "bg-sky-500/15 text-sky-300" },
  reviewed: { text: "Revisado", tone: "bg-emerald-500/15 text-emerald-300" },
  updatedSinceReview: { text: "Cambio desde tu revision", tone: "bg-amber-500/15 text-amber-300" },
};

function ago(iso: string | null): string {
  if (!iso) return "nunca";
  const minutes = Math.round((Date.now() - new Date(iso).getTime()) / 60000);
  if (Number.isNaN(minutes)) return iso;
  if (minutes < 1) return "hace un momento";
  if (minutes < 60) return `hace ${minutes} min`;
  const hours = Math.round(minutes / 60);
  if (hours < 24) return `hace ${hours} h`;
  return new Date(iso).toLocaleDateString();
}

/** Bandeja personal: PRs de todas tus cuentas de gh, con estado remoto y local. */
export function InboxPanel({ ready, onOpen }: { ready: boolean; onOpen: (snapshot: Snapshot) => void }) {
  const [inbox, setInbox] = useState<Inbox | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [opening, setOpening] = useState<string | null>(null);
  const [filters, setFilters] = useState<InboxFilters>(() => ({
    tab: "toReview",
    repo: "",
    query: "",
    ...loadVisibility(),
  }));
  useEffect(() => saveVisibility({ hideDrafts: filters.hideDrafts, hideBots: filters.hideBots }), [
    filters.hideDrafts,
    filters.hideBots,
  ]);
  const lastSync = useRef(0);

  const sync = useCallback(async () => {
    if (!ready) return;
    lastSync.current = Date.now();
    setSyncing(true);
    setError(null);
    try {
      setInbox(await inboxApi.sync());
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setSyncing(false);
    }
  }, [ready]);

  useEffect(() => {
    inboxApi
      .get()
      .then(setInbox)
      .catch(() => undefined);
  }, []);

  // Al abrir, cada 5 minutos mientras la ventana esta visible y al recuperar el foco.
  useEffect(() => {
    if (!ready) return;
    sync();
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") sync();
    }, SYNC_EVERY_MS);
    const onFocus = () => {
      if (Date.now() - lastSync.current > FOCUS_MIN_MS) sync();
    };
    window.addEventListener("focus", onFocus);
    return () => {
      window.clearInterval(timer);
      window.removeEventListener("focus", onFocus);
    };
  }, [ready, sync]);

  const entries = inbox?.entries ?? [];
  const visible = useMemo(() => filterInbox(entries, filters), [entries, filters]);
  const repos = useMemo(() => repoOptions(entries), [entries]);
  const set = (patch: Partial<InboxFilters>) => setFilters((f) => ({ ...f, ...patch }));

  const open = async (entry: InboxEntry) => {
    setOpening(entry.item.url);
    setError(null);
    try {
      onOpen(await openInboxEntry(entry));
    } catch (e) {
      setError(toAppError(e).message);
    } finally {
      setOpening(null);
    }
  };

  const pendingCount = tabCount(entries, "toReview");

  return (
    <section aria-labelledby="inbox-title" className="overflow-hidden rounded-2xl border border-zinc-800 bg-zinc-900/40">
      <div className="flex items-center gap-4 px-5 pt-5">
        <div className="min-w-0 flex-1">
          <h2 id="inbox-title" className="text-base font-semibold text-zinc-100">
            Bandeja
          </h2>
          <p className="mt-0.5 text-sm text-zinc-400">
            {inbox === null
              ? "Cargando..."
              : pendingCount === 0
                ? "No tienes PRs pendientes de revisar."
                : `${pendingCount} ${pendingCount === 1 ? "PR espera" : "PRs esperan"} tu revision.`}
          </p>
        </div>
        <span className="text-xs text-zinc-500">Actualizada {ago(inbox?.syncedAt ?? null)}</span>
        <button
          type="button"
          onClick={sync}
          disabled={!ready || syncing}
          aria-label="Actualizar bandeja"
          title="Actualizar bandeja"
          className="rounded-lg border border-zinc-700 p-1.5 text-zinc-300 hover:bg-zinc-800 disabled:opacity-50"
        >
          <RefreshIcon className={`h-4 w-4 ${syncing ? "animate-spin" : ""}`} />
        </button>
      </div>

      {(error || (inbox?.warnings.length ?? 0) > 0) && (
        <div className="space-y-1 px-5 pt-3">
          {error && (
            <p role="alert" className="text-xs text-red-400">
              {error} {inbox?.syncedAt && "Se muestran los datos guardados."}
            </p>
          )}
          {inbox?.warnings.map((w) => (
            <p key={w} role="status" className="text-xs text-amber-300">
              {w}
            </p>
          ))}
        </div>
      )}

      <div role="tablist" className="mt-4 flex gap-1 overflow-x-auto border-b border-zinc-800 px-4 text-sm">
        {TABS.map((t) => {
          const active = filters.tab === t.id;
          const count = tabCount(entries, t.id);
          return (
            <button
              key={t.id}
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => set({ tab: t.id })}
              className={`-mb-px flex shrink-0 items-center gap-1.5 border-b-2 px-2.5 pb-2.5 pt-1 ${
                active ? "border-sky-500 text-zinc-100" : "border-transparent text-zinc-400 hover:text-zinc-200"
              }`}
            >
              {t.label}
              <span
                className={`rounded-full px-1.5 text-[11px] tabular-nums ${
                  active ? "bg-sky-500/20 text-sky-200" : "bg-zinc-800 text-zinc-400"
                }`}
              >
                {count}
              </span>
            </button>
          );
        })}
      </div>

      <div className="flex flex-wrap items-center gap-2 px-5 py-3 text-xs">
        <label className="relative min-w-0 flex-1">
          <SearchIcon className="pointer-events-none absolute left-2.5 top-1/2 h-3.5 w-3.5 -translate-y-1/2 text-zinc-500" />
          <input
            type="search"
            placeholder="Buscar por titulo, autor, repo o #numero"
            value={filters.query}
            onChange={(e) => set({ query: e.target.value })}
            className="w-full rounded-lg border border-zinc-800 bg-zinc-950 py-1.5 pl-8 pr-2 text-sm text-zinc-100 placeholder:text-zinc-600 focus:border-zinc-600"
          />
        </label>
        <select
          aria-label="Repositorio"
          value={filters.repo}
          onChange={(e) => set({ repo: e.target.value })}
          className="rounded-lg border border-zinc-800 bg-zinc-950 px-2 py-1.5 text-zinc-200"
        >
          <option value="">Todos los repos</option>
          {repos.map((r) => (
            <option key={r} value={r}>
              {r}
            </option>
          ))}
        </select>
        <Toggle on={filters.hideDrafts} onChange={(v) => set({ hideDrafts: v })} label="Ocultar drafts" />
        <Toggle on={filters.hideBots} onChange={(v) => set({ hideBots: v })} label="Ocultar bots" />
      </div>

      {inbox === null || (!inbox.syncedAt && syncing) ? (
        <p className="px-5 pb-6 text-sm text-zinc-500">Cargando la bandeja...</p>
      ) : visible.length === 0 ? (
        <div className="flex flex-col items-center gap-2 px-5 pb-10 pt-6 text-center">
          <CheckCircleIcon className="h-8 w-8 text-emerald-500/70" />
          <p className="text-sm text-zinc-300">
            {entries.length === 0
              ? "No hay PRs abiertos en los que participes."
              : filters.tab === "toReview"
                ? "Nada pendiente por revisar."
                : "Ningun PR coincide con estos filtros."}
          </p>
          {entries.length === 0 && <p className="text-xs text-zinc-500">Tambien puedes abrir uno por URL.</p>}
        </div>
      ) : (
        <ul className="divide-y divide-zinc-800/70 border-t border-zinc-800">
          {visible.map((e) => {
            const state = STATE_LABEL[e.localState];
            const face = avatar(e.item.author);
            return (
              <li key={e.item.url}>
                <button
                  type="button"
                  onClick={() => open(e)}
                  disabled={opening !== null}
                  className="group flex w-full items-center gap-3 px-5 py-3 text-left hover:bg-zinc-800/40 disabled:opacity-60"
                >
                  <span
                    aria-hidden="true"
                    className="flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-xs font-semibold text-white"
                    style={{ background: `hsl(${face.hue} 45% 32%)` }}
                  >
                    {face.initials}
                  </span>
                  <span className="min-w-0 flex-1">
                    <span className="flex items-center gap-2">
                      <span className="truncate text-[15px] font-medium text-zinc-100" title={e.item.title}>
                        {e.item.title}
                      </span>
                      {e.item.isDraft && (
                        <span className="shrink-0 rounded border border-zinc-700 px-1 text-[10px] uppercase text-zinc-400">
                          Draft
                        </span>
                      )}
                    </span>
                    <span className="mt-0.5 flex flex-wrap items-center gap-x-1.5 text-xs text-zinc-500">
                      <span className="font-mono text-zinc-400">
                        {e.item.repo}#{e.item.number}
                      </span>
                      <span>&middot;</span>
                      <span>
                        {e.item.author}
                        {e.item.authorIsBot && " (bot)"}
                      </span>
                      <span>&middot;</span>
                      <span>{ago(e.item.updatedAt)}</span>
                      <span>&middot;</span>
                      <span title={`Cuenta de gh: ${e.account}`}>{e.reasons.map((r) => REASON_LABEL[r]).join(", ")}</span>
                    </span>
                  </span>
                  <span className={`shrink-0 rounded-full px-2 py-0.5 text-xs ${state.tone}`}>
                    {opening === e.item.url ? "Abriendo..." : state.text}
                  </span>
                  <ChevronRightIcon className="h-4 w-4 shrink-0 text-zinc-600 transition-transform group-hover:translate-x-0.5 group-hover:text-zinc-300" />
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}

function Toggle({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <button
      type="button"
      aria-pressed={on}
      onClick={() => onChange(!on)}
      className={`rounded-lg border px-2.5 py-1.5 ${
        on ? "border-sky-700 bg-sky-500/10 text-sky-200" : "border-zinc-800 text-zinc-400 hover:text-zinc-200"
      }`}
    >
      {label}
    </button>
  );
}
