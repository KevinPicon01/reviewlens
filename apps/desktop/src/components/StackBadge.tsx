import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useState } from "react";
import type { StackInfo } from "../bindings/StackInfo";
import { stackApi } from "../lib/api";

/** Muestra si el PR depende de otro (base apilada). Independiente no muestra nada. */
export function StackBadge({ snapshotId }: { snapshotId: string }) {
  const [info, setInfo] = useState<StackInfo | null>(null);

  useEffect(() => {
    setInfo(null);
    stackApi
      .get(snapshotId)
      .then(setInfo)
      .catch(() => setInfo(null));
  }, [snapshotId]);

  if (!info || info.status === "independent") return null;
  if (info.status === "unknown") {
    return (
      <span className="text-xs text-zinc-500" title={info.note ?? undefined}>
        Dependencia desconocida
      </span>
    );
  }
  const parent = info.parent;
  if (!parent) return null;
  return (
    <span className="flex items-center gap-1 text-xs" title={info.note ?? `Base ${info.baseRef} en ${info.baseSha.slice(0, 7)}`}>
      <span className="text-zinc-400">Depende de</span>
      <button type="button" onClick={() => openUrl(parent.url)} className="text-sky-300 hover:underline">
        #{parent.number} {parent.title}
      </button>
      <span className={`font-mono ${info.shaMatches ? "text-zinc-500" : "text-amber-300"}`}>
        {parent.headSha.slice(0, 7)}
        {!info.shaMatches && " (desfasado)"}
      </span>
    </span>
  );
}
