import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { Inbox } from "../bindings/Inbox";
import type { InboxEntry } from "../bindings/InboxEntry";
import type { InboxScope } from "../bindings/InboxScope";
import type { LocalReviewState } from "../bindings/LocalReviewState";
import type { Snapshot } from "../bindings/Snapshot";
import { inboxApi, toAppError } from "../lib/api";
import { type InboxFilters, TABS, filterInbox, loadVisibility, repoOptions, saveVisibility, tabCount } from "../lib/inbox";
import { openInboxEntry } from "../lib/openEntry";

const SYNC_EVERY_MS = 5 * 60 * 1000;
const FOCUS_MIN_MS = 60 * 1000;

const REASON_LABEL: Record<InboxScope, string> = {
  reviewRequested: "Te pidieron revision",
  authored: "Eres autor",
  reviewedBy: "Ya lo revisaste en GitHub",
};

const STATE_LABEL: Record<LocalReviewState, { text: string; tone: string }> = {
  new: { text: "Sin abrir", tone: "text-zinc-500" },
  inProgress: { text: "En progreso", tone: "text-sky-300" },
  reviewed: { text: "Revisado", tone: "text-emerald-300" },
  updatedSinceReview: { text: "Cambio desde tu revision", tone: "text-amber-300" },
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

  return (
    <section aria-labelledby="inbox-title" className="space-y-3">
      <div className="flex items-baseline gap-3">
        <h2 id="inbox-title" className="text-sm font-medium text-zinc-300">
          Bandeja
        </h2>
        <span className="text-xs text-zinc-500">Actualizada {ago(inbox?.syncedAt ?? null)}</span>
        <button
          type="button"
          onClick={sync}
          disabled={!ready || syncing}
          className="ml-auto rounded border border-zinc-700 px-2 py-1 text-xs hover:bg-zinc-800 disabled:opacity-50"
        >
          {syncing ? "Actualizando..." : "Actualizar"}
        </button>
      </div>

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

      <div role="tablist" className="flex flex-wrap gap-1 text-xs">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            aria-selected={filters.tab === t.id}
            onClick={() => set({ tab: t.id })}
            className={`rounded-full border px-2.5 py-1 ${
              filters.tab === t.id ? "border-sky-500 text-zinc-100" : "border-zinc-800 text-zinc-400 hover:text-zinc-200"
            }`}
          >
            {t.label} <span className="text-zinc-500">{tabCount(entries, t.id)}</span>
          </button>
        ))}
      </div>

      <div className="flex flex-wrap items-center gap-3 text-xs text-zinc-400">
        <input
          type="search"
          placeholder="Buscar por titulo, autor, repo o #numero"
          value={filters.query}
          onChange={(e) => set({ query: e.target.value })}
          className="min-w-0 flex-1 rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-zinc-100"
        />
        <select
          aria-label="Repositorio"
          value={filters.repo}
          onChange={(e) => set({ repo: e.target.value })}
          className="rounded border border-zinc-700 bg-zinc-900 px-1 py-1 text-zinc-200"
        >
          <option value="">Todos los repos</option>
          {repos.map((r) => (
            <option key={r} value={r}>
              {r}
            </option>
          ))}
        </select>
        <label className="flex items-center gap-1">
          <input type="checkbox" checked={filters.hideDrafts} onChange={(e) => set({ hideDrafts: e.target.checked })} />
          Ocultar drafts
        </label>
        <label className="flex items-center gap-1">
          <input type="checkbox" checked={filters.hideBots} onChange={(e) => set({ hideBots: e.target.checked })} />
          Ocultar bots
        </label>
      </div>

      {inbox === null || (!inbox.syncedAt && syncing) ? (
        <p className="text-xs text-zinc-500">Cargando la bandeja...</p>
      ) : visible.length === 0 ? (
        <p className="text-xs text-zinc-500">
          {entries.length === 0
            ? "No hay PRs abiertos en los que participes. Tambien puedes importar uno por URL."
            : "Ningun PR coincide con estos filtros."}
        </p>
      ) : (
        <ul className="divide-y divide-zinc-800 rounded-lg border border-zinc-800">
          {visible.map((e) => {
            const state = STATE_LABEL[e.localState];
            return (
              <li key={e.item.url}>
                <button
                  type="button"
                  onClick={() => open(e)}
                  disabled={opening !== null}
                  className="flex w-full flex-col gap-1 px-3 py-2 text-left text-sm hover:bg-zinc-900 disabled:opacity-60"
                >
                  <span className="flex items-baseline gap-2">
                    <span className="shrink-0 font-mono text-xs text-zinc-500">
                      {e.item.owner}/{e.item.repo}#{e.item.number}
                    </span>
                    <span className="min-w-0 flex-1 truncate" title={e.item.title}>
                      {e.item.title}
                    </span>
                    <span className={`shrink-0 text-xs ${state.tone}`}>
                      {opening === e.item.url ? "Abriendo..." : state.text}
                    </span>
                  </span>
                  <span className="flex flex-wrap gap-x-3 text-xs text-zinc-500">
                    <span>
                      {e.item.author}
                      {e.item.authorIsBot && " (bot)"}
                    </span>
                    {e.item.isDraft && <span>Draft</span>}
                    {e.reasons.map((r) => (
                      <span key={r}>{REASON_LABEL[r]}</span>
                    ))}
                    <span>{ago(e.item.updatedAt)}</span>
                    <span title="Cuenta de gh con la que aparece">{e.account}</span>
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}
