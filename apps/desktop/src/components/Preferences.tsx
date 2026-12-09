import { useEffect, useState } from "react";
import { prefsApi, toAppError } from "../lib/api";

/** Preferencias locales de ReviewLens. */
export function Preferences() {
  const [days, setDays] = useState("");
  const [note, setNote] = useState<string | null>(null);

  useEffect(() => {
    prefsApi
      .retentionDays()
      .then((d) => setDays(String(d)))
      .catch(() => setDays("30"));
  }, []);

  const save = async () => {
    try {
      await prefsApi.setRetentionDays(Number(days));
      setNote("Guardado.");
    } catch (e) {
      setNote(toAppError(e).message);
    }
  };

  return (
    <details className="rounded-lg border border-zinc-800 p-3 text-sm">
      <summary className="cursor-pointer text-zinc-300">Preferencias</summary>
      <div className="mt-3 flex flex-wrap items-center gap-2 text-xs text-zinc-400">
        <label htmlFor="retention">Conservar las refs de PRs cerrados durante</label>
        <input
          id="retention"
          type="number"
          min={1}
          max={365}
          value={days}
          onChange={(e) => {
            setDays(e.target.value);
            setNote(null);
          }}
          className="w-20 rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-zinc-100"
        />
        <span>dias</span>
        <button
          type="button"
          onClick={save}
          className="rounded border border-zinc-700 px-2 py-1 text-zinc-200 hover:bg-zinc-800"
        >
          Guardar
        </button>
        {note && <span role="status">{note}</span>}
      </div>
      <p className="mt-2 text-xs text-zinc-500">
        Pasado ese plazo se borran solo las refs propias de ReviewLens (refs/reviewlens/...), nunca tus ramas.
      </p>
    </details>
  );
}
