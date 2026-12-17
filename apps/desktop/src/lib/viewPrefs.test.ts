import { describe, expect, it } from "vitest";
import { ZOOM_STEPS, loadViewPrefs, saveViewPrefs, stepZoom, zoomLabel } from "./viewPrefs";

const memory = () => {
  const data = new Map<string, string>();
  return {
    getItem: (k: string) => data.get(k) ?? null,
    setItem: (k: string, v: string) => void data.set(k, v),
  };
};

describe("stepZoom", () => {
  it("sube y baja por pasos fijos y se detiene en los extremos", () => {
    expect(stepZoom(1, 1)).toBe(1.1);
    expect(stepZoom(1, -1)).toBe(0.9);
    expect(stepZoom(ZOOM_STEPS[ZOOM_STEPS.length - 1], 1)).toBe(ZOOM_STEPS[ZOOM_STEPS.length - 1]);
    expect(stepZoom(ZOOM_STEPS[0], -1)).toBe(ZOOM_STEPS[0]);
  });

  it("desde un valor intermedio va al paso siguiente en esa direccion", () => {
    expect(stepZoom(1.05, 1)).toBe(1.1);
    expect(stepZoom(1.05, -1)).toBe(1);
  });
});

describe("zoomLabel", () => {
  it("muestra porcentaje entero", () => {
    expect(zoomLabel(1)).toBe("100 %");
    expect(zoomLabel(1.25)).toBe("125 %");
  });
});

describe("loadViewPrefs / saveViewPrefs", () => {
  it("por defecto 100 % y ancho normal", () => {
    expect(loadViewPrefs(memory())).toEqual({ zoom: 1, wide: false });
  });

  it("guarda y recupera, y descarta valores fuera de rango o corruptos", () => {
    const store = memory();
    saveViewPrefs(store, { zoom: 1.25, wide: true });
    expect(loadViewPrefs(store)).toEqual({ zoom: 1.25, wide: true });
    store.setItem("view.prefs", JSON.stringify({ zoom: 9, wide: "si" }));
    expect(loadViewPrefs(store)).toEqual({ zoom: 1, wide: false });
    store.setItem("view.prefs", "{roto");
    expect(loadViewPrefs(store)).toEqual({ zoom: 1, wide: false });
  });
});
