import { openUrl } from "@tauri-apps/plugin-opener";
import { useEffect, useMemo, useState } from "react";
import type { FileChange } from "../bindings/FileChange";
import type { FileStatus } from "../bindings/FileStatus";
import type { Snapshot } from "../bindings/Snapshot";
import { DiffView } from "./DiffView";

type Props = { snapshot: Snapshot; onClose: () => void };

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

export function Workspace({ snapshot, onClose }: Props) {
  const { meta, pr, files } = snapshot;
  const [selected, setSelected] = useState(0);
  const file = files[selected];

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
      if (event.key === "j") setSelected((i) => Math.min(i + 1, files.length - 1));
      if (event.key === "k") setSelected((i) => Math.max(i - 1, 0));
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [files.length]);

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
        <span className="text-xs">
          <span className="text-emerald-400">+{totals.add}</span>{" "}
          <span className="text-red-400">-{totals.del}</span>
        </span>
        <button
          type="button"
          onClick={() => openUrl(meta.url)}
          className="rounded border border-zinc-700 px-2 py-1 text-xs hover:bg-zinc-800"
        >
          Abrir en GitHub
        </button>
      </header>

      <div className="flex min-h-0 flex-1">
        <nav aria-label="Archivos del PR" className="w-80 shrink-0 overflow-y-auto border-r border-zinc-800">
          <p className="px-3 pt-3 pb-1 text-xs text-zinc-500">
            {files.length} archivos &middot; J/K para navegar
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
        </nav>

        <main className="min-w-0 flex-1 overflow-auto">
          {file ? (
            <DiffView file={file} statusLabel={STATUS_LABEL[file.status]} />
          ) : (
            <p className="p-6 text-sm text-zinc-500">Este PR no tiene cambios de archivos.</p>
          )}
        </main>
      </div>
    </div>
  );
}
