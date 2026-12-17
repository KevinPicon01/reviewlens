import { useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { type ViewPrefs, ZOOM_STEPS, loadViewPrefs, saveViewPrefs, stepZoom, zoomLabel } from "../lib/viewPrefs";

/** Aplica el zoom nativo de la ventana y el ancho del contenido. */
function apply(prefs: ViewPrefs) {
  getCurrentWebview()
    .setZoom(prefs.zoom)
    .catch(() => {});
  document.documentElement.dataset.width = prefs.wide ? "wide" : "normal";
}

/** Barra inferior de ajustes rapidos: zoom y ancho del contenido. Atajos Cmd/Ctrl + = - 0. */
export function ViewBar() {
  const [prefs, setPrefs] = useState<ViewPrefs>(() => loadViewPrefs(localStorage));

  const update = (next: ViewPrefs) => {
    setPrefs(next);
    saveViewPrefs(localStorage, next);
  };

  useEffect(() => apply(prefs), [prefs]);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || event.altKey) return;
      const current = loadViewPrefs(localStorage);
      let zoom: number | null = null;
      if (event.key === "=" || event.key === "+") zoom = stepZoom(current.zoom, 1);
      else if (event.key === "-") zoom = stepZoom(current.zoom, -1);
      else if (event.key === "0") zoom = 1;
      if (zoom === null) return;
      event.preventDefault();
      update({ ...current, zoom });
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const min = prefs.zoom <= ZOOM_STEPS[0];
  const max = prefs.zoom >= ZOOM_STEPS[ZOOM_STEPS.length - 1];
  const button = "px-2 py-0.5 hover:bg-zinc-800 hover:text-zinc-100 disabled:opacity-30";

  return (
    <footer className="flex shrink-0 items-center justify-end gap-3 border-t border-zinc-800 bg-zinc-950 px-3 py-1 text-[11px] text-zinc-400">
      <div role="group" aria-label="Ancho del contenido" className="flex overflow-hidden rounded border border-zinc-800">
        {([false, true] as const).map((wide) => (
          <button
            key={String(wide)}
            type="button"
            aria-pressed={prefs.wide === wide}
            onClick={() => update({ ...prefs, wide })}
            className={`px-2 py-0.5 ${prefs.wide === wide ? "bg-zinc-800 text-zinc-100" : "hover:bg-zinc-900"}`}
          >
            {wide ? "Amplio" : "Normal"}
          </button>
        ))}
      </div>
      <div role="group" aria-label="Zoom" className="flex items-center overflow-hidden rounded border border-zinc-800">
        <button type="button" onClick={() => update({ ...prefs, zoom: stepZoom(prefs.zoom, -1) })} disabled={min} className={button} title="Reducir (Cmd -)">
          −
        </button>
        <button
          type="button"
          onClick={() => update({ ...prefs, zoom: 1 })}
          className="min-w-[52px] border-x border-zinc-800 px-2 py-0.5 tabular-nums hover:bg-zinc-800 hover:text-zinc-100"
          title="Volver a 100 % (Cmd 0)"
        >
          {zoomLabel(prefs.zoom)}
        </button>
        <button type="button" onClick={() => update({ ...prefs, zoom: stepZoom(prefs.zoom, 1) })} disabled={max} className={button} title="Ampliar (Cmd +)">
          +
        </button>
      </div>
    </footer>
  );
}
