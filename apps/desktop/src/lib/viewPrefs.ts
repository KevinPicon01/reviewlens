// Zoom de la ventana y ancho del contenido, elegidos en la barra inferior.

export const ZOOM_STEPS = [0.8, 0.9, 1, 1.1, 1.25, 1.4, 1.6, 1.8] as const;
const KEY = "view.prefs";

export type ViewPrefs = { zoom: number; wide: boolean };
const DEFAULTS: ViewPrefs = { zoom: 1, wide: false };

type Storage = { getItem(k: string): string | null; setItem(k: string, v: string): void };

/** Siguiente paso de zoom en la direccion pedida; en los extremos se queda donde esta. */
export function stepZoom(current: number, direction: 1 | -1): number {
  const eps = 1e-6;
  if (direction > 0) return ZOOM_STEPS.find((z) => z > current + eps) ?? ZOOM_STEPS[ZOOM_STEPS.length - 1];
  return [...ZOOM_STEPS].reverse().find((z) => z < current - eps) ?? ZOOM_STEPS[0];
}

export function zoomLabel(zoom: number): string {
  return `${Math.round(zoom * 100)} %`;
}

export function loadViewPrefs(storage: Storage): ViewPrefs {
  try {
    const raw = JSON.parse(storage.getItem(KEY) ?? "null") as Partial<ViewPrefs> | null;
    const zoom =
      typeof raw?.zoom === "number" && raw.zoom >= ZOOM_STEPS[0] && raw.zoom <= ZOOM_STEPS[ZOOM_STEPS.length - 1]
        ? raw.zoom
        : DEFAULTS.zoom;
    const wide = typeof raw?.wide === "boolean" ? raw.wide : DEFAULTS.wide;
    return { zoom, wide };
  } catch {
    return { ...DEFAULTS };
  }
}

export function saveViewPrefs(storage: Storage, prefs: ViewPrefs): void {
  storage.setItem(KEY, JSON.stringify(prefs));
}
