import { describe, expect, it, vi } from "vitest";
import { activityLabel, createRunStore, formatElapsed, initialRun, reduceRun } from "./analysisRun";

describe("activityLabel", () => {
  it.each([
    ["Read", "app/models/user.rb", false, "Leyendo app/models/user.rb"],
    ["Grep", "def call", false, "Buscando def call"],
    ["Glob", "**/*.rb", false, "Buscando archivos **/*.rb"],
    ["LS", null, false, "Listando carpetas"],
    ["Comando", "rg -n foo", false, "Ejecutando rg -n foo"],
    ["WebFetch", null, true, "Bloqueado: WebFetch"],
    ["Otro", null, false, "Otro"],
  ])("%s %s", (tool, detail, denied, label) => {
    expect(activityLabel({ tool, detail, denied })).toBe(label);
  });
});

describe("formatElapsed", () => {
  it.each([
    [0, "0:00"],
    [7_400, "0:07"],
    [65_000, "1:05"],
    [750_000, "12:30"],
  ])("%d ms", (ms, text) => {
    expect(formatElapsed(ms)).toBe(text);
  });
});

describe("reduceRun", () => {
  const start = initialRun(1000);

  it("guarda el progreso por lote", () => {
    const run = reduceRun(start, { kind: "progress", progress: { batch: 1, batches: 3, attempt: 1, message: "Analizando lote 1 de 3", partial: null } });
    expect(run.progress?.batches).toBe(3);
    expect(run.status).toBe("running");
  });

  it("conserva el ultimo resultado parcial aunque un reintento no lo traiga", () => {
    const partial = { blocks: [{ id: "b1" }] } as never;
    let run = reduceRun(start, { kind: "progress", progress: { batch: 2, batches: 3, attempt: 1, message: "", partial } });
    expect(run.partial).toBe(partial);
    run = reduceRun(run, { kind: "progress", progress: { batch: 2, batches: 3, attempt: 2, message: "", partial: null } });
    expect(run.partial).toBe(partial);
  });

  it("guarda las ultimas actividades sin repetir la anterior y cuenta todas", () => {
    let run = start;
    for (const detail of ["a.rb", "a.rb", "b.rb", "c.rb", "d.rb", "e.rb", "f.rb"]) {
      run = reduceRun(run, { kind: "activity", activity: { tool: "Read", detail, denied: false } });
    }
    expect(run.activities).toEqual(["Leyendo c.rb", "Leyendo d.rb", "Leyendo e.rb", "Leyendo f.rb"]);
    expect(run.steps).toBe(7);
  });

  it("termina con resultado o con error", () => {
    expect(reduceRun(start, { kind: "done" }).status).toBe("done");
    const failed = reduceRun(start, { kind: "failed", error: { code: "CANCELLED", message: "x", retryable: false } });
    expect(failed.status).toBe("failed");
    expect(failed.error?.code).toBe("CANCELLED");
  });
});

describe("createRunStore", () => {
  it("sobrevive a quien lo inicio: el estado y el resultado quedan en el almacen", async () => {
    let finish: (v: string) => void = () => {};
    const analyze = vi.fn(
      (_id: string, on: { progress: (p: never) => void; activity: (a: { tool: string; detail: string | null; denied: boolean }) => void }) =>
        new Promise<string>((resolve) => {
          on.activity({ tool: "Read", detail: "x.rb", denied: false });
          finish = resolve;
        }),
    );
    const store = createRunStore(analyze, () => 0);
    const seen = vi.fn();
    store.subscribe(seen);

    store.start("s1");
    store.start("s1");
    expect(analyze).toHaveBeenCalledTimes(1);
    expect(store.get("s1")?.activities).toEqual(["Leyendo x.rb"]);

    finish("analisis");
    await vi.waitFor(() => expect(store.get("s1")?.status).toBe("done"));
    expect(store.takeResult("s1")).toBe("analisis");
    expect(store.takeResult("s1")).toBeUndefined();
    expect(seen).toHaveBeenCalled();
  });

  it("un error deja el run fallido y permite reintentar", async () => {
    const analyze = vi.fn().mockRejectedValueOnce({ code: "AGENT_ERROR", message: "fallo" }).mockResolvedValue("ok");
    const store = createRunStore(analyze, () => 0);
    store.start("s1");
    await vi.waitFor(() => expect(store.get("s1")?.status).toBe("failed"));
    expect(store.get("s1")?.error?.message).toBe("fallo");
    store.start("s1");
    await vi.waitFor(() => expect(store.get("s1")?.status).toBe("done"));
    expect(analyze).toHaveBeenCalledTimes(2);
  });

  it("adopta un analisis que ya corre en el backend aunque esta vista no lo inicio", () => {
    const store = createRunStore(vi.fn(), () => 5);
    store.adopt("s2");
    expect(store.get("s2")).toMatchObject({ status: "running", startedAt: 5, adopted: true });
    store.finishAdopted("s2");
    expect(store.get("s2")?.status).toBe("done");
  });
});
