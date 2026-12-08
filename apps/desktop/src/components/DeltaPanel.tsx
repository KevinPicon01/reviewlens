import { useCallback, useEffect, useState } from "react";
import type { AppError } from "../bindings/AppError";
import type { DeltaMode } from "../bindings/DeltaMode";
import type { FileChange } from "../bindings/FileChange";
import type { ReviewDelta } from "../bindings/ReviewDelta";
import { deltaApi, toAppError } from "../lib/api";
import { type DiffMode, DiffView } from "./DiffView";

const MODE_LABEL: Record<DeltaMode, string> = {
  same: "Sin cambios desde tu ultima revision",
  head: "Nuevos commits desde tu ultima revision",
  interdiff: "La base cambio: cambios del PR que difieren",
  full: "Diff completo",
};

function pathOf(file: FileChange): string {
  return file.newPath ?? file.oldPath ?? "";
}

/** Delta manual desde el ultimo checkpoint. Solo lectura: los comentarios se anclan al diff oficial. */
export function DeltaPanel({
  snapshotId,
  mode,
  statusLabel,
}: {
  snapshotId: string;
  mode: DiffMode;
  statusLabel: (file: FileChange) => string;
}) {
  const [delta, setDelta] = useState<ReviewDelta | null>(null);
  const [error, setError] = useState<AppError | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => {
    setError(null);
    deltaApi
      .delta(snapshotId)
      .then(setDelta)
      .catch((e) => setError(toAppError(e)));
  }, [snapshotId]);

  useEffect(load, [load]);

  const markReviewed = async () => {
    setBusy(true);
    try {
      await deltaApi.markReviewed(snapshotId);
      load();
    } catch (e) {
      setError(toAppError(e));
    } finally {
      setBusy(false);
    }
  };

  if (error) return <p className="p-6 text-sm text-red-300">{error.message}</p>;
  if (!delta) return <p className="p-6 text-sm text-zinc-500">Calculando cambios...</p>;
  const checkpoint = delta.checkpoint;

  return (
    <section aria-label="Cambios desde tu ultima revision" className="space-y-4 p-4">
      <header className="flex flex-wrap items-start gap-3">
        <div className="min-w-0 flex-1">
          <h2 className="text-base font-semibold">{MODE_LABEL[delta.mode]}</h2>
          <p className="text-xs text-zinc-400">
            {checkpoint ? (
              <>
                Ultima revision completa sobre{" "}
                <span className="font-mono">{checkpoint.headSha.slice(0, 7)}</span> el{" "}
                {new Date(checkpoint.reviewedAt).toLocaleString()}
                {checkpoint.identity && ` como ${checkpoint.identity}`}.
              </>
            ) : (
              "Todavia no marcaste una revision completa de este PR."
            )}
          </p>
        </div>
        {delta.mode !== "same" && (
          <button
            type="button"
            onClick={markReviewed}
            disabled={busy}
            title="Guarda este head como punto de partida para el proximo delta."
            className="rounded-md border border-emerald-700 px-3 py-1 text-xs text-emerald-300 hover:bg-emerald-950 disabled:opacity-50"
          >
            Marcar PR como revisado hasta aqui
          </button>
        )}
      </header>

      {delta.warnings.map((w) => (
        <p key={w} role="status" className="rounded border border-amber-800 bg-amber-950/40 p-2 text-xs text-amber-200">
          {w}
        </p>
      ))}
      {delta.mode !== "full" && delta.mode !== "same" && (
        <p className="text-xs text-zinc-500">
          Vista de solo lectura. Los comentarios se anclan al diff completo del PR (pestana Archivos). El delta no
          garantiza que no haya efectos indirectos.
        </p>
      )}

      {delta.files.map((file, i) => (
        <DiffView
          key={`${delta.mode}-${i}-${pathOf(file)}`}
          file={file}
          fileIndex={i}
          snapshotId={snapshotId}
          statusLabel={statusLabel(file)}
          mode={mode}
          contextAvailable={false}
        />
      ))}

      {delta.unchangedPaths.length > 0 && (
        <details className="text-xs text-zinc-400">
          <summary>{delta.unchangedPaths.length} archivo(s) con el mismo cambio que ya revisaste</summary>
          <ul className="mt-1 font-mono">
            {delta.unchangedPaths.map((p) => (
              <li key={p}>{p}</li>
            ))}
          </ul>
        </details>
      )}
      {delta.removedPaths.length > 0 && (
        <details className="text-xs text-zinc-400" open>
          <summary>{delta.removedPaths.length} archivo(s) ya no forman parte del PR</summary>
          <ul className="mt-1 font-mono">
            {delta.removedPaths.map((p) => (
              <li key={p}>{p}</li>
            ))}
          </ul>
        </details>
      )}
    </section>
  );
}
